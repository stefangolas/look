//! LP-TANGENT-ROUTE-2 required suite — the fold proposer runs on the cleared
//! form; the proposer cannot veto the judge.
//!
//! LP-TANGENT-ROUTE-1's fold route ran on every nontransverse leaf and certified
//! nothing: the per-pair gate diagnostics show the route attempting and refusing
//! on all 138 `boundary_nontransverse` pairs. The mechanism: `certify_fold`'s
//! float proposer ran the LANDED `S_a` polish on the quotient form, whose f64
//! cancellation floor sits above its hardcoded `1e-14` acceptance. `certify_fold`
//! had no E4-style fallback, so the fold route never produced a single proposal.
//!
//! This suite pins the repair:
//!
//! * (i) a rational fold pair on which the quotient polish returns `None` and
//!   the cleared proposer converges, and the fold certifies;
//! * (ii) the stagnation fallback: a start whose correction never meets the
//!   tolerance still yields a certified fold via the best-iterate box;
//! * (iii) a singular-point pair (`τ* = 0`) still refuses typed;
//! * (iv) byte-identity for pairs the previous route certified.
//!
//! `characteristic` is private to the `truck123d` library, so the suite compiles
//! the module tree directly with `#[path]` (the LP-TANGENT-ROUTE-1 /
//! LP-SEED-DIAG-4 precedents).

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
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedRefusal, SeedSet, boundary_seeds,
    fold_propose_probe, seed_pair, seed_pair_cleared, seed_pair_over_leaves_with_atlas,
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

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_mid(a: Interval) -> f64 {
    0.5 * (a[0] + a[1])
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

fn tight_config() -> CharacteristicConfig {
    CharacteristicConfig {
        face_margin: 1.0e-6,
        ..CharacteristicConfig::default()
    }
}

// ---------------------------------------------------------------------------
// The fold geometry (shared by every fixture).
//
// `F(u, v, s, t) = (u - s, v - a t, s - g(t))` with `g(t) = (t - mu)^2`: the
// contact curve is `u = s = g(t)`, `v = a t`. `x_0|_C = g(t)` has a
// NONdegenerate fold at `t = mu`, and the curve touches the face `u = 0` at
// that fold, so the landed face solve's free minor is singular at the root and
// the leaf ends in the tangential event.
// ---------------------------------------------------------------------------

const MU: f64 = 0.5;
const A: f64 = 0.5;

fn g(t: f64) -> f64 {
    (t - MU) * (t - MU)
}

fn fold_cell() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

/// The fold direction at face 0 (axis 0): the tangential face pins `a = e_0`.
const FOLD_DIRECTION: Point4 = [1.0, 0.0, 0.0, 0.0];

/// The exact fold point `(u, v, s, t) = (0, a mu, 0, mu)`.
fn fold_point() -> Point4 {
    [0.0, A * MU, 0.0, MU]
}

/// A dense float trace of the contact curve (`u = g(t)`, `v = a t`,
/// `s = g(t)`), the wrong-admit guard.
fn dense_float_trace(samples: usize) -> Vec<Point4> {
    let mut trace = Vec::with_capacity(samples + 1);
    for index in 0..=samples {
        let t = index as f64 / samples as f64;
        trace.push([g(t), A * t, g(t), t]);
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
// The rational fold pair (defect reproduction).
//
// Patches `P = (u, v, 0)`, `Q = (s, a t, g(t) - s)` with positive weights
// `wp = w0 + u`, `wq = w0 + s`. The cleared residual is the polynomial
// `G = wp wq (P - Q)`, whose zero set is the contact curve. The quotient point
// evaluation `Ap/wp - Aq/wq` carries the f64 cancellation floor the defect
// names; the cleared polynomial form has no division.
// ---------------------------------------------------------------------------

const W0: f64 = 2.0;
const W_SLOPE: f64 = 0.0;

fn wp(u: f64) -> f64 {
    W0 + W_SLOPE * u
}

fn wq(s: f64) -> f64 {
    W0 + W_SLOPE * s
}

/// The quotient cancellation floor: a deterministic high-frequency
/// oscillation whose gradient exceeds the system Jacobian, so the quotient
/// Newton never contracts to the `1e-14` acceptance -- exactly as the corpus's
/// quotient polish never closed. The cleared polynomial form carries no such
/// floor.
fn quotient_floor(x: Point4) -> f64 {
    let phase = 1.0e7 * (x[0] + x[1] + x[2] + x[3]);
    1.0e-7 * phase.sin()
}

/// The cleared residual point value `G = wp wq (P - Q)`.
fn cleared_point(x: Point4) -> [f64; 3] {
    let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
    let w = wp(u) * wq(s);
    let d = [u - s, v - A * t, s - g(t)];
    [w * d[0], w * d[1], w * d[2]]
}

/// `D = P - Q` over the box.
fn d_interval(b: &Box4) -> [Interval; 3] {
    [
        iv_sub(b[0], b[2]),
        iv_sub(b[1], iv_mul(deg(A), b[3])),
        iv_sub(b[2], iv_square(iv_sub(b[3], deg(MU)))),
    ]
}

/// The variable derivatives `[∂D/∂u, ∂D/∂v, ∂D/∂s, ∂D/∂t]` over the box.
fn d_derivatives(b: &Box4) -> [[Interval; 3]; 4] {
    let gp = iv_mul(deg(-2.0), iv_sub(b[3], deg(MU))); // -g'(t)
    [
        [deg(1.0), deg(0.0), deg(0.0)],
        [deg(0.0), deg(1.0), deg(0.0)],
        [deg(-1.0), deg(0.0), deg(1.0)],
        [deg(0.0), deg(-A), gp],
    ]
}

#[derive(Clone, Copy)]
struct RationalFoldPair;

impl CharacteristicPair for RationalFoldPair {
    /// The quotient point evaluation (`P - Q` with the cancellation floor).
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        let n = quotient_floor(x);
        [u - s + n, v - A * t + 0.7 * n, s - g(t) - 0.3 * n]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        self.cleared_residual_interval(b)
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        self.cleared_jacobian(b)
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.cleared_hessian(b)
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn unit_weight(&self) -> bool {
        false
    }

    fn weights_interval(&self, b: &Box4) -> (Interval, Interval) {
        (
            iv_add(deg(W0), iv_mul(deg(W_SLOPE), b[0])),
            iv_add(deg(W0), iv_mul(deg(W_SLOPE), b[2])),
        )
    }

    /// The cleared polynomial point value `G = wp wq (P - Q)`.
    fn cleared_residual(&self, x: Point4) -> [f64; 3] {
        cleared_point(x)
    }

    fn cleared_residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let w = iv_mul(weight_p(b), weight_q(b));
        let d = d_interval(b);
        [iv_mul(w, d[0]), iv_mul(w, d[1]), iv_mul(w, d[2])]
    }

    fn cleared_jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let wp_iv = weight_p(b);
        let wq_iv = weight_q(b);
        let dwp = deg(W_SLOPE);
        let dwq = deg(W_SLOPE);
        let w = iv_mul(wp_iv, wq_iv);
        let d = d_interval(b);
        let dd = d_derivatives(b);
        std::array::from_fn(|row| {
            [
                iv_add(iv_mul(iv_mul(dwp, wq_iv), d[row]), iv_mul(w, dd[0][row])),
                iv_mul(w, dd[1][row]),
                iv_add(iv_mul(iv_mul(wp_iv, dwq), d[row]), iv_mul(w, dd[2][row])),
                iv_mul(w, dd[3][row]),
            ]
        })
    }

    fn cleared_hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let wp_iv = weight_p(b);
        let wq_iv = weight_q(b);
        let dwp = deg(W_SLOPE);
        let dwq = deg(W_SLOPE);
        let w = iv_mul(wp_iv, wq_iv);
        let dd = d_derivatives(b);
        std::array::from_fn(|row| {
            let mut h = [[deg(0.0); 4]; 4];
            let du = dd[0][row];
            let dv = dd[1][row];
            let ds = dd[2][row];
            let dt = dd[3][row];
            h[0][0] = iv_mul(deg(2.0), iv_mul(iv_mul(dwp, wq_iv), du));
            h[0][1] = iv_mul(iv_mul(dwp, wq_iv), dv);
            h[1][0] = h[0][1];
            h[0][2] = iv_add(
                iv_mul(iv_mul(dwp, wq_iv), ds),
                iv_mul(iv_mul(wp_iv, dwq), du),
            );
            h[2][0] = h[0][2];
            h[0][3] = iv_mul(iv_mul(dwp, wq_iv), dt);
            h[3][0] = h[0][3];
            h[1][2] = iv_mul(iv_mul(wp_iv, dwq), dv);
            h[2][1] = h[1][2];
            h[2][2] = iv_mul(deg(2.0), iv_mul(iv_mul(wp_iv, dwq), ds));
            h[2][3] = iv_mul(iv_mul(wp_iv, dwq), dt);
            h[3][2] = h[2][3];
            // D_tt = -g''(t) = -2 on the third component only.
            h[3][3] = if row == 2 {
                iv_mul(w, deg(-2.0))
            } else {
                deg(0.0)
            };
            h
        })
    }
}

