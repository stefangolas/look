//! Point provenance (diagnostic only, `LOOK_PROVENANCE=1`): for every named
//! point, the rules that set its NAME and its POSITION, in order, with the
//! distance and the tolerance that decided. The R3 unpaired-cell trace and the
//! R6 assembly trace print the record of each endpoint of a failing cell, so a
//! refusal names its cause ("face 99 splits 59-61 at 0x4e1: named by exit
//! match at 3.82e-3 under tau_in") instead of needing a reconstruction.
//! Decides nothing.

use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// At most this many events are kept per id (the first ones: the origin).
const PER_ID: usize = 32;

/// Number of id-partitioned shards used only when worker threads flush on exit.
const SHARD_COUNT: usize = 64;

static ON: OnceLock<bool> = OnceLock::new();
static EPOCH: AtomicU64 = AtomicU64::new(1);

struct ShardState {
    epoch: u64,
    entries: FxHashMap<u64, Vec<String>>,
}

impl ShardState {
    fn new(epoch: u64) -> Self {
        Self {
            epoch,
            entries: FxHashMap::default(),
        }
    }

    fn sync_epoch(&mut self, epoch: u64) {
        if self.epoch != epoch {
            self.entries.clear();
            self.epoch = epoch;
        }
    }
}

struct ProvenanceShards {
    shards: [Mutex<ShardState>; SHARD_COUNT],
}

impl ProvenanceShards {
    fn new() -> Self {
        Self {
            shards: std::array::from_fn(|_| Mutex::new(ShardState::new(0))),
        }
    }

    #[inline]
    fn shard_index(id: u64) -> usize {
        ((id ^ (id >> 32)) as usize) & (SHARD_COUNT - 1)
    }

    fn merge_from(&self, epoch: u64, entries: FxHashMap<u64, Vec<String>>) {
        if entries.is_empty() {
            return;
        }
        let mut by_shard: [Vec<(u64, Vec<String>)>; SHARD_COUNT] =
            std::array::from_fn(|_| Vec::new());
        for (id, list) in entries {
            by_shard[Self::shard_index(id)].push((id, list));
        }
        for (idx, batch) in by_shard.into_iter().enumerate() {
            if batch.is_empty() {
                continue;
            }
            if let Ok(mut guard) = self.shards[idx].lock() {
                guard.sync_epoch(epoch);
                for (id, events) in batch {
                    let slot = guard.entries.entry(id).or_default();
                    for event in events {
                        if slot.len() >= PER_ID {
                            break;
                        }
                        if !slot.contains(&event) {
                            slot.push(event);
                        }
                    }
                }
            }
        }
    }

    fn collect_for(&self, epoch: u64, id: u64, out: &mut Vec<String>) {
        if let Ok(guard) = self.shards[Self::shard_index(id)].lock() {
            if guard.epoch == epoch {
                if let Some(list) = guard.entries.get(&id) {
                    for event in list {
                        if out.len() >= PER_ID {
                            break;
                        }
                        if !out.contains(event) {
                            out.push(event.clone());
                        }
                    }
                }
            }
        }
    }
}

static SHARDS: OnceLock<ProvenanceShards> = OnceLock::new();

fn shards() -> &'static ProvenanceShards {
    SHARDS.get_or_init(ProvenanceShards::new)
}

struct LocalLog {
    epoch: u64,
    entries: FxHashMap<u64, Vec<String>>,
}

impl LocalLog {
    fn new() -> Self {
        Self {
            epoch: EPOCH.load(Ordering::Acquire),
            entries: FxHashMap::default(),
        }
    }

    fn sync_epoch(&mut self, epoch: u64) {
        if self.epoch != epoch {
            self.entries.clear();
            self.epoch = epoch;
        }
    }

    fn push(&mut self, epoch: u64, id: u64, event: String) {
        self.sync_epoch(epoch);
        let list = self.entries.entry(id).or_default();
        if list.len() < PER_ID && !list.contains(&event) {
            list.push(event);
        }
    }
}

impl Drop for LocalLog {
    fn drop(&mut self) {
        if self.entries.is_empty() {
            return;
        }
        let current = EPOCH.load(Ordering::Acquire);
        if self.epoch == current {
            let drained = std::mem::take(&mut self.entries);
            shards().merge_from(current, drained);
        }
    }
}

thread_local! {
    static LOCAL: RefCell<LocalLog> = RefCell::new(LocalLog::new());
}

/// Whether provenance is recorded.
pub(crate) fn on() -> bool {
    *ON.get_or_init(|| {
        crate::boolean::diag::on("LOOK_PROVENANCE") || crate::boolean::diag::on("LOOK_DIAG")
    })
}

/// Records one event for `id` (only when on; `what` is built lazily). With
/// the decision log on, the event is also written there as a `note` record.
pub(crate) fn note(id: u64, what: impl FnOnce() -> String) {
    if !on() {
        return;
    }
    let event = what();
    if super::dlog::on() {
        let text = event.clone();
        super::dlog::record("note", "provenance")
            .id(id)
            .text(|| text)
            .emit();
    }
    remember(id, event);
}

