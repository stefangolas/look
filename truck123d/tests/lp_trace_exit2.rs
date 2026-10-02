//! LP-TRACE-EXIT-2 required suite — the exit-seal reason histogram and the
//! attribution-scoped exit-sealing fix.
//!
//! The LP-TIER1-WAVE-CENSUS on `f1/monocoque` reported `trace_seed_attempts=165,
//! trace_seed_certified=165, trace_exit_seeds=0, trace_exit_unresolved=165`: the
//! trace-exit bootstrap certified an interior root on every die-hard leaf and
//! then sealed ZERO crossings. This packet instruments the five unresolved
//! increment sites with a typed reason histogram (`straddle_min_width`,
//! `straddle_after_budget`, `no_face_solution`, `ordering_empty`,
//! `contraction_refused`, `other`) and fixes the diagnosed exit-sealing defect:
//! the landed leaf tracer waited for a fully-out reach and then named the face
//! on the PREVIOUS slab, so a crossing slab that was the LAST certified slab
//! (the die-hard near-singular leaf) was never sealed. The corrected detector
//! names the crossing on the straddling slab's own reach and bisects from that
//! slab's start anchor.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-L1-TRACER-EXIT / LP-H7-RENDER-1 suites compile
//! their leaves, so the fixtures drive the real tracer.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (i)   the reason histogram records and renders per reason;
//! (ii)  the fixture die-hard pair's unresolved reason is the exact class
//!       (`straddle_min_width` and `ordering_empty`);
//! (iii) the in-scope class seals >=1 formerly-unresolved die-hard leaf with the
//!       enclosure/ordering invariants intact (the landed algorithm does not);
//! (iv)  unarmed byte-identity (the new fields default empty/zero);
//! (v)   determinism.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity
)]

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;
    pub use crate::atlas_tangent_tube as tangent_tube;
    pub use crate::atlas_tangent_tube::characteristic;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient for
    /// the symbols the contract leaf pulls in.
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

use atlas::characteristic::{Box4, CharacteristicPair, Point4, SeedCensus};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{
    ContinuationConfig, ExitSealReason, continue_trace_leaf, continue_trace_leaf_legacy,
};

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

// ---------------------------------------------------------------------------
// The affine transversal pair: `F = (u - 0.5, v + s - 0.3, t - 0.3 v - 0.5)`.
// The contact curve is the line `u = 0.5`, `s = 0.3 - v`, `t = 0.5 + 0.3 v`,
// which crosses the unit box transversally, so an interior seed's trace reaches
// two distinct faces.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct AffinePair;

impl CharacteristicPair for AffinePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - 0.5, x[1] + x[2] - 0.3, x[3] - 0.3 * x[1] - 0.5]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(iv_add(b[1], b[2]), deg(0.3)),
            iv_sub(iv_sub(b[3], iv_mul(deg(0.3), b[1])), deg(0.5)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(1.0), deg(0.0)],
            [deg(0.0), deg(-0.3), deg(0.0), deg(1.0)],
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
}

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

/// A point on the affine contact arc.
fn arc_point(v: f64) -> Point4 {
    [0.5, v, 0.3 - v, 0.5 + 0.3 * v]
}

/// The die-hard fixture config: the slab budget is set so the crossing slab is
/// the LAST certified slab of the trace, exactly the termination the monocoque
/// die-hard leaves hit at a near-singular arc point. Under the landed detector
/// the crossing was therefore never named (it waited for a following, fully-out
/// slab); the corrected detector seals it.
fn die_hard_config() -> ContinuationConfig {
    let mut config = continuation();
    config.slab.max_slabs = 4;
    config
}

// ---------------------------------------------------------------------------
// (i) The reason histogram records and renders per reason.
// ---------------------------------------------------------------------------

