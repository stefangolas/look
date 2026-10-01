//! LP-H7-RENDER-1 (Part B) required suite — the trace-exit boundary route and
//! its leaf-scoped tracer.
//!
//! The packet chains landed pieces that were never chained: the E4 float
//! proposal -> the direction-pinned Krawczyk certificate (`certify_direction_root`)
//! -> the leaf-scoped two-direction trace (`continue_trace_leaf`) whose sealed
//! face exits become the seeds.
//!
//! `characteristic` (through `tangent_tube`) is compiled here directly with
//! `#[path]`, exactly as the LP-L1-TRACER-EXIT / 2N2 / 2N3 suites compile their
//! leaves, so the fixtures drive the real tracer and the real certificate.
//!
//! Coverage (PACKET.md done-when 2, the test-build-reachable subset):
//!
//! (i)   a synthetic transversal pair traced from an interior seed returns BOTH
//!       crossings as sealed `TraceExitSeed`s (distinct branch orderings);
//! (ii)  a graze below the certification resolution refuses `unresolved` (never
//!       a silent drop);
//! (iii) `certify_direction_root` certifies the constant-pinning-row system;
//! (iv)  the leaf trace is deterministic;
//! (v)   `trace_exit_unresolved` is the stable typed code;
//! (vi)  the production route order (`split -> fold -> trace-exit`) and the
//!       leaf-tracer wiring are present in the production leaf.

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

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in. The names mirror the frozen
    /// spec §26 slugs.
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

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedRefusal, certify_direction_root,
    seed_pair,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::tangent_tube::{ContinuationConfig, continue_trace_leaf};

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

