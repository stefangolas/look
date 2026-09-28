//! LP-GATE-DIAG-5 required suite — the gate-path instrument fixtures.
//!
//! DIAG-4 localized the failing cut's refusal to `recursive_gate_partition`
//! (totality violations 141 == refused pairs) but left the *why* open. This
//! suite pins the DIAG-5 side channel:
//!
//! * (i) a synthetic pair whose gate partition leaves a residual leaf emits
//!   `residual=1` and classifies the residual box (curve / free / degenerate);
//! * (ii) the totality-record dump renders one `totality_rec` line per consumed
//!   leaf;
//! * (iii) a curve-bearing residual box classifies `res_probe_curve`, a
//!   curve-free box `res_probe_free`, and a near-parallel-normal box
//!   `res_probe_degenerate`;
//! * (iv) the instrument is verdict-neutral: armed and unarmed gate partitions
//!   agree exactly (Theorem 19 posture).
//!
//! `bd_bridge` and `characteristic` are private to the `truck123d` library, so
//! the suite compiles the module tree directly with `#[path]` (the LP-SEED-DIAG
//! precedent).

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
    Box4, CharacteristicConfig, CharacteristicPair, Point4, RecursiveGateParams,
    ResidualProbeClass, classify_residual_box, format_gate_diag, format_totality_records,
    gate_diag, recursive_gate_partition, reset_gate_diag, with_seed_probe_diag,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

// ---------------------------------------------------------------------------
// Serialize the counter-sensitive fixtures.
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

fn iv_add(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] + b[0]), next_up(a[1] + b[1])]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// A cheap, bounded configuration so the gate's face/2-face solves terminate
/// quickly on the synthetic pairs.
fn bounded_config() -> CharacteristicConfig {
    CharacteristicConfig {
        max_nodes: 8,
        max_depth: 3,
        min_width: 1.0e-1,
        samples: 2,
        ..CharacteristicConfig::default()
    }
}

/// `h_min = 1` forces a residual verdict on the unit box (width 1) after the
/// E/T tests fail, so the probe has a residual leaf to classify.
fn force_residual_params() -> RecursiveGateParams {
    RecursiveGateParams {
        h_min: 1.0,
        n_max: 8,
        budget: None,
    }
}

// ---------------------------------------------------------------------------
// The synthetic pair: a rank-deficient curve, a curve-free linear system and a
// near-parallel-normal curve. All unit weight, so the cleared form is the
// quotient form and the probe runs on the landed evaluator.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum PairMode {
    /// `G = (p0 - 1/2, p1 - 1/2, 0)`: a rank-2 contact manifold inside the box,
    /// with perpendicular normals.
    Curve,
    /// `G = (p0 - 1/2, p1 - 1/2, 1)`: inconsistent, so the probe settles at the
    /// gap scale with no curve point.
    Free,
    /// `G = (p - 1/2)`: a full-rank contact point with parallel normals.
    Degenerate,
}

#[derive(Clone, Copy)]
struct DiagPair {
    mode: PairMode,
}