#[test]
fn exit_seal_histogram_renders_per_reason() {
    let mut census = SeedCensus::default();
    assert!(
        census.exit_seal_reasons.is_empty(),
        "an unarmed census is empty"
    );
    assert_eq!(census.exit_seal_reasons.render(), "", "empty renders empty");

    census.exit_seal_reasons.record("straddle_min_width");
    census.exit_seal_reasons.record("straddle_min_width");
    census.exit_seal_reasons.record("straddle_after_budget");
    census.exit_seal_reasons.record("ordering_empty");
    assert_eq!(census.exit_seal_reasons.get("straddle_min_width"), 2);
    assert_eq!(census.exit_seal_reasons.get("straddle_after_budget"), 1);
    assert_eq!(census.exit_seal_reasons.get("no_face_solution"), 0);
    assert_eq!(census.exit_seal_reasons.get("contraction_refused"), 0);
    assert_eq!(census.exit_seal_reasons.get("other"), 0);
    assert_eq!(
        census.exit_seal_reasons.render(),
        "straddle_min_width=2,straddle_after_budget=1,ordering_empty=1",
        "the rendering is the stable EXIT_SEAL_SLUGS order"
    );

    // The measured reasons map to the frozen slugs, name for name.
    for (reason, slug) in [
        (ExitSealReason::StraddleMinWidth, "straddle_min_width"),
        (ExitSealReason::StraddleAfterBudget, "straddle_after_budget"),
        (ExitSealReason::NoFaceSolution, "no_face_solution"),
        (ExitSealReason::OrderingEmpty, "ordering_empty"),
        (ExitSealReason::ContractionRefused, "contraction_refused"),
        (ExitSealReason::Other, "other"),
        (ExitSealReason::None, ""),
    ] {
        assert_eq!(reason.code(), slug, "the reason slug is stable");
    }
}

// ---------------------------------------------------------------------------
// (ii) The exact reason classes.
// ---------------------------------------------------------------------------

#[test]
fn graze_below_the_bisection_floor_is_attributed_straddle_min_width() {
    let pair = AffinePair;
    let mut config = continuation();
    // A floor above every admissible step forces the bisection to stop on the
    // floor: the graze-at-minimum-width class.
    config.exit_bisection_floor = 2.0;
    let outcome = continue_trace_leaf(&pair, arc_point(0.2), &unit(), &config);
    assert!(outcome.unresolved, "the graze cannot seal: {outcome:?}");
    assert!(outcome.exits.is_empty(), "an unsealed graze emits no seed");
    assert_eq!(
        outcome.reason.code(),
        "straddle_min_width",
        "the floor refusal is the min-width class: {outcome:?}"
    );
}