fn iv_square(a: Interval) -> Interval {
    if a[0] <= 0.0 && 0.0 <= a[1] {
        [0.0, next_up((a[0].abs().max(a[1].abs())).powi(2))]
    } else {
        let lo = a[0] * a[0];
        let hi = a[1] * a[1];
        [next_down(lo.min(hi)), next_up(lo.max(hi))]
    }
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

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn continuation() -> ContinuationConfig {
    ContinuationConfig::default()
}

/// A point on the contact arc.
fn arc_point(v: f64) -> Point4 {
    [0.5, v, 0.3 - v, 0.5 + 0.3 * v]
}

// ---------------------------------------------------------------------------
// (i) Two sealed exits, distinct branch orderings.
// ---------------------------------------------------------------------------

#[test]
fn leaf_trace_reports_both_crossings_as_sealed_exits() {
    let pair = AffinePair;
    let seed = arc_point(0.2);
    let outcome = continue_trace_leaf(&pair, seed, &unit(), &continuation());
    assert!(
        !outcome.unresolved,
        "the transversal trace seals both exits: {outcome:?}"
    );
    assert_eq!(
        outcome.exits.len(),
        2,
        "one interior seed yields both crossings: {outcome:?}"
    );
    assert_ne!(
        outcome.exits[0].order, outcome.exits[1].order,
        "the two exits carry distinct branch orderings"
    );
    for exit in &outcome.exits {
        assert!(
            exit.face < 8,
            "the exit face is a leaf face index: {exit:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (ii) A graze below the certification resolution refuses unresolved.
// ---------------------------------------------------------------------------

#[test]
fn graze_below_the_bisection_floor_is_unresolved_never_dropped() {
    let pair = AffinePair;
    let seed = arc_point(0.2);
    let mut config = continuation();
    config.exit_bisection_floor = 2.0;
    let outcome = continue_trace_leaf(&pair, seed, &unit(), &config);
    assert!(
        outcome.unresolved,
        "an exit that cannot seal is the typed unresolved event: {outcome:?}"
    );
    assert!(
        outcome.exits.is_empty(),
        "an unsealed graze emits no exit seed: {outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// (iii) The constant-pinning-row certificate.
// ---------------------------------------------------------------------------

#[test]
fn certify_direction_root_certifies_the_constant_row_system() {
    let pair = AffinePair;
    let x_hat = arc_point(0.2);
    let d = [0.0, -1.0, 1.0, -0.3];
    let radius = 1.0e-4;
    let domain: Box4 = std::array::from_fn(|k| [x_hat[k] - radius, x_hat[k] + radius]);
    let cert = certify_direction_root(&pair, d, x_hat, &domain)
        .expect("the direction-pinned root certifies at a regular arc point");
    for axis in 0..4 {
        assert!(
            (cert.root[axis] - x_hat[axis]).abs() <= 1.0e-3,
            "the certified root is the arc point: {cert:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (iv) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn leaf_trace_is_deterministic() {
    let pair = AffinePair;
    let seed = arc_point(0.2);
    let first = continue_trace_leaf(&pair, seed, &unit(), &continuation());
    let second = continue_trace_leaf(&pair, seed, &unit(), &continuation());
    assert_eq!(first, second, "identical input gives identical exits");
}

// ---------------------------------------------------------------------------
// (v) The stable typed code.
// ---------------------------------------------------------------------------

#[test]
fn trace_exit_unresolved_is_the_stable_code() {
    assert_eq!(
        SeedRefusal::TraceExitUnresolved.code(),
        "trace_exit_unresolved"
    );
}

// ---------------------------------------------------------------------------
// (vi) The production route order and the leaf-tracer wiring.
// ---------------------------------------------------------------------------

#[test]
fn production_route_order_is_split_then_fold_then_trace_exit() {
    let source = include_str!("../src/atlas/characteristic.rs");
    let split = source
        .find("if let Some(result) = split_route_attempt(")
        .expect("the split route is wired");
    let fold = source
        .find("if let Some(result) = fold_route_attempt(")
        .expect("the fold route is wired");
    let trace = source
        .find("if let Some(result) = trace_exit_route(")
        .expect("the trace-exit route is wired");
    assert!(
        split < fold && fold < trace,
        "route order must be split -> fold -> trace-exit: {split} {fold} {trace}"
    );
    assert!(
        source.contains("super::continue_trace_leaf("),
        "the route consumes the leaf-scoped tracer"
    );
    assert!(
        source.contains("pub fn certify_direction_root"),
        "the constant-pinning-row certificate is present"
    );
    assert!(
        source.contains("SeedRefusal::BoundaryNontransverse { face }"),
        "the typed refusal remains the fall-through"
    );
}

/// A synthetic tangential-arrival pair (the fold route's domain): it must not
/// reach the trace-exit route, whose E4 arm is inert without an E4 net, so the
/// earlier routes' outcomes stay byte-identical.
#[derive(Clone, Copy)]
struct FoldPair;

const MU: f64 = 0.5;
const A: f64 = 0.5;

fn g(t: f64) -> f64 {
    (t - MU) * (t - MU)
}

impl CharacteristicPair for FoldPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - x[2], x[1] - A * x[3], x[2] - g(x[3])]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let d = iv_sub(b[3], deg(MU));
        [
            iv_sub(b[0], b[2]),
            iv_sub(b[1], iv_mul(deg(A), b[3])),
            iv_sub(b[2], iv_square(d)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let d = iv_sub(b[3], deg(MU));
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-A)],
            [deg(0.0), deg(0.0), deg(1.0), iv_mul(deg(-2.0), d)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut h = [[[deg(0.0); 4]; 4]; 3];
        h[2][3][3] = deg(-2.0);
        h
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

#[test]
fn earlier_routes_keep_their_outcome_on_a_pair_without_an_e4_net() {
    let pair = FoldPair;
    let cell = unit();
    let set = seed_pair(&pair, &cell, config()).expect("the fold route completes the pair");
    assert!(
        set.census.fold_route_certified >= 1,
        "the landed fold route still certifies: {:?}",
        set.census
    );
    assert_eq!(
        set.census.trace_seed_attempts, 0,
        "the trace-exit route is inert without an E4 net (the earlier routes run first)"
    );
}