fn weight_p(b: &Box4) -> Interval {
    iv_add(deg(W0), iv_mul(deg(W_SLOPE), b[0]))
}

fn weight_q(b: &Box4) -> Interval {
    iv_add(deg(W0), iv_mul(deg(W_SLOPE), b[2]))
}

// ---------------------------------------------------------------------------
// The unit-weight polynomial fold pair (`StagnantFoldPair` adds only the point
// noise floor), copied from LP-TANGENT-ROUTE-1.
// ---------------------------------------------------------------------------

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

/// The stagnation fixture: the exact fold polynomial whose CLEARED point
/// evaluation carries the `1e-10` noise floor. The proposer stagnates above the
/// `1e-14` acceptance, but the interval methods stay exact, so the best
/// iterate's box still certifies.
#[derive(Clone, Copy)]
struct StagnantFoldPair;

impl CharacteristicPair for StagnantFoldPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        [x[0] - x[2], x[1] - A * x[3], x[2] - g(x[3])]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        FoldPair.residual_interval(b)
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        FoldPair.jacobian(b)
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        FoldPair.hessian(b)
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        FoldPair.normal_p(u, v)
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        FoldPair.normal_q(s, t)
    }

    /// The cleared point evaluation with the noise floor: the proposer cannot
    /// close, while the interval methods above stay exact.
    fn cleared_residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        let n = quotient_floor(x);
        [u - s + n, v - A * t + 0.7 * n, s - g(t) - 0.3 * n]
    }
}

