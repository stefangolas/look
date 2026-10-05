//! LP-DIEHARD-DUMP-1 required suite -- the one-shot per-event die-hard
//! characterization dump.
//!
//! The die-hard class is already known (CERT-FIXTURE-1, DIEHARD-TANGENT-1,
//! COFACOTOR-DD-1, DISJOINT-ROUTE-1); what was missing was the DISTRIBUTION:
//! one run that dumps the complete per-event state from which the fix (or the
//! boundary declaration) is designed once. This packet lands the dump and its
//! fixtures. It is INSTRUMENTATION ONLY: no decision path reads the dump, the
//! event outcomes are byte-identical, and the dump renders only when the
//! in-process sink is armed or `LOOK_TRACE` is set.
//!
//! `characteristic` (through `tangent_tube`) is compiled here with `#[path]`,
//! exactly as the LP-COFACOTOR-DD-1 and LP-DIEHARD-TANGENT-1 suites compile
//! their leaves, so the fixtures drive the real trace entries.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments,
    dead_code
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/homogeneous.rs"]
pub mod atlas_homogeneous;

#[path = "../src/atlas/tangent.rs"]
pub mod atlas_tangent;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_homogeneous as homogeneous;
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;

    pub mod refusal {
        #[allow(clippy::enum_variant_names)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum AtlasRefusal {
            CoincidentSupportUncertified,
            TransversalityUncertified,
            UnsupportedPatchRepresentation,
            SeparationCertificateUnavailable,
            TraceTopologyBudgetExceeded,
            TraceChartUncertified,
            TraceAdjacencyUncertified,
            TraceRegularityInsufficient,
            ArrangementUncertified,
            ResolvedFluxUncertified,
            RefinementBudgetExceeded,
            DepthLimitExceeded,
        }
    }
}

use std::path::PathBuf;

use atlas::characteristic::{Box4, CharacteristicPair, DiehardPatchNet, DiehardSurface, Point4};
use atlas::chart_inclusion::Interval;
use atlas::tangent_tube::{
    ContinuationConfig, DirectionTermination, arm_diehard_dump, clear_diehard_identity,
    continue_trace_leaf_certified_enclosed_compensated, diehard_dump_records, reset_diehard_dump,
    set_diehard_identity,
};

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (mirrors of the leaf's private operators).
// ---------------------------------------------------------------------------

fn deg(x: f64) -> Interval {
    [x, x]
}

fn iv_add(a: Interval, b: Interval) -> Interval {
    [a[0] + b[0], a[1] + b[1]]
}

fn iv_sub(a: Interval, b: Interval) -> Interval {
    [a[0] - b[1], a[1] - b[0]]
}

fn iv_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo, hi]
}

fn box4() -> Box4 {
    [[0.25, 0.75]; 4]
}

