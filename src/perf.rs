//! Process performance measurement for the `--performance` booking: peak
//! resident memory, end-to-end wall time, and optional heap allocation
//! counters (gated behind the `alloc-prof` feature) reported in JSON output.

use serde::Serialize;

/// The process's peak resident set size in bytes, where the platform
/// exposes it (Windows `GetProcessMemoryInfo`, Linux `/proc/self/status`
/// `VmHWM`, macOS `mach_task_basic_info.resident_size_max`). `None` where
/// the platform does not expose it.
pub fn peak_rss_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::ProcessStatus::{
            GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        unsafe {
            let mut counters = PROCESS_MEMORY_COUNTERS {
                cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
                PageFaultCount: 0,
                PeakWorkingSetSize: 0,
                WorkingSetSize: 0,
                QuotaPeakPagedPoolUsage: 0,
                QuotaPagedPoolUsage: 0,
                QuotaPeakNonPagedPoolUsage: 0,
                QuotaNonPagedPoolUsage: 0,
                PagefileUsage: 0,
                PeakPagefileUsage: 0,
            };
            let ok = GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut counters,
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            );
            if ok != 0 {
                Some(counters.PeakWorkingSetSize as u64)
            } else {
                None
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        for line in status.lines() {
            if let Some(value) = line.strip_prefix("VmHWM:") {
                let kib: u64 = value.trim().trim_end_matches("kB").trim().parse().ok()?;
                return Some(kib * 1024);
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        macos::peak_rss_bytes()
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    const MACH_TASK_BASIC_INFO: u32 = 20;
    const KERN_SUCCESS: i32 = 0;

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct TimeValue {
        seconds: i32,
        microseconds: i32,
    }

    #[repr(C)]
    #[derive(Copy, Clone, Default)]
    struct MachTaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: TimeValue,
        system_time: TimeValue,
        policy: i32,
        suspend_count: i32,
    }

    const MACH_TASK_BASIC_INFO_COUNT: u32 =
        (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<u32>()) as u32;

    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(
            target_task: u32,
            flavor: u32,
            task_info_out: *mut MachTaskBasicInfo,
            task_info_out_cnt: *mut u32,
        ) -> i32;
    }

    pub(super) fn peak_rss_bytes() -> Option<u64> {
        let mut info = MachTaskBasicInfo::default();
        let mut count = MACH_TASK_BASIC_INFO_COUNT;
        let kr = unsafe { task_info(mach_task_self_, MACH_TASK_BASIC_INFO, &mut info, &mut count) };
        if kr == KERN_SUCCESS {
            Some(info.resident_size_max)
        } else {
            None
        }
    }
}

/// Snapshot of process heap allocation counters collected when compiled with
/// the `alloc-prof` feature.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct AllocSnapshot {
    /// Total number of allocation calls (including `realloc`).
    pub alloc_count: u64,
    /// Total number of deallocation calls (including `realloc`).
    pub dealloc_count: u64,
    /// Cumulative bytes requested by allocation calls.
    pub alloc_bytes: u64,
    /// Cumulative bytes released by deallocation calls.
    pub dealloc_bytes: u64,
    /// Current net live bytes tracked by the counter.
    pub live_bytes: u64,
    /// High-water mark of `live_bytes` since process start or last reset.
    pub peak_live_bytes: u64,
}

/// Returns a snapshot of heap allocation counters when the `alloc-prof`
/// feature is enabled, or `None` otherwise.
pub fn alloc_snapshot() -> Option<AllocSnapshot> {
    #[cfg(feature = "alloc-prof")]
    {
        Some(alloc_prof::snapshot())
    }
    #[cfg(not(feature = "alloc-prof"))]
    {
        None
    }
}

/// Resets cumulative heap allocation counters and sets `peak_live_bytes` to
/// the current `live_bytes` when the `alloc-prof` feature is enabled. No-op
/// otherwise.
pub fn reset_alloc_counters() {
    #[cfg(feature = "alloc-prof")]
    {
        alloc_prof::reset();
    }
}

#[cfg(feature = "alloc-prof")]
mod alloc_prof {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::AllocSnapshot;

    struct CountingAlloc;

