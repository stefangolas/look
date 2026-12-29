#![deny(clippy::unwrap_used)]

//! WIT-1: runtime witnesses at the sites the linter lists.
//!
//! A witness only records. It never changes a value, a branch, a grade or a
//! refusal. The registry is process-wide and deterministic: events are keyed by
//! `(site, what)`, margins are aggregated per site into four log bins plus the
//! closest approach to the decision cliff `|gap / tol - 1|`.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// The margin histogram and cliff distance of one witness site.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarginRecord {
    /// Decision counts in `[0, 0.1)`, `[0.1, 1)`, `[1, 10)`, `[10, inf)`.
    pub bins: [u64; 4],
    /// The smallest `|gap / tol - 1|` seen at this site.
    pub min_cliff: Option<f64>,
    /// Every margin decision recorded at this site.
    pub decisions: u64,
}

/// A deterministic copy of the whole witness registry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WitnessSnapshot {
    /// Event counts in `(site, what)` order.
    pub events: BTreeMap<(&'static str, &'static str), u64>,
    /// Margin records in site order.
    pub margins: BTreeMap<&'static str, MarginRecord>,
}

#[derive(Clone, Debug, Default)]
struct SiteWitness {
    margins: Option<MarginRecord>,
}

static REGISTRY: Mutex<BTreeMap<&'static str, SiteWitness>> = Mutex::new(BTreeMap::new());

/// Event counters: one shard per (site, what) per thread, so counting takes
/// no lock and no thread writes another's counter. A snapshot sums the
/// shards; a reset zeroes them.
type Shards = Vec<std::sync::Arc<std::sync::atomic::AtomicU64>>;
static EVENTS: Mutex<BTreeMap<(&'static str, &'static str), Shards>> = Mutex::new(BTreeMap::new());

fn events() -> std::sync::MutexGuard<'static, BTreeMap<(&'static str, &'static str), Shards>> {
    match EVENTS.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

type ShardMap = std::collections::HashMap<
    (usize, usize, usize, usize),
    std::sync::Arc<std::sync::atomic::AtomicU64>,
>;