/// Adds `event` to the in-memory record of `id` only (the decision log
/// writes its own records and keeps their summary here). Lock-free on the
/// calling thread; worker threads flush into id-partitioned shards on exit.
pub(crate) fn remember(id: u64, event: String) {
    if !on() {
        return;
    }
    let epoch = EPOCH.load(Ordering::Acquire);
    LOCAL.with(|cell| {
        cell.borrow_mut().push(epoch, id, event);
    });
}

/// The record of `id`, oldest first, joined (empty when off or unknown).
pub(crate) fn line(id: u64) -> String {
    if !on() {
        return String::new();
    }
    let epoch = EPOCH.load(Ordering::Acquire);
    let mut combined: Vec<String> = Vec::new();
    if let Some(store) = SHARDS.get() {
        store.collect_for(epoch, id, &mut combined);
    }
    LOCAL.with(|cell| {
        let mut local = cell.borrow_mut();
        local.sync_epoch(epoch);
        if let Some(list) = local.entries.get(&id) {
            for event in list {
                if combined.len() >= PER_ID {
                    break;
                }
                if !combined.contains(event) {
                    combined.push(event.clone());
                }
            }
        }
    });
    combined.join(" | ")
}

/// A readable name for an identity: its namespace and the fields packed into
/// it (`seed 0x1b9`, `vertex L9:0x90`, `arc 0x186:3`, `local L3 f8 v12`).
pub(crate) fn name(id: u64) -> String {
    use super::nassemble::{LOCAL_ID_BASE, SHARED_ARC_BASE, SHARED_ID_BASE};
    const PROMOTED: u64 = 0x7600_0000_0000_0000;
    if id >= 0x8000_0000_0000_0000 {
        format!("band {:#x}", id & !0x8000_0000_0000_0000)
    } else if id & 0xff00_0000_0000_0000 == PROMOTED {
        let rest = id & !PROMOTED;
        format!("vertex L{}:{:#x}", rest >> 32, rest & 0xffff_ffff)
    } else if id >= 0x6000_0000_0000_0000 {
        format!("triple {:#x}", id - 0x6000_0000_0000_0000)
    } else if id >= SHARED_ARC_BASE {
        let rest = id - SHARED_ARC_BASE;
        format!("arc {:#x}:{}", rest >> 24, rest & 0x00ff_ffff)
    } else if id >= SHARED_ID_BASE {
        format!("seed {:#x}", id - SHARED_ID_BASE)
    } else if id >= LOCAL_ID_BASE {
        let rest = id - LOCAL_ID_BASE;
        format!(
            "local L{} f{} v{}",
            rest >> 40,
            (rest >> 20) & 0x000f_ffff,
            rest & 0x000f_ffff
        )
    } else {
        format!("authored {id:#x}")
    }
}

/// Forgets every record (start of one evaluation). Lock-free epoch advance.
pub(crate) fn clear() {
    if !on() {
        return;
    }
    let next = EPOCH.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    LOCAL.with(|cell| {
        cell.borrow_mut().sync_epoch(next);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharded_store_records_across_threads_and_resets_by_epoch() {
        let store = ProvenanceShards::new();
        let epoch = 42u64;
        std::thread::scope(|scope| {
            for t in 0..8u64 {
                let store = &store;
                scope.spawn(move || {
                    let mut local = LocalLog {
                        epoch,
                        entries: FxHashMap::default(),
                    };
                    for k in 0..16u64 {
                        local.push(epoch, k, format!("t{t}-e{k}"));
                    }
                    let drained = std::mem::take(&mut local.entries);
                    store.merge_from(epoch, drained);
                });
            }
        });

        let mut events = Vec::new();
        store.collect_for(epoch, 5, &mut events);
        assert_eq!(events.len(), 8);
        for t in 0..8u64 {
            assert!(events.contains(&format!("t{t}-e5")));
        }

        // Advancing epoch invalidates prior entries without acquiring shard locks.
        let mut stale = Vec::new();
        store.collect_for(epoch + 1, 5, &mut stale);
        assert!(stale.is_empty());
    }

    #[test]
    fn name_formats_all_identity_namespaces() {
        use super::super::nassemble::{shared_arc_identity, LOCAL_ID_BASE, SHARED_ID_BASE};
        assert!(name(SHARED_ID_BASE + 0x1b).starts_with("seed "));
        assert!(name(shared_arc_identity(0x10, 2)).starts_with("arc "));
        assert!(name(LOCAL_ID_BASE + 7).starts_with("local "));
        assert!(name(0x6000_0000_0000_0003).starts_with("triple "));
        assert!(name(0x7600_0001_0000_0002).starts_with("vertex "));
        assert!(name(0x8000_0000_0000_0009).starts_with("band "));
        assert!(name(0x2a).starts_with("authored "));
    }
}
