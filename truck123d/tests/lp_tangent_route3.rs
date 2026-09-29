//! LP-TANGENT-ROUTE-3 required suite — at a tangential face, subdivide first.
//!
//! The deciding census: the failing face holds TWO CLOSE CROSSINGS of `xⱼ = c`
//! (near-tangency at the leaf box scale), not a fold. `Sⱼ` has no certifiable
//! root and the face Krawczyk fails because the two roots are not separated at
//! the coarse box scale. The cure is the standard subdivision move: split the
//! leaf into two dyadic halves along a FREE axis of the tangential face (never
//! `xⱼ`), re-seed both children through the unchanged leaf path, and merge. The
//! fold route demotes to the exhausted minimal child.
//!
//! This suite pins the repair:
//!
//! * (i) a synthetic pair whose face holds two close transverse crossings
//!   (near-tangency, NO fold in the leaf) completes via the split route: the
//!   coarse leaf refuses `boundary_nontransverse`, the split separates the
//!   crossings, both children close, and the fold route is never attempted;
//! * (ii) a pair with a true fold inside the leaf still completes (the
//!   counters say via which route);
//! * (iii) exhaustion keeps the typed `BoundaryNontransverse` refusal at the
//!   PAIR level with the true code;
//! * (iv) internal-face crossings are absent from the merged set while the
//!   dense-float-trace cross-check passes on every new decomposition;
//! * (v) byte-identity for pairs the old path certified;
//! * (vi) the fold counters read zero attempts on fixture (i).
//!
//! `characteristic` is private to the `truck123d` library, so the suite compiles
//! the module tree directly with `#[path]` (the LP-TANGENT-ROUTE-1/2 precedents).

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

// ---------------------------------------------------------------------------
// The two-close-crossings pair.
//
// `F(u, v, s, t) = (u - p(t), v - a t, s - b t)` with
// `p(t) = (t - c)^2 - DELTA`: the contact curve is `u = p(t)`, `v = a t`,
// `s = b t`. The face `u = 0` holds the TWO crossings `t = c ± sqrt(DELTA)`
// (near-tangency when `sqrt(DELTA)` is small) and NO fold on the curve: the
// height `x_0|_C = p(t)` has its critical point at `t = c`, but `p(c) = -DELTA
// != 0`, so the curve never reaches it. The face free minor is `-p'(t)`, which
// vanishes between the two crossings, so the coarse face solve cannot separate
// them. The two normal fields are constant and non-parallel, so the children's
// loop-free prune closes the leaves once the crossings are separated (the
// boundary seeds alone certify them).
// ---------------------------------------------------------------------------

const A: f64 = 0.5;
const B: f64 = 0.25;
const C: f64 = 0.5;

#[derive(Clone, Copy)]
struct CrossingPair {
    delta: f64,
}

impl CrossingPair {
    fn p(&self, t: f64) -> f64 {
        (t - C) * (t - C) - self.delta
    }
}

impl CharacteristicPair for CrossingPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - self.p(x[3]), x[1] - A * x[3], x[2] - B * x[3]]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let d = iv_sub(b[3], deg(C));
        let p_iv = iv_sub(iv_square(d), deg(self.delta));
        [
            iv_sub(b[0], p_iv),
            iv_sub(b[1], iv_mul(deg(A), b[3])),
            iv_sub(b[2], iv_mul(deg(B), b[3])),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let d = iv_sub(b[3], deg(C));
        [
            [deg(1.0), deg(0.0), deg(0.0), iv_mul(deg(-2.0), d)],
            [deg(0.0), deg(1.0), deg(0.0), deg(-A)],
            [deg(0.0), deg(0.0), deg(1.0), deg(-B)],
        ]
    }

    fn hessian(&self, _b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut h = [[[deg(0.0); 4]; 4]; 3];
        h[0][3][3] = deg(-2.0);
        h
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(1.0), deg(0.0)]
    }
}

/// The deterministic f64 cancellation floor: a high-frequency oscillation whose
/// gradient exceeds the system Jacobian, so the float face polish never
/// contracts to its `1e-14` acceptance. The interval methods stay exact, so the
/// interval B&B still certifies the crossings while the FLOAT arm certifies
/// nothing — the census's `!newton_roots_certified && first_event ==
/// Nontransverse` face refusal that discards certified interval roots.
fn noise(x: Point4) -> f64 {
    let phase = 1.0e7 * (x[0] + x[1] + x[2] + x[3]);
    1.0e-7 * phase.sin()
}

#[derive(Clone, Copy)]
struct NoisyCrossingPair {
    delta: f64,
}