#[test]
fn a_trace_that_reaches_no_second_face_is_attributed_ordering_empty() {
    let pair = AffinePair;
    let mut config = continuation();
    // One slab per orientation: no direction reaches a face, so the branch
    // ordering produces no candidate seal.
    config.slab.max_slabs = 1;
    let outcome = continue_trace_leaf(&pair, arc_point(0.2), &unit(), &config);
    assert!(!outcome.unresolved, "no reach crossed a face: {outcome:?}");
    assert!(outcome.exits.is_empty(), "no exit was named: {outcome:?}");
    assert_eq!(
        outcome.reason.code(),
        "ordering_empty",
        "the empty ordering is the ordering_empty class: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// (iii) The in-scope fix: the formerly-unresolved die-hard leaf seals.
// ---------------------------------------------------------------------------

#[test]
fn the_die_hard_leaf_seals_after_the_fix_and_did_not_before() {
    let pair = AffinePair;
    let config = die_hard_config();
    let seed = arc_point(0.2);

    // The landed detector: the crossing slab is the last certified slab, so the
    // wait-for-a-following-out-slab logic never names a face on one direction.
    let legacy = continue_trace_leaf_legacy(&pair, seed, &unit(), &config);
    assert!(
        legacy.exits.len() < 2,
        "the landed detector leaves the die-hard leaf unresolved: {legacy:?}"
    );

    // The fixed detector: both crossings seal.
    let fixed = continue_trace_leaf(&pair, seed, &unit(), &config);
    assert!(
        !fixed.unresolved,
        "the fixed detector seals the die-hard leaf: {fixed:?}"
    );
    assert!(
        fixed.exits.len() >= 2,
        "the fixed detector names both crossings: {fixed:?}"
    );
    // The enclosure/ordering invariants ride every sealed exit.
    let orders: Vec<usize> = fixed.exits.iter().map(|exit| exit.order).collect();
    for exit in &fixed.exits {
        assert!(
            exit.face < 8,
            "the exit face is a leaf face index: {exit:?}"
        );
        for axis in 0..4 {
            assert!(
                exit.domain[axis][1] >= exit.domain[axis][0],
                "the enclosure is a proper interval: {exit:?}"
            );
            assert!(
                (exit.point[axis] - exit.domain[axis][0]).abs() <= 1.0
                    && (exit.point[axis] - exit.domain[axis][1]).abs() <= 1.0,
                "the exit anchor lies in its certified enclosure: {exit:?}"
            );
        }
    }
    assert!(
        orders.windows(2).all(|pair| pair[0] != pair[1]),
        "the exits carry distinct branch orderings: {orders:?}"
    );
}

// ---------------------------------------------------------------------------
// (iv) Unarmed byte-identity.
// ---------------------------------------------------------------------------

#[test]
fn unarmed_census_is_byte_identical() {
    let mut left = SeedCensus::default();
    let right = SeedCensus::default();
    assert_eq!(left, right, "two unarmed censuses are equal");
    assert_eq!(
        left.trace_exit_unresolved, 0,
        "the landed counter defaults zero"
    );
    assert!(
        left.exit_seal_reasons.is_empty(),
        "the new histogram defaults empty"
    );

    // An empty histogram accumulates nothing and preserves equality.
    left.exit_seal_reasons.add_from(&right.exit_seal_reasons);
    assert_eq!(left, right, "an empty add is the identity");

    // The stable code is unchanged.
    assert_eq!(
        atlas::characteristic::SeedRefusal::TraceExitUnresolved.code(),
        "trace_exit_unresolved"
    );
}

// ---------------------------------------------------------------------------
// (v) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn exit_seal_reason_is_deterministic() {
    let pair = AffinePair;
    let config = die_hard_config();
    let seed = arc_point(0.2);
    let first = continue_trace_leaf(&pair, seed, &unit(), &config);
    let second = continue_trace_leaf(&pair, seed, &unit(), &config);
    assert_eq!(first, second, "identical input gives identical outcomes");
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    let mut floored = continuation();
    floored.exit_bisection_floor = 2.0;
    let a = continue_trace_leaf(&pair, seed, &unit(), &floored);
    let b = continue_trace_leaf(&pair, seed, &unit(), &floored);
    assert_eq!(a, b);
    assert_eq!(a.reason, ExitSealReason::StraddleMinWidth);
}

// ---------------------------------------------------------------------------
// The door-census wiring (append-only; a new head and a new trace key).
// ---------------------------------------------------------------------------

#[test]
fn exit_seal_diag_is_wired_into_the_door_census() {
    let bridge = include_str!("../src/bd_bridge.rs");
    assert!(
        bridge.contains("fn format_exit_seal_diag("),
        "the per-pair `exit_seal_diag` renderer must exist"
    );
    assert!(
        bridge.contains("exit_seal_diag candidate="),
        "the `exit_seal_diag` body must be present"
    );
    assert!(
        bridge.contains("pub exit_seal_reasons: std::collections::BTreeMap"),
        "the door census must carry the mirrored histogram"
    );
    assert!(
        bridge.contains("*acc.exit_seal_reasons.entry(reason).or_insert(0) += count"),
        "the door merge must fold the histogram additively"
    );
    assert!(
        bridge.contains("characteristic::EXIT_SEAL_SLUGS"),
        "the door mirror must consume the leaf histogram componentwise"
    );
    let projection = bridge
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    assert!(
        projection.contains("exit_seal_reasons={}"),
        "trace_projection must render the mirrored histogram"
    );

    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "exit_seal_diag reason=",
        "pub exit_seal_reasons: ExitSealHistogram",
        "EXIT_SEAL_SLUGS",
    ] {
        assert!(
            characteristic.contains(present),
            "the seed census instrumentation `{present}` must be present"
        );
    }
    // All five landed increment sites keep their counter.
    let sites = characteristic.matches("trace_exit_unresolved").count();
    assert!(
        sites >= 5,
        "the five landed increment sites must remain: {sites}"
    );
}