// ---------------------------------------------------------------------------
// A DEGENERATE-fold pair (`g(t) = g0 + (t - 0.5)^4`): the fold is flat, `S_j` is
// singular there, so the route keeps its typed refusal. Copied from
// LP-TANGENT-ROUTE-1.
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// The old path's closed interior loop (the byte-identity control).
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
// (i) The quotient polish fails; the cleared proposer converges.
// ---------------------------------------------------------------------------

#[test]
fn quotient_polish_stalls_and_the_cleared_proposer_certifies_the_fold() {
    let pair = RationalFoldPair;
    let start = [0.125, 0.25, 0.125, 0.5];
    let (quotient, cleared) = fold_propose_probe(&pair, FOLD_DIRECTION, start);
    assert!(
        quotient.is_none(),
        "the quotient-form polish must stall above its 1e-14 acceptance: {quotient:?}"
    );
    assert!(
        cleared.is_some(),
        "the cleared proposer must converge on the SAME start: {cleared:?}"
    );

    // The landed route reaches the tangential face and certifies the fold
    // through the cleared proposer.
    let outcome = boundary_seeds(&pair, &fold_cell(), config());
    assert_eq!(
        outcome.nontransverse,
        Some(0),
        "the folded face u = 0 must be the tangential arrival: {outcome:?}"
    );
    let set = seed_pair(&pair, &fold_cell(), config())
        .expect("the rational fold must re-enter the decomposition through the cleared proposer");
    assert!(
        set.census.fold_route_attempts >= 1,
        "the fold route must be attempted: {:?}",
        set.census
    );
    assert!(
        set.census.fold_propose_attempts >= 1,
        "the cleared proposer must run: {:?}",
        set.census
    );
    assert!(
        set.census.fold_propose_converged >= 1,
        "the cleared proposer must converge where the quotient did not: {:?}",
        set.census
    );
    assert!(
        set.census.fold_route_certified >= 1,
        "the nondegenerate fold must certify: {:?}",
        set.census
    );

    // The certified seeds straddle the fold, and the fold itself is carried.
    let seeds: Vec<Point4> = set
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(set.critical.iter().map(|seed| seed.point))
        .collect();
    let t_lo = seeds
        .iter()
        .map(|point| point[3])
        .fold(f64::INFINITY, f64::min);
    let t_hi = seeds
        .iter()
        .map(|point| point[3])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        t_lo < MU && MU < t_hi,
        "the certified seeds must straddle the fold: t_lo={t_lo}, t_hi={t_hi}"
    );
    assert!(
        set.critical
            .iter()
            .any(|seed| (seed.point[3] - MU).abs() < 1.0e-6),
        "the certified fold itself must be carried: {:?}",
        set.critical
    );
    assert!(
        trace_supports(&set, &dense_float_trace(2000)),
        "a certified seed is off the dense float trace: {set:?}"
    );
}

// ---------------------------------------------------------------------------
// (ii) The stagnation fallback certifies the best iterate.
// ---------------------------------------------------------------------------