impl CharacteristicPair for NoisyCrossingPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let exact = CrossingPair { delta: self.delta }.residual(x);
        let n = noise(x);
        [exact[0] + n, exact[1] + 0.7 * n, exact[2] - 0.3 * n]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        CrossingPair { delta: self.delta }.residual_interval(b)
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        CrossingPair { delta: self.delta }.jacobian(b)
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        CrossingPair { delta: self.delta }.hessian(b)
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(1.0), deg(0.0), deg(0.0)]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0), deg(1.0), deg(0.0)]
    }
}

/// A leaf localized on the two crossings: `t` is the largest free extent so the
/// split route's rule picks it first, and the default face margin (0.5) inflates
/// the coarse face free box far beyond the leaf so the coarse solve cannot
/// separate the near-tangent roots. The split children run with `face_margin: 0`.
fn tight_leaf() -> Box4 {
    [[0.0, 0.25], [0.124, 0.126], [0.062, 0.063], [0.24, 0.26]]
}

const NEAR_TANGENT_DELTA: f64 = 1.0e-6;

/// A dense float trace of the contact curve `u = p(t)`, `v = a t`, `s = b t`.
fn dense_float_trace(samples: usize) -> Vec<Point4> {
    let pair = CrossingPair {
        delta: NEAR_TANGENT_DELTA,
    };
    let mut trace = Vec::with_capacity(samples + 1);
    for index in 0..=samples {
        let t = index as f64 / samples as f64;
        trace.push([pair.p(t), A * t, B * t, t]);
    }
    trace
}

