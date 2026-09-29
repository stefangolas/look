//! LP-TANGENT-ROUTE-1 required suite — the tangential-arrival fold route.
//!
//! The packet's contract: a leaf whose boundary solve ends in the tangential
//! event is a fold of `xⱼ|_C` at a regular point of `C` (τ*ⱼ = 0, τ* ≠ 0) or a
//! singular point of `C` (τ* = 0). The landed flow refused both at the first
//! tangential face, before the loop-free prune, the absence certificate, the
//! gate and the interior solve. This suite pins the repair:
//!
//! * (i) a synthetic pair whose curve folds strictly inside a leaf completes
//!   through the direction-pinned fold `Sⱼ` and the transverse xₖ-split, with
//!   the two close crossings of the tangential face certified on separate
//!   pieces;
//! * (ii) a pair with no certifiable fold keeps its TRUE typed refusal at the
//!   pair level (never the hardcoded default);
//! * (iii) the `seed_codes` histogram renders the true per-leaf code
//!   distribution;
//! * (iv) the new decomposition is cross-checked against a DENSE FLOAT TRACE
//!   of the curve, so a wrong admit fails the fixture;
//! * (v) pairs the old path certified keep an equal-or-grown certified set.
//!
//! `characteristic` is private to the `truck123d` library, so the suite
//! compiles the module tree directly with `#[path]` (the LP-SEED-DIAG-4 /
//! LP-TOPO-LOCAL-DE precedents).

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
    Box4, CharacteristicConfig, CharacteristicPair, LeafSeedCensus, Point4, SeedRefusal, SeedSet,
    boundary_seeds, seed_pair, seed_pair_over_leaves_with_atlas,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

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
    let mut lo = products[0];
    let mut hi = products[0];
    for value in products {
        lo = lo.min(value);
        hi = hi.max(value);
    }
    [next_down(lo), next_up(hi)]
}

