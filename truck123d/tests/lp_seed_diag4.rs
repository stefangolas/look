//! LP-SEED-DIAG-4 required suite — the minimal discriminators for the empty
//! probe ledger on the production path.
//!
//! LP-SEED-DIAG-3-CENSUS bounded one contradiction: the production
//! `solve_direction_inner` call site answered 9,720 times, the probe push sits
//! sixteen lines later, the arm ran (the per-pair emission lines printed), and
//! no rayon exists in the module — yet the ledger drained `probes=0` on all 233
//! pairs deterministically. This suite pins the three thread-independent
//! atomic discriminators (H-THREAD / H-FLAG / H-PATH) that a single corpus run
//! decides:
//!
//! * (i) H-THREAD: with the ledger armed on one thread, the push site reports
//!   `ok > 0`, the drained ledger reports `probes > 0`, and every recorded
//!   `push_thread` equals the arming thread's id hash;
//! * (ii) H-FLAG: with the ledger disarmed but the site reached, `flagoff`
//!   increments while `ok` stays `0`;
//! * (iii) H-PATH: the whole-cell and R-leaf interior entries and the
//!   release-only gate partition each charge their own counter, so the corpus
//!   run can tell which entry the direction solves traverse;
//! * (iv) The instruments are verdict-neutral: the certified outcome is
//!   byte-identical armed and unarmed (Theorem-19 posture).
//!
//! `bd_bridge` and `characteristic` are private to the `truck123d` library, so
//! the suite compiles the module tree directly with `#[path]` (the
//! LP-SEED-DIAG-2 / LP-SEED-DIAG-3 precedents).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::redundant_closure,
    clippy::approx_constant,
    dead_code,
    unused_imports
)]

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
#[path = "../src/atlas/characteristic.rs"]
pub mod characteristic;
#[path = "../src/atlas/chart_inclusion.rs"]
pub mod chart_inclusion;
#[path = "../src/atlas/contract.rs"]
pub mod contract;
#[path = "../src/exceptions.rs"]
mod exceptions;
#[path = "../src/facade.rs"]
mod facade;
#[path = "../src/gil.rs"]
mod gil;
#[path = "../src/glb_emit.rs"]
mod glb_emit;
#[path = "../src/marshal.rs"]
mod marshal;
#[path = "../src/python.rs"]
mod python;
#[path = "../src/atlas/refusal.rs"]
pub mod refusal;
#[path = "../src/atlas/scheduler.rs"]
pub mod scheduler;

mod atlas {
    pub use crate::{characteristic, chart_inclusion, contract, refusal, scheduler};
}

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, CriticalOutcome, DovetailDomain, NodeKey,
    Point4, RecursiveGateParams, drain_seed_probe_site_census, interior_critical_seeds,
    interior_critical_seeds_over_domain, recursive_gate_partition, reset_seed_probe_diag,
    seed_probe_arm_thread, seed_probe_diag, with_seed_probe_diag,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

use bd_bridge::membership::{
    cover_batch_parallel_origin, origin_fold_totals, reset_phase0_census, reset_work_budget,
};
use python::binding::VolumeRow;

// ---------------------------------------------------------------------------
// Serialize the counter-sensitive fixtures: the site counters are process-wide,
// so concurrent tests in this binary would race the per-pair deltas.
// ---------------------------------------------------------------------------

static DIAG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    DIAG_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirrors of the leaf's private operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

// ---------------------------------------------------------------------------
// The synthetic E4-answering pair (the LP-TOPO-E4-ENTRY shape): G(x) is exact
// and full-rank on the E4 route, while the landed evaluator's square Jacobian
// is singular, so the shared site's `e4_propose` is the only arm that proposes.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct E4ProbePair {
    e4: bool,
}