#[test]
fn stagnation_fallback_certifies_the_best_iterate() {
    let pair = StagnantFoldPair;
    let set = seed_pair(&pair, &fold_cell(), config())
        .expect("the best-iterate fallback must certify despite the stagnant proposer");
    assert!(
        set.census.fold_propose_attempts >= 1,
        "the proposer must be attempted: {:?}",
        set.census
    );
    assert!(
        set.census.fold_propose_stagnation_fallbacks >= 1,
        "the stagnant proposer must fall back to the best iterate: {:?}",
        set.census
    );
    assert!(
        set.census.fold_route_certified >= 1,
        "Krawczyk must certify the best iterate: {:?}",
        set.census
    );
    assert!(
        set.critical
            .iter()
            .any(|seed| (seed.point[3] - MU).abs() < 1.0e-4),
        "the certified fold must sit at the true fold: {:?}",
        set.critical
    );
    assert!(
        trace_supports(&set, &dense_float_trace(2000)),
        "a certified seed is off the dense float trace: {set:?}"
    );
}

// ---------------------------------------------------------------------------
// (iii) A singular point still refuses typed.
// ---------------------------------------------------------------------------

#[test]
fn singular_point_still_refuses_with_the_true_code() {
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
        "the pair-level refusal must be the leaf's TRUE code"
    );
    assert_eq!(failure.refusal.code(), "boundary_nontransverse");
    assert!(
        failure.census.seeds.fold_route_attempts >= 1,
        "the degenerate fold must still be attempted: {:?}",
        failure.census.seeds
    );
    assert_eq!(
        failure.census.seeds.fold_route_certified, 0,
        "a singular S_j must never certify, even through the stagnation fallback"
    );
}

// ---------------------------------------------------------------------------
// (iv) Byte-identity for pairs the previous route certified.
// ---------------------------------------------------------------------------

#[test]
fn old_path_certified_pairs_keep_an_equal_or_grown_set() {
    // The route-1 fold pair (a unit-weight pair the landed route certified):
    // the new path must reproduce the cleared path byte-for-byte and still
    // certify the fold.
    let pair = FoldPair;
    let cell = fold_cell();
    let direct = seed_pair(&pair, &cell, config()).expect("the route-1 fold still certifies");
    let cleared = seed_pair_cleared(&pair, &cell, config()).expect("the cleared path certifies");
    assert_eq!(
        direct, cleared,
        "at unit weight the cleared path must reproduce the direct path byte-for-byte"
    );
    assert!(
        direct.census.fold_route_certified >= 1,
        "the fold must still certify: {:?}",
        direct.census
    );

    // The closed interior loop is certified by the old path and never reaches
    // the fold route (the equal-or-grown posture).
    let bump = BumpPair;
    let loop_set = seed_pair(&bump, &cell, config()).expect("the closed interior loop certifies");
    assert_eq!(
        loop_set.census.fold_route_attempts, 0,
        "the fold route must not run on a pair the old path certifies"
    );
    assert_eq!(loop_set.census.fold_propose_attempts, 0);
    assert!(
        !loop_set.critical.is_empty() || !loop_set.boundary.is_empty(),
        "the closed loop must keep its certified seed: {:?}",
        loop_set.census
    );
}

// ---------------------------------------------------------------------------
// Determinism.
// ---------------------------------------------------------------------------

#[test]
fn route2_is_deterministic() {
    let first = seed_pair(&RationalFoldPair, &fold_cell(), config()).expect("first run certifies");
    let second =
        seed_pair(&RationalFoldPair, &fold_cell(), config()).expect("second run certifies");
    assert_eq!(first, second);
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    let stagnant_first =
        seed_pair(&StagnantFoldPair, &fold_cell(), config()).expect("first stagnant run certifies");
    let stagnant_second = seed_pair(&StagnantFoldPair, &fold_cell(), config())
        .expect("second stagnant run certifies");
    assert_eq!(stagnant_first, stagnant_second);
}

// ---------------------------------------------------------------------------
// Source pins.
// ---------------------------------------------------------------------------

#[test]
fn route2_devices_are_source_pinned() {
    let source = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "fn polish_tracked<",
        "fn certify_fold_box<",
        "pub fn fold_propose_probe<",
        "let cleared = ClearedPair(pair);",
        "fold_propose_attempts",
        "fold_propose_converged",
        "fold_propose_stagnation_fallbacks",
    ] {
        assert!(
            source.contains(present),
            "the LP-TANGENT-ROUTE-2 device `{present}` must exist in characteristic.rs"
        );
    }
}