    static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
    static DEALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
    static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
    static DEALLOC_BYTES: AtomicU64 = AtomicU64::new(0);
    static LIVE_BYTES: AtomicU64 = AtomicU64::new(0);
    static PEAK_LIVE_BYTES: AtomicU64 = AtomicU64::new(0);

    #[global_allocator]
    static GLOBAL_ALLOC: CountingAlloc = CountingAlloc;

    #[inline]
    fn record_alloc(bytes: u64) {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(bytes, Ordering::Relaxed);
        let live = LIVE_BYTES
            .fetch_add(bytes, Ordering::Relaxed)
            .saturating_add(bytes);
        PEAK_LIVE_BYTES.fetch_max(live, Ordering::Relaxed);
    }

    #[inline]
    fn record_dealloc(bytes: u64) {
        DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        DEALLOC_BYTES.fetch_add(bytes, Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(bytes, Ordering::Relaxed);
    }

    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc(layout) };
            if !ptr.is_null() {
                record_alloc(layout.size() as u64);
            }
            ptr
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            let ptr = unsafe { System.alloc_zeroed(layout) };
            if !ptr.is_null() {
                record_alloc(layout.size() as u64);
            }
            ptr
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            record_dealloc(layout.size() as u64);
            unsafe { System.dealloc(ptr, layout) };
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            let new_ptr = unsafe { System.realloc(ptr, layout, new_size) };
            if !new_ptr.is_null() {
                let old_bytes = layout.size() as u64;
                let new_bytes = new_size as u64;
                ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
                DEALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
                ALLOC_BYTES.fetch_add(new_bytes, Ordering::Relaxed);
                DEALLOC_BYTES.fetch_add(old_bytes, Ordering::Relaxed);
                if new_bytes >= old_bytes {
                    let delta = new_bytes - old_bytes;
                    let live = LIVE_BYTES
                        .fetch_add(delta, Ordering::Relaxed)
                        .saturating_add(delta);
                    PEAK_LIVE_BYTES.fetch_max(live, Ordering::Relaxed);
                } else {
                    let delta = old_bytes - new_bytes;
                    LIVE_BYTES.fetch_sub(delta, Ordering::Relaxed);
                }
            }
            new_ptr
        }
    }

    pub(super) fn snapshot() -> AllocSnapshot {
        AllocSnapshot {
            alloc_count: ALLOC_COUNT.load(Ordering::Relaxed),
            dealloc_count: DEALLOC_COUNT.load(Ordering::Relaxed),
            alloc_bytes: ALLOC_BYTES.load(Ordering::Relaxed),
            dealloc_bytes: DEALLOC_BYTES.load(Ordering::Relaxed),
            live_bytes: LIVE_BYTES.load(Ordering::Relaxed),
            peak_live_bytes: PEAK_LIVE_BYTES.load(Ordering::Relaxed),
        }
    }

    pub(super) fn reset() {
        ALLOC_COUNT.store(0, Ordering::Relaxed);
        DEALLOC_COUNT.store(0, Ordering::Relaxed);
        ALLOC_BYTES.store(0, Ordering::Relaxed);
        DEALLOC_BYTES.store(0, Ordering::Relaxed);
        let current_live = LIVE_BYTES.load(Ordering::Relaxed);
        PEAK_LIVE_BYTES.store(current_live, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peak_rss_bytes_reports_nonzero_on_supported_platforms() {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        {
            let rss = peak_rss_bytes().expect("supported platform should report peak RSS");
            assert!(rss > 0);
        }
    }

    #[test]
    fn alloc_snapshot_matches_feature_gate() {
        #[cfg(feature = "alloc-prof")]
        {
            reset_alloc_counters();
            let before = alloc_snapshot().expect("alloc-prof enabled");
            let buf: Vec<u8> = Vec::with_capacity(4096);
            std::hint::black_box(&buf);
            let after = alloc_snapshot().expect("alloc-prof enabled");
            assert!(after.alloc_count > before.alloc_count);
            assert!(after.alloc_bytes >= before.alloc_bytes + 4096);
            drop(buf);
        }
        #[cfg(not(feature = "alloc-prof"))]
        {
            reset_alloc_counters();
            assert_eq!(alloc_snapshot(), None);
        }
    }
}