impl CharacteristicPair for E4ProbePair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, point[2] - 0.5]
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        [
            iv_sub(box_[0], deg(0.5)),
            iv_sub(box_[1], deg(0.5)),
            iv_sub(box_[2], deg(0.5)),
        ]
    }

    fn jacobian(&self, _box_: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(1.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn e4_residual(&self, point: Point4) -> Option<[f64; 3]> {
        if self.e4 {
            Some([point[0] - 0.5, point[1] - 0.5, point[2] - 0.5])
        } else {
            None
        }
    }

    fn e4_gradient(&self, _point: Point4) -> Option<[[f64; 4]; 3]> {
        if self.e4 {
            Some([
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ])
        } else {
            None
        }
    }
}

/// The R-leaf dovetail domain: one Residual leaf at the unit cell.
fn single_leaf_domain() -> DovetailDomain {
    DovetailDomain {
        leaves: vec![(NodeKey::root(), unit())],
        retired: 0,
        retired_nodes: Vec::new(),
    }
}

fn whole_cell(pair: &E4ProbePair) -> CriticalOutcome {
    interior_critical_seeds(pair, &unit(), config())
}

// ---------------------------------------------------------------------------
// (i) H-THREAD: ok>0, drained probes>0, and the pushing thread is the arm
//     thread on a single thread.
// ---------------------------------------------------------------------------

#[test]
fn armed_single_thread_pushes_and_drains_on_the_same_thread() {
    let _guard = lock();
    let pair = E4ProbePair { e4: true };

    reset_seed_probe_diag();
    let recorded = with_seed_probe_diag(true, || {
        let outcome = whole_cell(&pair);
        assert!(
            outcome.directions_tried > 0,
            "the whole-cell dovetail must run: {outcome:?}"
        );
        seed_probe_diag().probes.len()
    });
    let site = drain_seed_probe_site_census();

    assert!(site.site > 0, "the push site must be reached: {site:?}");
    assert!(site.ok > 0, "the armed site must push: {site:?}");
    assert_eq!(
        site.flagoff, 0,
        "an armed single-thread run must never charge flagoff: {site:?}"
    );
    assert!(recorded > 0, "the drained ledger must carry the probes");

    let arm = seed_probe_arm_thread();
    let diag = seed_probe_diag();
    assert_eq!(diag.probes.len(), recorded, "the drained count is stable");
    assert!(
        diag.probes.iter().all(|record| record.push_thread == arm),
        "every push must land on the arm thread (H-THREAD); arm={arm}, pushes={:?}",
        diag.probes
            .iter()
            .map(|record| record.push_thread)
            .collect::<Vec<_>>()
    );
    reset_seed_probe_diag();
}

// ---------------------------------------------------------------------------
// (ii) H-FLAG: the site is reached with the ledger disarmed, so `flagoff`
//      increments and `ok` stays zero.
// ---------------------------------------------------------------------------

#[test]
fn disarmed_site_reached_charges_flagoff_only() {
    let _guard = lock();
    let pair = E4ProbePair { e4: true };

    reset_seed_probe_diag();
    with_seed_probe_diag(false, || {
        let _ = whole_cell(&pair);
    });
    let site = drain_seed_probe_site_census();

    assert!(
        site.site > 0,
        "the site must be reached even disarmed: {site:?}"
    );
    assert!(
        site.flagoff > 0,
        "a disarmed reach must charge flagoff: {site:?}"
    );
    assert_eq!(site.ok, 0, "a disarmed reach must not push: {site:?}");
    assert_eq!(
        seed_probe_diag().probes.len(),
        0,
        "the unarmed ledger stays empty"
    );
    reset_seed_probe_diag();
}

// ---------------------------------------------------------------------------
// (iii) H-PATH: each interior entry and the release-only gate partition charge
//       their own counter through the production entry.
// ---------------------------------------------------------------------------

#[test]
fn path_probe_charges_sdi_and_both_interior_entries() {
    let _guard = lock();
    let pair = E4ProbePair { e4: true };

    reset_seed_probe_diag();
    let _ = whole_cell(&pair);
    let whole = drain_seed_probe_site_census();
    assert!(
        whole.sdi_calls > 0,
        "solve_direction_inner must run: {whole:?}"
    );
    assert!(
        whole.entries_whole_cell > 0,
        "the whole-cell interior entry must be counted: {whole:?}"
    );
    assert_eq!(
        whole.entries_over_domain, 0,
        "the over-domain entry must not be charged by the whole-cell path: {whole:?}"
    );

    reset_seed_probe_diag();
    let _ = interior_critical_seeds_over_domain(&pair, &single_leaf_domain(), config());
    let domain = drain_seed_probe_site_census();
    assert!(
        domain.sdi_calls > 0,
        "the R-leaf dovetail must reach solve_direction_inner: {domain:?}"
    );
    assert!(
        domain.entries_over_domain > 0,
        "the R-leaf interior entry must be counted: {domain:?}"
    );
    assert_eq!(
        domain.entries_whole_cell, 0,
        "the whole-cell entry must not be charged by the R-leaf path: {domain:?}"
    );

    reset_seed_probe_diag();
    let _ = recursive_gate_partition(&pair, &unit(), config(), RecursiveGateParams::default());
    let gate = drain_seed_probe_site_census();
    assert!(
        gate.gate_partitions > 0,
        "the gate partition must be counted when driven: {gate:?}"
    );
    reset_seed_probe_diag();
}

// ---------------------------------------------------------------------------
// (iv) The instruments are verdict-neutral: armed and unarmed agree exactly.
// ---------------------------------------------------------------------------

#[test]
fn instruments_are_verdict_neutral() {
    let _guard = lock();
    let pair = E4ProbePair { e4: true };

    let off = with_seed_probe_diag(false, || whole_cell(&pair));
    let on = with_seed_probe_diag(true, || whole_cell(&pair));
    assert_eq!(
        off, on,
        "the site counters must not move any certified value"
    );
    reset_seed_probe_diag();
}

// ---------------------------------------------------------------------------
// (v) The origin increment/fold discriminators charge on the cover batch.
// ---------------------------------------------------------------------------

fn plane_row(z0: f64) -> VolumeRow {
    VolumeRow {
        numerator: vec![
            vec![[0.0, 0.0, z0], [0.0, 1.0, z0]],
            vec![[1.0, 0.0, z0], [1.0, 1.0, z0]],
        ],
        weights: vec![vec![1.0, 1.0], vec![1.0, 1.0]],
        orientation: 1.0,
    }
}

fn with_pool<R>(threads: usize, f: impl FnOnce() -> R + Send) -> R
where
    R: Send,
{
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .expect("the rayon pool builds");
    pool.install(f)
}

#[test]
fn origin_increment_and_fold_totals_charge() {
    let _guard = lock();
    let patches = vec![plane_row(0.0), plane_row(5.0)];
    let others = vec![plane_row(0.0), plane_row(10.0), plane_row(-10.0)];

    let (inc_before, fold_before) = origin_fold_totals();
    reset_work_budget();
    reset_phase0_census();
    let _ = with_pool(4, || {
        cover_batch_parallel_origin(&patches, &others, 3).expect("parallel batch cover")
    });
    let (inc_after, fold_after) = origin_fold_totals();

    assert!(
        inc_after > inc_before,
        "the increment site must fire: before={inc_before}, after={inc_after}"
    );
    assert!(
        fold_after > fold_before,
        "the fold site must receive the increments: before={fold_before}, after={fold_after}"
    );
}

// ---------------------------------------------------------------------------
// Source pins for the diagnosis devices.
// ---------------------------------------------------------------------------

#[test]
fn seed_diag4_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "static SEED_PROBE_SITE_REACHED",
        "static SEED_PROBE_PUSH_OK",
        "static SEED_PROBE_FLAG_OFF",
        "static SEED_PROBE_SDI_CALLS",
        "static SEED_PROBE_ENTRIES_OVER_DOMAIN",
        "static SEED_PROBE_ENTRIES_WHOLE_CELL",
        "static SEED_PROBE_GATE_PARTITIONS",
        "pub struct SeedProbeSiteCensus",
        "pub fn seed_probe_site_census(",
        "pub fn drain_seed_probe_site_census(",
        "pub fn seed_probe_arm_thread(",
        "pub push_thread: u64",
        "site={} ok={} flagoff={} sdi_calls={}",
    ] {
        assert!(
            source.contains(present),
            "the LP-SEED-DIAG-4 device `{present}` must exist in characteristic.rs"
        );
    }

    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "static ORIGIN_INC_TOTAL",
        "static ORIGIN_FOLD_TOTAL",
        "pub fn origin_fold_totals(",
        "pub fn format_origin_fold_diag(",
        "ORIGIN_INC_TOTAL.fetch_add(1",
        "ORIGIN_FOLD_TOTAL.fetch_add(",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-SEED-DIAG-4 device `{present}` must exist in bd_bridge.rs"
        );
    }
}