fn root() -> Point4 {
    [0.5; 4]
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

fn surface() -> DiehardSurface {
    DiehardSurface {
        p: DiehardPatchNet {
            rows: 2,
            cols: 2,
            control: vec![
                [0.0, 0.0, 0.0],
                [0.5, 0.0, 0.0],
                [0.0, 0.5, 0.0],
                [0.5, 0.5, 0.0],
            ],
            weights: vec![1.0; 4],
            box_uv: [deg(0.0), deg(1.0)],
        },
        q: DiehardPatchNet {
            rows: 2,
            cols: 2,
            control: vec![
                [0.0, 0.0, 0.1],
                [0.5, 0.0, 0.1],
                [0.0, 0.5, 0.1],
                [0.5, 0.5, 0.1],
            ],
            weights: vec![1.0; 4],
            box_uv: [deg(0.0), deg(1.0)],
        },
        root: root(),
    }
}

// ---------------------------------------------------------------------------
// The collapse pair: a constant rank-2 Jacobian. Every float point minor is
// exactly zero AND the exact minors are zero, so both the compensated and the
// interval enclosures straddle zero and the loud `zero_norm` marker fires.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct CollapsePair;

impl CharacteristicPair for CollapsePair {
    fn residual(&self, point: Point4) -> [f64; 3] {
        [point[0] - 0.5, point[1] - 0.5, 0.0]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [iv_sub(b[0], deg(0.5)), iv_sub(b[1], deg(0.5)), deg(0.0)]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(0.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(0.0); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn diehard_surface(&self) -> Option<DiehardSurface> {
        Some(surface())
    }
}

// ---------------------------------------------------------------------------
// The stall pair: a constant rank-3 Jacobian (a nonzero float cofactor) with a
// huge interval Hessian bound, so `certify_slab` rejects the acceptance
// quadratic at every halving and the direction terminates at the step floor.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct StallPair;

impl CharacteristicPair for StallPair {
    fn residual(&self, _point: Point4) -> [f64; 3] {
        [1.0, 0.0, 0.0]
    }

    fn residual_interval(&self, _b: &Box4) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(1.0)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        [[[deg(1.0e6); 4]; 4]; 3]
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn diehard_surface(&self) -> Option<DiehardSurface> {
        Some(surface())
    }
}

// ---------------------------------------------------------------------------
// Key presence helpers.
// ---------------------------------------------------------------------------

fn has_key(line: &str, key: &str) -> bool {
    line.split_whitespace()
        .filter_map(|token| token.split_once('='))
        .any(|(name, _)| name == key)
}

fn assert_common_keys(line: &str) {
    assert!(line.starts_with("diehard_dump "), "prefixed: {line}");
    for key in ["trigger", "pair_p", "pair_q", "leaf", "dir", "root"] {
        assert!(has_key(line, key), "missing key {key}: {line}");
    }
    for axis in 0..4 {
        for stem in ["r_lo", "r_hi", "box_half", "minor"] {
            if stem == "minor" {
                assert!(has_key(line, &format!("minor{axis}_hi")), "{line}");
                assert!(has_key(line, &format!("minor{axis}_lo")), "{line}");
            } else {
                assert!(has_key(line, &format!("{stem}{axis}")), "{line}");
            }
        }
    }
    for row in 0..3 {
        for col in 0..4 {
            assert!(has_key(line, &format!("jac_half{row}_{col}")), "{line}");
        }
    }
    assert!(has_key(line, "surface"), "{line}");
}

// ---------------------------------------------------------------------------
// (i) A constructed collapse event emits a complete dump record (every key
// present), including the surface export.
// ---------------------------------------------------------------------------

#[test]
fn zero_norm_collapse_emits_a_complete_record() {
    reset_diehard_dump();
    set_diehard_identity(7, 11, 3);
    arm_diehard_dump();
    let outcome = continue_trace_leaf_certified_enclosed_compensated(
        &CollapsePair,
        root(),
        &box4(),
        &box4(),
        &continuation(),
    );
    let records = diehard_dump_records();
    assert_eq!(records.len(), 1, "exactly one collapse record: {records:?}");
    let line = &records[0];
    assert_common_keys(line);
    assert!(has_key(line, "trigger"), "{line}");
    assert!(line.contains("trigger=zero_norm"), "{line}");
    assert!(line.contains("pair_p=7"), "{line}");
    assert!(line.contains("pair_q=11"), "{line}");
    assert!(line.contains("leaf=3"), "{line}");
    assert!(line.contains("dir=0"), "{line}");
    assert!(line.contains("surface=p:rows=2;cols=2;"), "{line}");
    assert_eq!(
        outcome.soundness,
        Some("certified_root_cofactor_zero"),
        "the collapse marker fires"
    );
    reset_diehard_dump();
}

// ---------------------------------------------------------------------------
// (ii) A constructed stall emits the ladder record.
// ---------------------------------------------------------------------------

#[test]
fn step_floor_stall_emits_the_ladder_record() {
    reset_diehard_dump();
    set_diehard_identity(2, 5, 9);
    arm_diehard_dump();
    let _ = continue_trace_leaf_certified_enclosed_compensated(
        &StallPair,
        root(),
        &box4(),
        &box4(),
        &continuation(),
    );
    let records = diehard_dump_records();
    assert!(!records.is_empty(), "at least one stall record");
    for line in &records {
        assert_common_keys(line);
        assert!(line.contains("trigger=step_floor"), "{line}");
        assert!(has_key(line, "ladder"), "{line}");
        assert!(has_key(line, "final_width"), "{line}");
        assert!(has_key(line, "contraction"), "{line}");
    }
    let first = &records[0];
    let ladder = first
        .split_whitespace()
        .find_map(|token| token.strip_prefix("ladder="))
        .expect("ladder value");
    assert!(
        ladder.split(',').count() >= 2,
        "the halving loop took several steps: {ladder}"
    );
    reset_diehard_dump();
}

// ---------------------------------------------------------------------------
// (iii) The record count matches the exit-seal histogram in the fixture run.
// The stall slug is the direction termination `step_floor`; the fixture's
// histogram proxy is the returned `direction_terms` (the same source the
// exit-seal site string `exits_lt_2:d0:+:step_floor,...` is built from).
// ---------------------------------------------------------------------------

#[test]
fn record_counts_match_the_direction_termination_histogram() {
    reset_diehard_dump();
    set_diehard_identity(2, 5, 9);
    arm_diehard_dump();
    let outcome = continue_trace_leaf_certified_enclosed_compensated(
        &StallPair,
        root(),
        &box4(),
        &box4(),
        &continuation(),
    );
    let records = diehard_dump_records();
    let dumped = records
        .iter()
        .filter(|line| line.contains("trigger=step_floor"))
        .count();
    let terminated = outcome
        .direction_terms
        .iter()
        .filter(|term| **term == DirectionTermination::StepFloor)
        .count();
    assert_eq!(
        dumped, terminated,
        "every step_floor termination carries exactly one dump record"
    );
    assert_eq!(dumped, 2, "both directions stalled at the floor");
    reset_diehard_dump();
}

// ---------------------------------------------------------------------------
// (iv) Trace-off is a no-op: with the in-process sink disarmed no record is
// captured, and the event outcome is byte-identical to the armed run.
// ---------------------------------------------------------------------------

#[test]
fn sink_disarmed_is_a_no_op() {
    let program = || {
        continue_trace_leaf_certified_enclosed_compensated(
            &CollapsePair,
            root(),
            &box4(),
            &box4(),
            &continuation(),
        )
    };
    reset_diehard_dump();
    let disarmed = program();
    assert!(
        diehard_dump_records().is_empty(),
        "the disarmed sink captures nothing"
    );
    set_diehard_identity(1, 1, 1);
    arm_diehard_dump();
    let armed = program();
    assert_eq!(diehard_dump_records().len(), 1, "the armed sink captures");
    assert_eq!(
        format!("{armed:?}"),
        format!("{disarmed:?}"),
        "the dump does not change the event outcome"
    );
    reset_diehard_dump();
    clear_diehard_identity();
}

// ---------------------------------------------------------------------------
// (v) Determinism: identical input gives an identical record set.
// ---------------------------------------------------------------------------

#[test]
fn the_dump_is_deterministic() {
    let run = || {
        reset_diehard_dump();
        set_diehard_identity(4, 6, 2);
        arm_diehard_dump();
        let _ = continue_trace_leaf_certified_enclosed_compensated(
            &StallPair,
            root(),
            &box4(),
            &box4(),
            &continuation(),
        );
        let records = diehard_dump_records();
        reset_diehard_dump();
        records
    };
    assert_eq!(run(), run(), "identical input gives identical records");
}

// ---------------------------------------------------------------------------
// The instrumented-run filing: the capture is written to
// probe_out/diehard_dump1/ (the corpus rows are filed separately).
// ---------------------------------------------------------------------------

fn report_dir() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.parent().expect("worktree root");
    root.join("probe_out").join("diehard_dump1")
}

#[test]
fn the_diehard_dump_is_filed() {
    reset_diehard_dump();
    set_diehard_identity(7, 11, 3);
    arm_diehard_dump();
    let _ = continue_trace_leaf_certified_enclosed_compensated(
        &CollapsePair,
        root(),
        &box4(),
        &box4(),
        &continuation(),
    );
    let collapse = diehard_dump_records();
    reset_diehard_dump();
    set_diehard_identity(2, 5, 9);
    arm_diehard_dump();
    let _ = continue_trace_leaf_certified_enclosed_compensated(
        &StallPair,
        root(),
        &box4(),
        &box4(),
        &continuation(),
    );
    let stall = diehard_dump_records();
    reset_diehard_dump();

    let json = format!(
        "{{\n  \"zero_norm\": [{}],\n  \"step_floor\": [{}]\n}}\n",
        collapse
            .iter()
            .map(|line| format!("\"{}\"", line.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(", "),
        stall
            .iter()
            .map(|line| format!("\"{}\"", line.replace('\\', "\\\\").replace('"', "\\\"")))
            .collect::<Vec<_>>()
            .join(", "),
    );
    let dir = report_dir();
    std::fs::create_dir_all(&dir).expect("create probe_out/diehard_dump1");
    std::fs::write(dir.join("fixture_records.json"), &json).expect("write the fixture records");
    assert!(json.contains("trigger=zero_norm"));
    assert!(json.contains("trigger=step_floor"));
}

// ---------------------------------------------------------------------------
// The production anchors stay present (the packet's E1-E3 and the dump seam).
// ---------------------------------------------------------------------------

#[test]
fn the_diehard_dump_anchors_are_present() {
    let tube = include_str!("../src/atlas/tangent_tube.rs");
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    assert!(tube.contains("zero_norm"));
    assert!(tube.contains("step_floor"));
    assert!(tube.contains("fn det3_dd"));
    assert!(tube.contains("diehard_dump"));
    assert!(tube.contains("pub fn emit_diehard_dump"));
    assert!(tube.contains("pub struct DiehardRecord"));
    assert!(characteristic.contains("fn diehard_surface"));
    assert!(characteristic.contains("pub struct DiehardSurface"));
}