thread_local! {
    /// This thread's shard per (site, what), keyed by the strings' addresses
    /// and lengths (one literal per call site; equal text from two call
    /// sites shares the key's registry entry through its own shard).
    static SHARDS: std::cell::RefCell<ShardMap> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

fn registry() -> std::sync::MutexGuard<'static, BTreeMap<&'static str, SiteWitness>> {
    match REGISTRY.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Counts one event at `site.what`.
pub fn event(site: &'static str, what: &'static str) {
    event_by(site, what, 1);
}

/// Counts one event only when `condition` holds.
pub fn event_if(site: &'static str, what: &'static str, condition: bool) {
    if condition {
        event(site, what);
    }
}

/// One witness record held back by [`capture`].
#[derive(Clone, Debug)]
pub enum Captured {
    /// An event count.
    Event(&'static str, &'static str, u64),
    /// A margin decision.
    Margin(&'static str, f64, f64),
}

thread_local! {
    static CAPTURE: std::cell::RefCell<Option<Vec<Captured>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f` with this thread's witnesses held back instead of recorded, and
/// returns them; [`replay`] records them later, so work computed
/// speculatively counts only if it is used.
pub fn capture<R>(f: impl FnOnce() -> R) -> (R, Vec<Captured>) {
    let previous = CAPTURE.with(|slot| slot.borrow_mut().replace(Vec::new()));
    let result = f();
    let captured = CAPTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let captured = slot.take().unwrap_or_default();
        *slot = previous;
        captured
    });
    (result, captured)
}

/// Records witnesses held back by [`capture`].
pub fn replay(captured: &[Captured]) {
    for record in captured {
        match *record {
            Captured::Event(site, what, count) => event_by(site, what, count),
            Captured::Margin(site, gap, tol) => margin(site, gap, tol),
        }
    }
}

/// Holds one record back when this thread is capturing.
fn held(record: Captured) -> bool {
    CAPTURE.with(|slot| {
        if let Some(buffer) = slot.borrow_mut().as_mut() {
            buffer.push(record);
            true
        } else {
            false
        }
    })
}

/// Counts `count` events at `site.what`.
pub fn event_by(site: &'static str, what: &'static str, count: u64) {
    if count == 0 {
        return;
    }
    if held(Captured::Event(site, what, count)) {
        return;
    }
    let key = (
        site.as_ptr() as usize,
        site.len(),
        what.as_ptr() as usize,
        what.len(),
    );
    SHARDS.with(|shards| {
        let mut shards = shards.borrow_mut();
        let shard = shards.entry(key).or_insert_with(|| {
            let shard = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
            events()
                .entry((site, what))
                .or_default()
                .push(shard.clone());
            shard
        });
        shard.fetch_add(count, std::sync::atomic::Ordering::Relaxed);
    });
}

/// Records one tolerance decision. The ratio `gap / tol` lands in one of four
/// log bins, and the site keeps the smallest distance to the cliff at ratio 1.
pub fn margin(site: &'static str, gap: f64, tol: f64) {
    if held(Captured::Margin(site, gap, tol)) {
        return;
    }
    // H-3: reject non-finite or non-positive tolerances
    if !gap.is_finite() || !tol.is_finite() || tol <= 0.0 {
        return;
    }
    let ratio = gap / tol;
    // H-3: the four log bins of the packet
    let bin = if ratio < 0.1 {
        0
    } else if ratio < 1.0 {
        1
    } else if ratio < 10.0 {
        2
    } else {
        3
    };
    // H-3: distance to the decision cliff at ratio 1
    let cliff = (ratio - 1.0).abs();
    let mut registry = registry();
    let record = registry
        .entry(site)
        .or_default()
        .margins
        .get_or_insert_with(MarginRecord::default);
    record.decisions += 1;
    if let Some(slot) = record.bins.get_mut(bin) {
        *slot += 1;
    }
    record.min_cliff = Some(match record.min_cliff {
        Some(current) if current <= cliff => current,
        _ => cliff,
    });
}

impl MarginRecord {
    /// Records one margin decision locally (the same binning as [`margin`]),
    /// for a hot loop that flushes once with [`margin_merge`].
    pub fn record(&mut self, gap: f64, tol: f64) {
        if !gap.is_finite() || !tol.is_finite() || tol <= 0.0 {
            return;
        }
        let ratio = gap / tol;
        let bin = if ratio < 0.1 {
            0
        } else if ratio < 1.0 {
            1
        } else if ratio < 10.0 {
            2
        } else {
            3
        };
        let cliff = (ratio - 1.0).abs();
        self.decisions += 1;
        if let Some(slot) = self.bins.get_mut(bin) {
            *slot += 1;
        }
        self.min_cliff = Some(match self.min_cliff {
            Some(current) if current <= cliff => current,
            _ => cliff,
        });
    }

    /// Counts `count` decisions known to lie in the `[10, inf)` bin without
    /// their individual cliff distances (each is at least 9, so they move
    /// `min_cliff` only at a site that never saw a nearer decision).
    pub fn record_far(&mut self, count: u64) {
        self.decisions += count;
        self.bins[3] += count;
    }
}

/// Merges a locally accumulated margin record into the registry under one
/// lock: the same totals as one [`margin`] call per decision.
pub fn margin_merge(site: &'static str, local: &MarginRecord) {
    if local.decisions == 0 {
        return;
    }
    let mut registry = registry();
    let record = registry
        .entry(site)
        .or_default()
        .margins
        .get_or_insert_with(MarginRecord::default);
    record.decisions += local.decisions;
    for (slot, add) in record.bins.iter_mut().zip(local.bins.iter()) {
        *slot += add;
    }
    if let Some(cliff) = local.min_cliff {
        record.min_cliff = Some(match record.min_cliff {
            Some(current) if current <= cliff => current,
            _ => cliff,
        });
    }
}

/// Copies the registry into deterministic order.
pub fn snapshot() -> WitnessSnapshot {
    let mut counts = BTreeMap::new();
    for (key, shards) in events().iter() {
        let count: u64 = shards
            .iter()
            .map(|shard| shard.load(std::sync::atomic::Ordering::Relaxed))
            .sum();
        if count > 0 {
            counts.insert(*key, count);
        }
    }
    let events = counts;
    let registry = registry();
    let mut margins = BTreeMap::new();
    for (site, witness) in registry.iter() {
        if let Some(record) = &witness.margins {
            margins.insert(*site, record.clone());
        }
    }
    WitnessSnapshot { events, margins }
}

/// Clears every event and margin.
pub fn reset() {
    for shards in events().values() {
        for shard in shards {
            shard.store(0, std::sync::atomic::Ordering::Relaxed);
        }
    }
    registry().clear();
}

/// Renders the one-line `G-WIT` record of a snapshot.
pub fn g_line(snapshot: &WitnessSnapshot) -> String {
    let mut parts = vec!["G-WIT".to_string()];
    for ((site, what), count) in &snapshot.events {
        parts.push(format!("{site}.{what}={count}"));
    }
    for (site, record) in &snapshot.margins {
        let [b0, b1, b2, b3] = record.bins;
        let cliff = record
            .min_cliff
            .map(|value| format!("{value:.6e}"))
            .unwrap_or_else(|| "none".to_string());
        parts.push(format!("margin {site}=[{b0},{b1},{b2},{b3}]"));
        parts.push(format!("min_cliff={cliff}"));
    }
    parts.join(" ")
}

#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Serializes the planted witness tests across modules (they share the registry).
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    match TEST_LOCK.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[cfg(test)]
mod tests {
    trait TestExpect<T> {
        fn must(self, msg: &str) -> T;
    }
    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }
    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    use super::*;

    #[test]
    fn events_are_counted_per_site_and_what() {
        let _guard = test_lock();
        reset();
        event("wit_unit_a", "first");
        event("wit_unit_a", "first");
        event("wit_unit_a", "second");
        event_by("wit_unit_b", "first", 3);
        let snapshot = snapshot();
        assert_eq!(snapshot.events.get(&("wit_unit_a", "first")), Some(&2));
        assert_eq!(snapshot.events.get(&("wit_unit_a", "second")), Some(&1));
        assert_eq!(snapshot.events.get(&("wit_unit_b", "first")), Some(&3));
        reset();
    }

    #[test]
    fn margins_bin_at_the_bin_edges() {
        let _guard = test_lock();
        reset();
        margin("wit_unit_edges", 0.0, 1.0); // H-3: bin 0
        margin("wit_unit_edges", 0.1, 1.0); // H-3: bin 1 (lower edge)
        margin("wit_unit_edges", 0.999, 1.0); // H-3: bin 1
        margin("wit_unit_edges", 1.0, 1.0); // H-3: bin 2 (cliff)
        margin("wit_unit_edges", 9.999, 1.0); // H-3: bin 2
        margin("wit_unit_edges", 10.0, 1.0); // H-3: bin 3 (upper edge)
        let snapshot = snapshot();
        let record = snapshot
            .margins
            .get("wit_unit_edges")
            .must("the site has a margin record");
        assert_eq!(record.bins, [1, 2, 2, 1]);
        assert_eq!(record.decisions, 6);
        assert_eq!(record.min_cliff, Some(0.0));
        reset();
    }

    #[test]
    fn snapshot_and_g_line_are_deterministic() {
        let _guard = test_lock();
        reset();
        event("wit_unit_zzz", "event");
        event("wit_unit_aaa", "event");
        margin("wit_unit_mmm", 2.0, 1.0); // H-3: bin 2

        // One snapshot rendered twice: the registry is process-global and
        // other lib tests running the cover in parallel add events between
        // two snapshots (test_lock only serializes the witness tests), which
        // made a two-snapshot comparison flaky.
        let snapshot = snapshot();
        let first = g_line(&snapshot);
        let second = g_line(&snapshot);
        assert_eq!(first, second);
        let aaa = first.find("wit_unit_aaa.event").must("aaa is rendered");
        let zzz = first.find("wit_unit_zzz.event").must("zzz is rendered");
        assert!(aaa < zzz, "events render in site order: {first}");
        assert!(first.contains("margin wit_unit_mmm=[0,0,1,0]")); // H-3: bin 2
        assert!(first.contains("min_cliff=1.000000e0")); // H-3: |2 - 1|
        reset();
    }

    #[test]
    fn reset_clears_every_site() {
        let _guard = test_lock();
        event("wit_unit_reset", "event");
        margin("wit_unit_reset", 0.5, 1.0); // H-3: one margin decision
        reset();
        let snapshot = snapshot();
        assert!(!snapshot.events.contains_key(&("wit_unit_reset", "event")));
        assert!(!snapshot.margins.contains_key("wit_unit_reset"));
        let line = g_line(&snapshot);
        assert!(!line.contains("wit_unit_reset"));
    }
}

/// Prints one sub-stage wall time when `LOOK_STAGE_TIMING=1` (diagnostic
/// only; quick-profile timings are ratios, not performance numbers).
pub fn stage_time(label: &str, started: std::time::Instant, detail: &str) {
    if super::dlog::on() {
        let text = if detail.is_empty() {
            label.to_string()
        } else {
            format!("{label} {detail}")
        };
        super::dlog::timed("time", "stage", started)
            .text(|| text)
            .emit();
    }
    if std::env::var("LOOK_STAGE_TIMING").as_deref() == Ok("1") {
        eprintln!(
            "TIMING {label} {:.3}s {detail}",
            started.elapsed().as_secs_f64()
        );
    }
}