impl CharacteristicPair for DiagPair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        match self.mode {
            PairMode::Curve => [point[0] - 0.5, point[1] - 0.5, 0.0],
            PairMode::Free => [point[0] - 0.5, point[1] - 0.5, 1.0],
            PairMode::Degenerate => [point[0] - 0.5, point[1] - 0.5, point[2] - 0.5],
        }
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        match self.mode {
            PairMode::Curve => [
                iv_sub(box_[0], deg(0.5)),
                iv_sub(box_[1], deg(0.5)),
                deg(0.0),
            ],
            PairMode::Free => [
                iv_sub(box_[0], deg(0.5)),
                iv_sub(box_[1], deg(0.5)),
                deg(1.0),
            ],
            PairMode::Degenerate => [
                iv_sub(box_[0], deg(0.5)),
                iv_sub(box_[1], deg(0.5)),
                iv_sub(box_[2], deg(0.5)),
            ],
        }
    }

    fn jacobian(&self, _box_: &Box4) -> [[Interval; 4]; 3] {
        match self.mode {
            PairMode::Curve => [
                [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
            ],
            PairMode::Free => [
                [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
            ],
            PairMode::Degenerate => [
                [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
                [deg(0.0), deg(0.0), deg(1.0), deg(0.0)],
            ],
        }
    }

    fn hessian(&self, _box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        match self.mode {
            PairMode::Curve | PairMode::Free => [deg(1.0), deg(0.0), deg(0.0)],
            PairMode::Degenerate => [deg(1.0), deg(0.0), deg(0.0)],
        }
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        match self.mode {
            PairMode::Curve | PairMode::Free => [deg(0.0), deg(1.0), deg(0.0)],
            PairMode::Degenerate => [deg(1.0), deg(0.0), deg(0.0)],
        }
    }
}

// ---------------------------------------------------------------------------
// (i) The gate leaves a residual leaf and its probe classifies the box.
// ---------------------------------------------------------------------------

#[test]
fn gate_residual_leaf_emits_probe_classification() {
    let _guard = lock();
    let pair = DiagPair {
        mode: PairMode::Curve,
    };

    reset_gate_diag();
    let (_outcome, _partition, _subdiv, _census) = with_seed_probe_diag(true, || {
        recursive_gate_partition(&pair, &unit(), bounded_config(), force_residual_params())
    });
    let diag = gate_diag();

    assert!(
        diag.residual >= 1,
        "the gate partition must leave a residual leaf: {diag:?}"
    );
    assert!(
        diag.res_probe_curve >= 1,
        "the curve-bearing residual box must classify `curve`: {diag:?}"
    );
    assert_eq!(
        diag.res_probe_curve
            + diag.res_probe_free
            + diag.res_probe_degenerate
            + diag.res_probe_noconv,
        diag.residual,
        "every residual box lands in exactly one probe class: {diag:?}"
    );

    let line = format_gate_diag("refused:seed_direction_unresolved", &diag);
    assert!(
        line.starts_with("gate_diag verdict=refused:seed_direction_unresolved"),
        "the per-pair gate line must carry the verdict: {line}"
    );
    assert!(
        line.contains("residual=1"),
        "the gate line must report the residual count: {line}"
    );
    assert!(
        line.contains("res_probe_curve=1"),
        "the gate line must report the probe class: {line}"
    );
    reset_gate_diag();
}

// ---------------------------------------------------------------------------
// (ii) The totality-record dump renders one line per consumed leaf.
// ---------------------------------------------------------------------------

#[test]
fn totality_record_dump_renders_one_line_per_record() {
    let _guard = lock();
    let pair = DiagPair {
        mode: PairMode::Curve,
    };

    reset_gate_diag();
    let _ = with_seed_probe_diag(true, || {
        recursive_gate_partition(&pair, &unit(), bounded_config(), force_residual_params())
    });
    let diag = gate_diag();
    let dump = format_totality_records(&diag);

    assert!(
        !diag.totality_records.is_empty(),
        "the gate must emit at least one totality record: {diag:?}"
    );
    assert_eq!(
        dump.lines().count(),
        diag.totality_records.len(),
        "one `totality_rec` line per consumed leaf"
    );
    for line in dump.lines() {
        assert!(
            line.starts_with("totality_rec leaf="),
            "the dump line must name the leaf: {line}"
        );
        assert!(
            line.contains("consumer=recursive_gate_partition"),
            "the dump line must name the consumer path: {line}"
        );
        assert!(
            line.contains("verdict="),
            "the dump line must carry the verdict: {line}"
        );
    }
    reset_gate_diag();
}

// ---------------------------------------------------------------------------
// (iii) The float probe separates curve, free and degenerate boxes.
// ---------------------------------------------------------------------------

#[test]
fn classify_residual_box_separates_curve_free_degenerate() {
    let curve = DiagPair {
        mode: PairMode::Curve,
    };
    let free = DiagPair {
        mode: PairMode::Free,
    };
    let degenerate = DiagPair {
        mode: PairMode::Degenerate,
    };

    assert_eq!(
        classify_residual_box(&curve, &unit(), config()),
        ResidualProbeClass::Curve,
        "a curve-bearing box must classify `curve`"
    );
    assert_eq!(
        classify_residual_box(&free, &unit(), config()),
        ResidualProbeClass::Free,
        "a curve-free box must classify `free`"
    );
    assert_eq!(
        classify_residual_box(&degenerate, &unit(), config()),
        ResidualProbeClass::Degenerate,
        "a parallel-normal box must classify `degenerate`"
    );
}

// ---------------------------------------------------------------------------
// (iv) The instrument is verdict-neutral: armed and unarmed agree exactly.
// ---------------------------------------------------------------------------

#[test]
fn gate_instrument_is_verdict_neutral() {
    let _guard = lock();
    let pair = DiagPair {
        mode: PairMode::Curve,
    };

    reset_gate_diag();
    let off = with_seed_probe_diag(false, || {
        recursive_gate_partition(&pair, &unit(), bounded_config(), force_residual_params())
    });

    reset_gate_diag();
    let on = with_seed_probe_diag(true, || {
        recursive_gate_partition(&pair, &unit(), bounded_config(), force_residual_params())
    });

    assert_eq!(
        off, on,
        "the gate diagnostic must not move any certified value"
    );
    reset_gate_diag();
}

// ---------------------------------------------------------------------------
// Source pins for the diagnosis devices.
// ---------------------------------------------------------------------------

#[test]
fn gate_diag5_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "static GATE_DIAG",
        "pub struct GateDiag",
        "pub fn reset_gate_diag(",
        "pub fn gate_diag(",
        "pub fn format_gate_diag(",
        "pub fn format_totality_records(",
        "pub fn classify_residual_box<",
        "fn accumulate_gate_diag<",
        "fn residual_probe_newton<",
        "totality_rec leaf={} consumer={} verdict={}",
    ] {
        assert!(
            source.contains(present),
            "the LP-GATE-DIAG-5 device `{present}` must exist in characteristic.rs"
        );
    }
}