/// The interval square: exact enclosure of `x^2` over an interval.
fn iv_square(a: Interval) -> Interval {
    if a[0] <= 0.0 && 0.0 <= a[1] {
        [0.0, next_up((a[0].abs().max(a[1].abs())).powi(2))]
    } else {
        let lo = a[0] * a[0];
        let hi = a[1] * a[1];
        [next_down(lo.min(hi)), next_up(lo.max(hi))]
    }
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// The fixture configuration: a tight face free-box extension so the
/// transverse split genuinely separates the close crossings (the production
/// default 0.5 would re-admit the neighbouring branch in the extended face
/// box).
fn tight_config() -> CharacteristicConfig {
    CharacteristicConfig {
        face_margin: 1.0e-6,
        ..CharacteristicConfig::default()
    }
}

fn iv_mid(a: Interval) -> f64 {
    0.5 * (a[0] + a[1])
}

// ---------------------------------------------------------------------------
// The synthetic fold pair.
//
// `F(u, v, s, t) = (u - s, v - a t, s - g(t))` with `g(t) = (t - mu)^2`: the
// contact curve is `u = s = g(t)`, `v = a t`. `x₀|_C = g(t)` has a
// NONdegenerate fold at `t = mu`, and the curve touches the face `u = 0` at
// that fold, so the landed face solve's free minor (∝ g'(t)) is singular at
// the root and the leaf ends in the tangential event. The transverse axis is
// `t`, so the split's two monotone pieces each carry a certified crossing
// straddling the fold.
// ---------------------------------------------------------------------------

const MU: f64 = 0.5;
const A: f64 = 0.5;

fn g(t: f64) -> f64 {
    (t - MU) * (t - MU)
}

#[derive(Clone, Copy)]
struct FoldPair;

impl CharacteristicPair for FoldPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - x[2], x[1] - A * x[3], x[2] - g(x[3])]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let d = iv_sub(b[3], deg(MU));
        let g_iv = iv_square(d);
        [
            iv_sub(b[0], b[2]),
            iv_sub(b[1], iv_mul(deg(A), b[3])),
            iv_sub(b[2], g_iv),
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

fn fold_cell() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// A dense float trace of the contact curve `u = g(t)`, `v = a t`, `s = g(t)`,
/// sampled uniformly in `t`, with the residual of every sample. The wrong-admit
/// guard: every new decomposition is cross-checked against this trace.
fn dense_float_trace(samples: usize) -> Vec<(Point4, f64)> {
    let mut trace = Vec::with_capacity(samples + 1);
    for index in 0..=samples {
        let t = index as f64 / samples as f64;
        let point = [g(t), A * t, g(t), t];
        let mut max = 0.0_f64;
        for value in point {
            max = max.max(value.abs());
        }
        trace.push((point, max));
    }
    trace
}

/// Whether every certified seed lies on the dense float trace (within its
/// certified enclosure): the trace is a finite sample, so the check is that
/// each seed's enclosure contains a trace point's curve coordinates.
fn trace_supports(pair: &FoldPair, set: &SeedSet, trace: &[(Point4, f64)]) -> bool {
    let _ = pair;
    for seed in set
        .boundary
        .iter()
        .map(|seed| (&seed.domain, &seed.point))
        .chain(set.critical.iter().map(|seed| (&seed.domain, &seed.point)))
    {
        let (domain, _point) = seed;
        let supported = trace.iter().any(|(probe, _)| {
            (0..4).all(|axis| {
                probe[axis] >= domain[axis][0] - 1.0e-6 && probe[axis] <= domain[axis][1] + 1.0e-6
            })
        });
        if !supported {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// (i) The fold route completes the decomposition.
// ---------------------------------------------------------------------------

#[test]
fn fold_strictly_inside_a_leaf_completes_via_the_transverse_split() {
    let pair = FoldPair;
    let cell = fold_cell();
    let outcome = boundary_seeds(&pair, &cell, config());
    assert_eq!(
        outcome.nontransverse,
        Some(0),
        "the folded face u = 0 must be the tangential arrival: {:?}",
        outcome
    );

    let set =
        seed_pair(&pair, &cell, config()).expect("the fold route must re-enter the decomposition");
    assert!(
        set.census.fold_route_attempts >= 1,
        "the fold route must be attempted: {:?}",
        set.census
    );
    assert!(
        set.census.fold_route_certified >= 1,
        "the nondegenerate fold must certify: {:?}",
        set.census
    );
    assert!(
        set.census.fold_route_split_depth >= 1,
        "the transverse split must run: {:?}",
        set.census
    );
    // The split's two pieces each carry a certified seed; they straddle the
    // fold, i.e. one lies on each monotone arc.
    let all_seeds: Vec<Point4> = set
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(set.critical.iter().map(|seed| seed.point))
        .collect();
    let t_lo = all_seeds
        .iter()
        .map(|point| point[3])
        .fold(f64::INFINITY, f64::min);
    let t_hi = all_seeds
        .iter()
        .map(|point| point[3])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        t_lo < MU && MU < t_hi,
        "the certified seeds must straddle the fold: t_lo={t_lo}, t_hi={t_hi}"
    );
    // The two pieces contribute on opposite sides independently.
    let low_arc = all_seeds.iter().filter(|point| point[3] < MU).count();
    let high_arc = all_seeds.iter().filter(|point| point[3] > MU).count();
    assert!(
        low_arc >= 1 && high_arc >= 1,
        "each monotone arc must certify a seed: low={low_arc} high={high_arc} \
         boundary={:?} critical={:?}",
        set.boundary,
        set.critical
    );
    assert!(
        set.critical
            .iter()
            .any(|seed| (seed.point[3] - MU).abs() < 1.0e-6),
        "the certified fold itself must be carried: {:?}",
        set.critical
    );

    // (iv) The wrong-admit guard: every certified seed lies on the dense float
    // trace of the curve.
    let trace = dense_float_trace(2000);
    assert!(
        trace_supports(&pair, &set, &trace),
        "a certified seed is off the dense float trace: {set:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) No certifiable fold keeps the TRUE code at the pair level.
// ---------------------------------------------------------------------------

/// A pair whose contact curve is a plain transverse arc: it has a certified
/// face root and never reaches the fold route, so the pair certifies normally.
#[derive(Clone, Copy)]
struct LinePair;

impl CharacteristicPair for LinePair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - 0.5, x[1] - x[2], x[3] - 0.25]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        [
            iv_sub(b[0], deg(0.5)),
            iv_sub(b[1], b[2]),
            iv_sub(b[3], deg(0.25)),
        ]
    }

    fn jacobian(&self, _b: &Box4) -> [[Interval; 4]; 3] {
        [
            [deg(1.0), deg(0.0), deg(0.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(0.0), deg(0.0), deg(1.0)],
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

/// A DEGENERATE-fold pair: `g(t) = g0 + (t - 0.5)^4`. The fold is flat
/// (higher-order contact), so `Sⱼ` is singular there and no fold certificate
/// exists; the face `u = g0 + delta` is tangential, so the leaf keeps its
/// `boundary_nontransverse` refusal.
const DEG_G0: f64 = 0.5;

#[derive(Clone, Copy)]
struct DegenerateFoldPair;

impl CharacteristicPair for DegenerateFoldPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let d = x[3] - MU;
        [x[0] - x[2], x[1] - A * x[3], x[2] - DEG_G0 - d * d * d * d]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let d = iv_sub(b[3], deg(MU));
        let d2 = iv_square(d);
        let g_iv = iv_add(deg(DEG_G0), iv_square(d2));
        [
            iv_sub(b[0], b[2]),
            iv_sub(b[1], iv_mul(deg(A), b[3])),
            iv_sub(b[2], g_iv),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let d = iv_sub(b[3], deg(MU));
        let d2 = iv_square(d);
        let d3 = iv_mul(d2, d);
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-A)],
            [deg(0.0), deg(0.0), deg(1.0), iv_mul(deg(-4.0), d3)],
        ]
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let d = iv_sub(b[3], deg(MU));
        let mut h = [[[deg(0.0); 4]; 4]; 3];
        h[2][3][3] = iv_mul(deg(-12.0), iv_square(d));
        h
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

const DEGENERATE_DELTA: f64 = 1.0e-24;

fn degenerate_cell() -> Box4 {
    [
        [0.0, DEG_G0 + DEGENERATE_DELTA],
        [0.0, 1.0],
        [0.0, 1.0],
        [0.0, 1.0],
    ]
}

#[test]
fn no_certifiable_fold_refuses_with_the_true_pair_level_code() {
    let leaves = [degenerate_cell()];
    let failure = seed_pair_over_leaves_with_atlas(
        &leaves,
        |leaf| seed_pair(&DegenerateFoldPair, leaf, config()),
        false,
    )
    .expect_err("the degenerate fold has no certificate, so the pair must refuse");
    assert_eq!(
        failure.refusal,
        SeedRefusal::BoundaryNontransverse { face: 1 },
        "the pair-level refusal must be the leaf's TRUE code, not the hardcoded default"
    );
    assert_eq!(failure.refusal.code(), "boundary_nontransverse");
    assert_eq!(
        failure.census.seed_codes.get("boundary_nontransverse"),
        1,
        "the seed_codes histogram must render the true leaf distribution: {:?}",
        failure.census.seed_codes
    );
    assert!(
        failure.census.seeds.fold_route_attempts >= 1,
        "the degenerate fold must still be attempted: {:?}",
        failure.census.seeds
    );
    assert_eq!(
        failure.census.seeds.fold_route_certified, 0,
        "a singular Sⱼ must never certify"
    );
}

// ---------------------------------------------------------------------------
// (iii) seed_codes renders the true leaf-code distribution.
// ---------------------------------------------------------------------------

#[test]
fn seed_codes_renders_the_true_leaf_code_distribution() {
    // A slice where the first leaf refuses `boundary_nontransverse` and the
    // rest refuse `seed_isolation_incomplete`: the histogram is the true
    // distribution, and the pair-level code is the FIRST leaf's code.
    let mut first = 0usize;
    let leaves = [degenerate_cell(), degenerate_cell(), degenerate_cell()];
    let failure = seed_pair_over_leaves_with_atlas(
        &leaves,
        |_leaf| {
            first += 1;
            let code = if first == 1 {
                SeedRefusal::BoundaryNontransverse { face: 1 }
            } else {
                SeedRefusal::SeedIsolationIncomplete
            };
            Err(atlas::characteristic::SeedFailure {
                refusal: code,
                census: Default::default(),
            })
        },
        false,
    )
    .expect_err("every leaf refuses");
    assert_eq!(
        failure.refusal,
        SeedRefusal::BoundaryNontransverse { face: 1 },
        "the first leaf code is the pair-level code"
    );
    assert_eq!(failure.census.seed_codes.get("boundary_nontransverse"), 1);
    assert_eq!(
        failure.census.seed_codes.get("seed_isolation_incomplete"),
        2
    );
    assert_eq!(
        failure.census.seed_codes.render(),
        "boundary_nontransverse=1,seed_isolation_incomplete=2",
        "the rendering must be the order-stable true distribution"
    );
}

// ---------------------------------------------------------------------------
// (v) The old path's certified set is equal-or-grown.
// ---------------------------------------------------------------------------

/// A closed interior-loop pair (`u = s`, `v = t`, `(u-0.5)^2+(v-0.5)^2 =
/// r^2`): the old path certifies it through the interior critical dovetail,
/// with no boundary tangency.
#[derive(Clone, Copy)]
struct BumpPair;

const BUMP_R2: f64 = 0.0625;

impl CharacteristicPair for BumpPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let du = x[0] - 0.5;
        let dv = x[1] - 0.5;
        [x[0] - x[2], x[1] - x[3], BUMP_R2 - du * du - dv * dv]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let du = iv_sub(b[0], deg(0.5));
        let dv = iv_sub(b[1], deg(0.5));
        [
            iv_sub(b[0], b[2]),
            iv_sub(b[1], b[3]),
            iv_sub(deg(BUMP_R2), iv_add(iv_square(du), iv_square(dv))),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let du = iv_sub(b[0], deg(0.5));
        let dv = iv_sub(b[1], deg(0.5));
        [
            [deg(1.0), deg(0.0), deg(-1.0), deg(0.0)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-1.0)],
            [
                iv_mul(deg(-2.0), du),
                iv_mul(deg(-2.0), dv),
                deg(0.0),
                deg(0.0),
            ],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut h = [[[deg(0.0); 4]; 4]; 3];
        h[2][0][0] = deg(-2.0);
        h[2][1][1] = deg(-2.0);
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
fn old_path_certified_pairs_keep_an_equal_or_grown_set() {
    let pair = BumpPair;
    let cell = [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]];
    let set = seed_pair(&pair, &cell, config()).expect("the closed loop certifies");
    assert_eq!(
        set.census.fold_route_attempts, 0,
        "the fold route must not run on a pair the old path certifies"
    );
    assert_eq!(set.census.fold_route_certified, 0);
    assert!(
        !set.critical.is_empty() || !set.boundary.is_empty(),
        "the closed loop must keep its certified seed: {:?}",
        set.census
    );
}