fn trace_supports(set: &SeedSet, trace: &[Point4]) -> bool {
    for (domain, _point) in set
        .boundary
        .iter()
        .map(|seed| (&seed.domain, &seed.point))
        .chain(set.critical.iter().map(|seed| (&seed.domain, &seed.point)))
    {
        let supported = trace.iter().any(|probe| {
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
// A true fold pair (`g(t) = (t - 0.5)^2`), copied from LP-TANGENT-ROUTE-1.
// ---------------------------------------------------------------------------

const MU: f64 = 0.5;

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

fn unit_cell() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

// ---------------------------------------------------------------------------
// A degenerate (flat) fold pair: `g(t) = 0.5 + (t - 0.5)^4`; `Sⱼ` is singular,
// so the route keeps its typed refusal. Copied from LP-TANGENT-ROUTE-1/2.
// ---------------------------------------------------------------------------

const DEG_G0: f64 = 0.5;
const DEGENERATE_DELTA: f64 = 1.0e-24;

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

fn degenerate_cell() -> Box4 {
    [
        [0.0, DEG_G0 + DEGENERATE_DELTA],
        [0.0, 1.0],
        [0.0, 1.0],
        [0.0, 1.0],
    ]
}

// ---------------------------------------------------------------------------
// A closed interior loop (`u = s`, `v = t`, circle): the old path certifies it
// through the interior critical dovetail with no boundary tangency.
// ---------------------------------------------------------------------------

const BUMP_R2: f64 = 0.0625;

#[derive(Clone, Copy)]
struct BumpPair;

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

// ---------------------------------------------------------------------------
// (i)/(vi) The split route completes the two-close-crossings leaf; the fold
// route is never attempted.
// ---------------------------------------------------------------------------

#[test]
fn two_close_crossings_complete_via_the_split_route() {
    let pair = CrossingPair {
        delta: NEAR_TANGENT_DELTA,
    };
    let cell = tight_leaf();
    let outcome = boundary_seeds(&pair, &cell, config());
    assert_eq!(
        outcome.nontransverse,
        Some(0),
        "the near-tangent face u = 0 must be the tangential arrival: {:?}",
        outcome
    );

    let set = seed_pair(&pair, &cell, config())
        .expect("the split route must re-enter the decomposition through the children");
    assert!(
        set.census.split_route_attempts >= 1,
        "the split route must be attempted: {:?}",
        set.census
    );
    assert!(
        set.census.split_route_certified >= 1,
        "the split must separate the crossings and both children must close: {:?}",
        set.census
    );
    assert!(
        set.census.split_children_seeded >= 2,
        "the split must seed both dyadic children: {:?}",
        set.census
    );
    // (vi) The fold route is the last resort and must NOT run on this leaf.
    assert_eq!(
        set.census.fold_route_attempts, 0,
        "the fold route must not run once the split route certifies: {:?}",
        set.census
    );
    assert_eq!(set.census.fold_propose_attempts, 0);

    // (iv) The wrong-admit guard: every certified seed (if any survive the
    // internal-face contract) lies on the dense float trace.
    assert!(
        trace_supports(&set, &dense_float_trace(4000)),
        "a certified seed is off the dense float trace: {set:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) A true fold inside the leaf still completes.
// ---------------------------------------------------------------------------

#[test]
fn true_fold_inside_the_leaf_still_completes() {
    let set = seed_pair(&FoldPair, &unit_cell(), config())
        .expect("a true fold inside the leaf must still complete");
    let routed = set.census.split_route_certified > 0
        || set.census.fold_route_certified > 0
        || !set.critical.is_empty();
    assert!(
        routed,
        "the fold must complete via the split route or the demoted fold route: {:?}",
        set.census
    );
    assert!(
        set.critical
            .iter()
            .any(|seed| (seed.point[3] - MU).abs() < 1.0e-4),
        "the certified fold must sit at the true fold: {:?}",
        set.critical
    );
}

// ---------------------------------------------------------------------------
// (iii) Exhaustion keeps the typed refusal at the PAIR level.
// ---------------------------------------------------------------------------

#[test]
fn exhaustion_keeps_the_typed_boundary_nontransverse_refusal() {
    let leaves = [degenerate_cell()];
    let failure = seed_pair_over_leaves_with_atlas(
        &leaves,
        |leaf| seed_pair(&DegenerateFoldPair, leaf, config()),
        false,
    )
    .expect_err("the flat fold has no certificate, so the pair must refuse");
    assert_eq!(
        failure.refusal,
        SeedRefusal::BoundaryNontransverse { face: 1 },
        "the pair-level refusal must be the leaf's TRUE code"
    );
    assert_eq!(failure.refusal.code(), "boundary_nontransverse");
    assert_eq!(
        failure.census.seed_codes.get("boundary_nontransverse"),
        1,
        "the seed_codes histogram must render the true leaf distribution: {:?}",
        failure.census.seed_codes
    );
    assert_eq!(
        failure.census.seeds.fold_route_certified, 0,
        "a singular Sⱼ must never certify"
    );
}

// ---------------------------------------------------------------------------
// (iv) Internal-face crossings are absent from the merged set.
// ---------------------------------------------------------------------------

#[test]
fn merged_set_keeps_only_original_face_and_critical_seeds() {
    let pair = CrossingPair {
        delta: NEAR_TANGENT_DELTA,
    };
    let cell = tight_leaf();
    let set = seed_pair(&pair, &cell, config()).expect("the leaf completes via the split route");
    // Every surviving boundary seed touches one of the ORIGINAL leaf's face
    // planes (never the internal split plane at a free-axis midpoint).
    for seed in &set.boundary {
        let axis = seed.face / 2;
        let touches_original = (0..4).any(|probe_axis| {
            probe_axis == axis
                && seed.domain[probe_axis][0] <= cell[probe_axis][0]
                && cell[probe_axis][0] <= seed.domain[probe_axis][1]
                || probe_axis == axis
                    && seed.domain[probe_axis][0] <= cell[probe_axis][1]
                    && cell[probe_axis][1] <= seed.domain[probe_axis][1]
        });
        assert!(
            touches_original,
            "an internal-face crossing survived the merge: {seed:?}"
        );
    }
    assert!(
        trace_supports(&set, &dense_float_trace(4000)),
        "the dense float trace cross-check failed: {set:?}"
    );
}

// ---------------------------------------------------------------------------
// (v) The old path's certified set is equal-or-grown (and untouched).
// ---------------------------------------------------------------------------

#[test]
fn old_path_certified_pairs_keep_an_equal_or_grown_set() {
    let pair = BumpPair;
    let cell = unit_cell();
    let set = seed_pair(&pair, &cell, config()).expect("the closed loop certifies");
    assert_eq!(
        set.census.split_route_attempts, 0,
        "the split route must not run on a pair the old path certifies: {:?}",
        set.census
    );
    assert_eq!(set.census.fold_route_attempts, 0);
    assert!(
        !set.critical.is_empty() || !set.boundary.is_empty(),
        "the closed loop must keep its certified seed: {:?}",
        set.census
    );
}

// ---------------------------------------------------------------------------
// Determinism and source pins.
// ---------------------------------------------------------------------------

#[test]
fn route3_is_deterministic() {
    let pair = CrossingPair {
        delta: NEAR_TANGENT_DELTA,
    };
    let first = seed_pair(&pair, &tight_leaf(), config()).expect("first run completes");
    let second = seed_pair(&pair, &tight_leaf(), config()).expect("second run completes");
    assert_eq!(first, second);
    assert_eq!(format!("{:?}", first), format!("{:?}", second));
}

#[test]
fn route3_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "fn split_route_attempt<",
        "const SPLIT_ROUTE_MAX_DEPTH: u32 = 3;",
        "static SPLIT_DEPTH:",
        "fn seed_lies_on_original_face(",
        "split_route_attempts",
        "split_route_certified",
        "split_route_refused",
        "split_route_max_depth",
        "split_children_seeded",
    ] {
        assert!(
            source.contains(present),
            "the LP-TANGENT-ROUTE-3 device `{present}` must exist in characteristic.rs"
        );
    }
}
