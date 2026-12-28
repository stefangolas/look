//! Bounded scoped parallel mapping helpers with deterministic item-order output.

#![deny(clippy::unwrap_used)]

#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::OnceLock;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct PermitPool {
    capacity: usize,
    available: AtomicUsize,
}

#[cfg(not(target_arch = "wasm32"))]
impl PermitPool {
    fn new(max_threads: usize) -> Self {
        let capacity = max_threads.max(1);
        Self {
            capacity,
            available: AtomicUsize::new(capacity - 1),
        }
    }

    fn try_acquire(&self, requested: usize) -> usize {
        if requested == 0 || self.capacity <= 1 {
            return 0;
        }
        match self
            .available
            .try_update(Ordering::AcqRel, Ordering::Acquire, |avail| {
                let take = avail.min(requested);
                if take == 0 {
                    None
                } else {
                    Some(avail - take)
                }
            }) {
            Ok(prev) => prev.min(requested),
            Err(_) => 0,
        }
    }

    fn acquire_up_to(&self, requested: usize) -> PermitGuard<'_> {
        PermitGuard {
            pool: self,
            count: self.try_acquire(requested),
        }
    }

    fn release(&self, count: usize) {
        if count > 0 {
            self.available.fetch_add(count, Ordering::Release);
        }
    }

    #[cfg(test)]
    fn available(&self) -> usize {
        self.available.load(Ordering::Acquire)
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct PermitGuard<'a> {
    pool: &'a PermitPool,
    count: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a> PermitGuard<'a> {
    fn count(&self) -> usize {
        self.count
    }

    fn split_one(&mut self) -> PermitGuard<'a> {
        let take = self.count.min(1);
        self.count -= take;
        PermitGuard {
            pool: self.pool,
            count: take,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for PermitGuard<'_> {
    fn drop(&mut self) {
        self.pool.release(self.count);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn explicit_positive_env(name: &str) -> Option<usize> {
    let raw = std::env::var_os(name)?;
    let text = raw.to_str()?;
    text.parse::<usize>().ok().map(|n| n.max(1))
}

#[cfg(not(target_arch = "wasm32"))]
fn pool_capacity_from(
    look_threads: Option<usize>,
    look_member_threads: Option<usize>,
    default_cap: usize,
) -> usize {
    match (look_threads, look_member_threads) {
        (Some(t), Some(m)) => t.max(m).max(1),
        (Some(t), None) => t.max(1),
        (None, Some(m)) => default_cap.max(m).max(1),
        (None, None) => default_cap.max(1),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn global_pool_capacity() -> usize {
    pool_capacity_from(
        explicit_positive_env("LOOK_THREADS"),
        explicit_positive_env("LOOK_MEMBER_THREADS"),
        crate::env::parse_capped_usize("LOOK_THREADS", 8),
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn global_pool() -> &'static PermitPool {
    static GLOBAL_POOL: OnceLock<PermitPool> = OnceLock::new();
    GLOBAL_POOL.get_or_init(|| PermitPool::new(global_pool_capacity()))
}

#[cfg(not(target_arch = "wasm32"))]
fn par_map_with_pool<T, R, F, Ctx, Wrap>(
    pool: &PermitPool,
    items: &[T],
    threads: usize,
    stack_size: Option<usize>,
    make_ctx: impl Fn() -> Ctx,
    wrap: Wrap,
    f: F,
) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(usize, &T) -> R + Sync,
    Ctx: Clone + Send,
    Wrap: Fn(Ctx, &mut dyn FnMut()) + Sync,
{
    let threads = threads.max(1);
    let desired_workers = threads.min(items.len()).saturating_sub(1);
    if desired_workers == 0 || pool.capacity <= 1 {
        return items
            .iter()
            .enumerate()
            .map(|(index, item)| f(index, item))
            .collect();
    }
    let mut permits = pool.acquire_up_to(desired_workers);
    let worker_count = permits.count();
    if worker_count == 0 {
        return items
            .iter()
            .enumerate()
            .map(|(index, item)| f(index, item))
            .collect();
    }
    let next = AtomicUsize::new(0);
    let ctx = make_ctx();
    let mut indexed: Vec<(usize, R)> = std::thread::scope(|scope| {
        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            let worker_permit = permits.split_one();
            let next = &next;
            let f = &f;
            let wrap = &wrap;
            let worker_ctx = ctx.clone();
            let mut builder = std::thread::Builder::new();
            if let Some(size) = stack_size {
                builder = builder.stack_size(size);
            }
            if let Ok(handle) = builder.spawn_scoped(scope, move || {
                // Release the permit as soon as this worker finishes draining,
                // allowing sibling or nested calls to reuse it immediately.
                let _permit = worker_permit;
                let mut out = Vec::new();
                let mut work = || loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(index) else {
                        break;
                    };
                    out.push((index, f(index, item)));
                };
                wrap(worker_ctx, &mut work);
                out
            }) {
                workers.push(handle);
            }
        }
        let mut out = Vec::with_capacity(items.len());
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(index) else {
                break;
            };
            out.push((index, f(index, item)));
        }
        for worker in workers {
            match worker.join() {
                Ok(chunk) => out.extend(chunk),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    });
    indexed.sort_by_key(|(index, _)| *index);
    indexed.into_iter().map(|(_, result)| result).collect()
}

/// Maps `f` over `items` on up to `threads` scoped workers (including the
/// calling thread) and returns results in item order, matching
/// `items.iter().enumerate().map(|(i, x)| f(i, x)).collect()`.
///
/// Worker threads are bounded by a process-wide permit pool (sized from
/// `LOOK_THREADS` / `LOOK_MEMBER_THREADS`, defaulting to available parallelism
/// capped at 8) so nested parallel calls never oversubscribe; when no spare
/// permits are available, work falls back to serial execution on the caller.
///
/// `stack_size` optionally overrides the stack size for spawned worker threads.
/// `make_ctx` captures caller thread-local state once, and `wrap` installs that
/// state on each spawned worker thread before draining its work queue.
///
/// On `wasm32`, always executes serially.
pub fn par_map_with_stack<T, R, F, Ctx, Wrap>(
    items: &[T],
    threads: usize,
    stack_size: Option<usize>,
    make_ctx: impl Fn() -> Ctx,
    wrap: Wrap,
    f: F,
) -> Vec<R>
where
    T: Sync,
    R: Send,
    F: Fn(usize, &T) -> R + Sync,
    Ctx: Clone + Send,
    Wrap: Fn(Ctx, &mut dyn FnMut()) + Sync,
{
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (threads, stack_size, make_ctx, wrap);
        items
            .iter()
            .enumerate()
            .map(|(index, item)| f(index, item))
            .collect()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        par_map_with_pool(global_pool(), items, threads, stack_size, make_ctx, wrap, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    struct ActiveGuard<'a> {
        live: &'a AtomicUsize,
    }

    #[cfg(not(target_arch = "wasm32"))]
    impl Drop for ActiveGuard<'_> {
        fn drop(&mut self) {
            self.live.fetch_sub(1, Ordering::AcqRel);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn enter_worker<'a>(live: &'a AtomicUsize, peak: &AtomicUsize) -> ActiveGuard<'a> {
        let cur = live.fetch_add(1, Ordering::AcqRel) + 1;
        peak.fetch_max(cur, Ordering::AcqRel);
        ActiveGuard { live }
    }

    #[test]
    fn par_map_preserves_order_and_edge_cases() {
        let empty: [i32; 0] = [];
        let out_empty =
            par_map_with_stack(&empty, 4, None, || (), |_, work| work(), |i, x| (i, *x));
        assert!(out_empty.is_empty());

        let single = [42_i32];
        let out_single = par_map_with_stack(
            &single,
            4,
            None,
            || (),
            |_, work| work(),
            |i, x| (i, *x * 2),
        );
        assert_eq!(out_single, vec![(0, 84)]);

        let items: Vec<usize> = (0..64).collect();
        let expected: Vec<(usize, usize)> = items
            .iter()
            .enumerate()
            .map(|(i, x)| (i, x * 3 + 1))
            .collect();

        assert_eq!(
            par_map_with_stack(
                &items,
                0,
                None,
                || (),
                |_, work| work(),
                |i, x| (i, x * 3 + 1)
            ),
            expected
        );
        assert_eq!(
            par_map_with_stack(
                &items,
                1,
                None,
                || (),
                |_, work| work(),
                |i, x| (i, x * 3 + 1)
            ),
            expected
        );
        assert_eq!(
            par_map_with_stack(
                &items,
                4,
                None,
                || (),
                |_, work| work(),
                |i, x| (i, x * 3 + 1)
            ),
            expected
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn pool_capacity_rules() {
        assert_eq!(pool_capacity_from(None, None, 8), 8);
        assert_eq!(pool_capacity_from(None, None, 4), 4);
        assert_eq!(pool_capacity_from(Some(1), None, 8), 1);
        assert_eq!(pool_capacity_from(Some(1), Some(4), 8), 4);
        assert_eq!(pool_capacity_from(Some(16), Some(4), 8), 16);
        assert_eq!(pool_capacity_from(None, Some(12), 8), 12);
        assert_eq!(pool_capacity_from(None, Some(2), 8), 8);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn par_map_propagates_ctx_and_stack_size() {
        thread_local! {
            static CTX_VAL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        let pool = PermitPool::new(4);
        let items: Vec<usize> = (0..16).collect();
        let prev = CTX_VAL.with(|cell| cell.replace(77));
        let out = par_map_with_pool(
            &pool,
            &items,
            4,
            Some(2 * 1024 * 1024),
            || CTX_VAL.with(|cell| cell.get()),
            |ctx, work| {
                let old = CTX_VAL.with(|cell| cell.replace(ctx));
                work();
                CTX_VAL.with(|cell| cell.set(old));
            },
            |idx, item| (idx, *item, CTX_VAL.with(|cell| cell.get())),
        );
        CTX_VAL.with(|cell| cell.set(prev));
        let expected: Vec<(usize, usize, usize)> = items.iter().map(|&x| (x, x, 77)).collect();
        assert_eq!(out, expected);
        assert_eq!(pool.available(), 3);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn permit_pool_prevents_nested_oversubscription() {
        let pool = PermitPool::new(6);
        let live_workers = AtomicUsize::new(0);
        let peak_workers = AtomicUsize::new(0);
        let outer_items: Vec<usize> = (0..8).collect();
        let inner_items: Vec<usize> = (0..8).collect();

        let out = par_map_with_pool(
            &pool,
            &outer_items,
            4,
            None,
            || (),
            |_, work| {
                let _guard = enter_worker(&live_workers, &peak_workers);
                work();
            },
            |outer_idx, &outer_val| {
                par_map_with_pool(
                    &pool,
                    &inner_items,
                    8,
                    None,
                    || (),
                    |_, work| {
                        let _guard = enter_worker(&live_workers, &peak_workers);
                        work();
                    },
                    |inner_idx, &inner_val| {
                        if outer_idx < 4 {
                            std::thread::sleep(std::time::Duration::from_millis(1));
                        }
                        (outer_idx, outer_val, inner_idx, inner_val)
                    },
                )
            },
        );

        let expected: Vec<Vec<(usize, usize, usize, usize)>> = outer_items
            .iter()
            .enumerate()
            .map(|(outer_idx, &outer_val)| {
                inner_items
                    .iter()
                    .enumerate()
                    .map(|(inner_idx, &inner_val)| (outer_idx, outer_val, inner_idx, inner_val))
                    .collect()
            })
            .collect();

        assert_eq!(out, expected);
        assert_eq!(live_workers.load(Ordering::Acquire), 0);
        assert!(peak_workers.load(Ordering::Acquire) <= 5);
        assert_eq!(pool.available(), 5);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn permit_pool_cap_one_executes_serially() {
        let pool = PermitPool::new(1);
        let caller_tid = std::thread::current().id();
        let outer_items: Vec<usize> = (0..6).collect();
        let inner_items: Vec<usize> = (0..6).collect();

        let out = par_map_with_pool(
            &pool,
            &outer_items,
            4,
            None,
            || (),
            |_, _| panic!("pool capacity 1 must not spawn workers"),
            |outer_idx, &outer_val| {
                assert_eq!(std::thread::current().id(), caller_tid);
                par_map_with_pool(
                    &pool,
                    &inner_items,
                    8,
                    None,
                    || (),
                    |_, _| panic!("pool capacity 1 must not spawn nested workers"),
                    |inner_idx, &inner_val| {
                        assert_eq!(std::thread::current().id(), caller_tid);
                        (outer_idx, outer_val, inner_idx, inner_val)
                    },
                )
            },
        );

        let expected: Vec<Vec<(usize, usize, usize, usize)>> = outer_items
            .iter()
            .enumerate()
            .map(|(outer_idx, &outer_val)| {
                inner_items
                    .iter()
                    .enumerate()
                    .map(|(inner_idx, &inner_val)| (outer_idx, outer_val, inner_idx, inner_val))
                    .collect()
            })
            .collect();
        assert_eq!(out, expected);
        assert_eq!(pool.available(), 0);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn permit_pool_releases_permits_on_panic() {
        let pool = PermitPool::new(4);
        let items: Vec<usize> = (0..8).collect();

        let worker_panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            par_map_with_pool(
                &pool,
                &items,
                4,
                None,
                || (),
                |_, work| work(),
                |idx, _| {
                    if idx == 3 {
                        panic!("intentional test panic");
                    }
                    idx
                },
            )
        }));
        assert!(worker_panic.is_err());
        assert_eq!(pool.available(), 3);

        let ctx_panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            par_map_with_pool(
                &pool,
                &items,
                4,
                None,
                || -> usize { panic!("intentional make_ctx panic") },
                |_, work| work(),
                |idx, _| idx,
            )
        }));
        assert!(ctx_panic.is_err());
        assert_eq!(pool.available(), 3);

        let recovered = par_map_with_pool(
            &pool,
            &items,
            4,
            None,
            || (),
            |_, work| work(),
            |idx, &val| idx + val,
        );
        let expected: Vec<usize> = items.iter().enumerate().map(|(i, &v)| i + v).collect();
        assert_eq!(recovered, expected);
        assert_eq!(pool.available(), 3);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn par_map_with_stack_nested_global_pool_bounded() {
        let live_workers = AtomicUsize::new(0);
        let peak_workers = AtomicUsize::new(0);
        let outer_items: Vec<usize> = (0..6).collect();
        let inner_items: Vec<usize> = (0..6).collect();

        let out = par_map_with_stack(
            &outer_items,
            4,
            Some(2 * 1024 * 1024),
            || (),
            |_, work| {
                let _guard = enter_worker(&live_workers, &peak_workers);
                work();
            },
            |outer_idx, &outer_val| {
                par_map_with_stack(
                    &inner_items,
                    8,
                    None,
                    || (),
                    |_, work| {
                        let _guard = enter_worker(&live_workers, &peak_workers);
                        work();
                    },
                    |inner_idx, &inner_val| (outer_idx, outer_val, inner_idx, inner_val),
                )
            },
        );

        let expected: Vec<Vec<(usize, usize, usize, usize)>> = outer_items
            .iter()
            .enumerate()
            .map(|(outer_idx, &outer_val)| {
                inner_items
                    .iter()
                    .enumerate()
                    .map(|(inner_idx, &inner_val)| (outer_idx, outer_val, inner_idx, inner_val))
                    .collect()
            })
            .collect();
        assert_eq!(out, expected);
        assert_eq!(live_workers.load(Ordering::Acquire), 0);
        assert!(1 + peak_workers.load(Ordering::Acquire) <= global_pool().capacity);
    }
}
