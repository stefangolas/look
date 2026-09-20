//! LP-L3-SIGN-TEST required suite -- pair-level certified exclusion by
//! Bernstein sign scan.
//!
//! The cleared homogeneous pair polynomial `F = N_p W_q - N_q W_p` has the same
//! zero set as the rational contact system wherever both weight nets are
//! strictly positive. A sign-definite Bernstein coefficient hull on ANY
//! component of `F` proves that component has no zero in the box (the
//! convex-hull property), hence `Z(F) intersect B = empty`: a certificate,
//! strictly stronger than the quotient-hull separation test, which reasons on
//! the two patches' separate control hulls rather than the difference
//! polynomial.
//!
//! This suite pins the two placements and the soundness guard:
//!
//! * the 4-D restriction `TensorNet3::restrict` is exact (it matches direct
//!   evaluation at mapped points);
//! * a disjoint-by-sign fixture whose separate control hulls OVERLAP on every
//!   axis is closed by the depth-0 scan, with the witnessing component named;
//! * a curve-bearing pair and its curve-bearing leaves are NEVER closed by the
//!   sign test (the completeness guard);
//! * a zero-free leaf inside a curve-bearing pair's cover is excluded by the
//!   sign route without paying a face solve, and the sign route is counted
//!   separately from the landed inclusion-residual certificate while the leaf
//!   accounting `boxes == certified + excluded + refused` stays additive;
//! * repeated runs are byte-identical.
//!
//! `homogeneous`, `characteristic` and `bd_bridge` are private crate leaves and
//! `lib.rs` is outside this packet's `write_allow`, so the suite compiles the
//! module tree directly with `#[path]` (the LP-DIAG-1 / LP-SEED-LEAF-ACCOUNTING
//! precedent).

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/mod.rs"]
pub mod atlas_spine;

#[path = "../src/atlas/homogeneous.rs"]
pub mod atlas_homogeneous;

#[path = "../src/atlas/tangent_tube.rs"]
pub mod atlas_tangent_tube;

mod atlas {
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_homogeneous as homogeneous;
    pub use crate::atlas_spine::{contract, refusal};
    pub use crate::atlas_tangent_tube::characteristic;
}

#[path = "../src/bd_bridge.rs"]
mod bd_bridge;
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

pub use exceptions::{Refused, TruckError, Unresolved};
pub use marshal::ExceptionClass;

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedCensus, SeedSet, seed_pair,
    seed_pair_over_leaves,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};
use atlas::homogeneous::{
    HomogeneousPair, Interval as NetInterval, RationalPatch, ScalarNet, TensorNet3, VectorNet,
};
use bd_bridge::membership::format_sign_diag;

// ---------------------------------------------------------------------------
// Interval helpers (mirrors of the leaf's private outward-rounded operators).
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

fn iv_neg(a: Interval) -> Interval {
    [next_down(-a[1]), next_up(-a[0])]
}

fn iv_cross(a: [Interval; 3], b: [Interval; 3]) -> [Interval; 3] {
    [
        iv_sub(iv_mul(a[1], b[2]), iv_mul(a[2], b[1])),
        iv_sub(iv_mul(a[2], b[0]), iv_mul(a[0], b[2])),
        iv_sub(iv_mul(a[0], b[1]), iv_mul(a[1], b[0])),
    ]
}

// ---------------------------------------------------------------------------
// The synthetic 2N2 polynomial pair substrate (the LP-SEED-LEAF-ACCOUNTING
// transversal fixture family).
// ---------------------------------------------------------------------------

/// A bivariate polynomial of degree at most two in each variable,
/// `c[i][j] u^i v^j`, with outward-rounded interval evaluations.
#[derive(Clone, Copy)]
struct Bivar {
    c: [[f64; 3]; 3],
}

impl Bivar {
    const ZERO: Bivar = Bivar { c: [[0.0; 3]; 3] };

    fn eval(&self, u: f64, v: f64) -> f64 {
        let mut acc = 0.0_f64;
        let mut up = 1.0_f64;
        for i in 0..3 {
            let mut vp = 1.0_f64;
            for j in 0..3 {
                acc += self.c[i][j] * up * vp;
                vp *= v;
            }
            up *= u;
        }
        acc
    }

    fn eval_iv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let mut up = deg(1.0);
        for i in 0..3 {
            let mut vp = deg(1.0);
            for j in 0..3 {
                acc = iv_add(acc, iv_mul(deg(self.c[i][j]), iv_mul(up, vp)));
                vp = iv_mul(vp, v);
            }
            up = iv_mul(up, u);
        }
        acc
    }

    fn du(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        for i in 1..3 {
            let mut up = deg(1.0);
            for _ in 1..i {
                up = iv_mul(up, u);
            }
            let mut vp = deg(1.0);
            for j in 0..3 {
                acc = iv_add(acc, iv_mul(deg(i as f64 * self.c[i][j]), iv_mul(up, vp)));
                vp = iv_mul(vp, v);
            }
        }
        acc
    }

    fn dv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let mut up = deg(1.0);
        for i in 0..3 {
            for j in 1..3 {
                let mut vp = deg(1.0);
                for _ in 1..j {
                    vp = iv_mul(vp, v);
                }
                acc = iv_add(acc, iv_mul(deg(j as f64 * self.c[i][j]), iv_mul(up, vp)));
            }
            up = iv_mul(up, u);
        }
        acc
    }

    fn duu(&self, _u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let i = 2usize;
        let mut vp = deg(1.0);
        for j in 0..3 {
            acc = iv_add(acc, iv_mul(deg((i * (i - 1)) as f64 * self.c[i][j]), vp));
            vp = iv_mul(vp, v);
        }
        acc
    }

    fn duv(&self, u: Interval, v: Interval) -> Interval {
        let mut acc = deg(0.0);
        for i in 1..3 {
            let mut up = deg(1.0);
            for _ in 1..i {
                up = iv_mul(up, u);
            }
            for j in 1..3 {
                let mut vp = deg(1.0);
                for _ in 1..j {
                    vp = iv_mul(vp, v);
                }
                acc = iv_add(
                    acc,
                    iv_mul(deg((i * j) as f64 * self.c[i][j]), iv_mul(up, vp)),
                );
            }
        }
        acc
    }

    fn dvv(&self, u: Interval, _v: Interval) -> Interval {
        let mut acc = deg(0.0);
        let j = 2usize;
        let mut up = deg(1.0);
        for i in 0..3 {
            acc = iv_add(acc, iv_mul(deg((j * (j - 1)) as f64 * self.c[i][j]), up));
            up = iv_mul(up, u);
        }
        acc
    }
}

/// The pair `F(u,v,s,t) = P(u,v) - Q(s,t)` over two bivariate patches.
struct PolyPair {
    p: [Bivar; 3],
    q: [Bivar; 3],
}

impl CharacteristicPair for PolyPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        [
            self.p[0].eval(u, v) - self.q[0].eval(s, t),
            self.p[1].eval(u, v) - self.q[1].eval(s, t),
            self.p[2].eval(u, v) - self.q[2].eval(s, t),
        ]
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        [
            iv_sub(self.p[0].eval_iv(u, v), self.q[0].eval_iv(s, t)),
            iv_sub(self.p[1].eval_iv(u, v), self.q[1].eval_iv(s, t)),
            iv_sub(self.p[2].eval_iv(u, v), self.q[2].eval_iv(s, t)),
        ]
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let mut jacobian = [[deg(0.0); 4]; 3];
        for row in 0..3 {
            jacobian[row][0] = self.p[row].du(u, v);
            jacobian[row][1] = self.p[row].dv(u, v);
            jacobian[row][2] = iv_neg(self.q[row].du(s, t));
            jacobian[row][3] = iv_neg(self.q[row].dv(s, t));
        }
        jacobian
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        for row in 0..3 {
            hessian[row][0][0] = self.p[row].duu(u, v);
            hessian[row][0][1] = self.p[row].duv(u, v);
            hessian[row][1][0] = self.p[row].duv(u, v);
            hessian[row][1][1] = self.p[row].dvv(u, v);
            hessian[row][2][2] = iv_neg(self.q[row].duu(s, t));
            hessian[row][2][3] = iv_neg(self.q[row].duv(s, t));
            hessian[row][3][2] = iv_neg(self.q[row].duv(s, t));
            hessian[row][3][3] = iv_neg(self.q[row].dvv(s, t));
        }
        hessian
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let du = [self.p[0].du(u, v), self.p[1].du(u, v), self.p[2].du(u, v)];
        let dv = [self.p[0].dv(u, v), self.p[1].dv(u, v), self.p[2].dv(u, v)];
        iv_cross(du, dv)
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        let du = [self.q[0].du(s, t), self.q[1].du(s, t), self.q[2].du(s, t)];
        let dv = [self.q[0].dv(s, t), self.q[1].dv(s, t), self.q[2].dv(s, t)];
        iv_cross(du, dv)
    }
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact curve is `u = 0.5`, `s = 0.3`, `t = 0.5 + 0.3 v` -- a straight
/// branch parameterized by `v`.
fn transversal() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[2].c[0][0] = 0.1;
    p[2].c[0][1] = -0.3;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[0][0] = 0.5;
    q[1].c[0][0] = 0.3;
    q[1].c[1][0] = -1.0;
    q[2].c[0][0] = 0.6;
    q[2].c[0][1] = -1.0;
    PolyPair { p, q }
}

/// The low-`v` branch leaf: the contact curve segment `v in [0, 0.4]`.
fn branch_a() -> Box4 {
    [[0.3, 0.7], [0.0, 0.4], [0.2, 0.4], [0.4, 0.7]]
}

/// The high-`v` branch leaf: the disjoint contact curve segment `v in [0.6, 1]`.
fn branch_b() -> Box4 {
    [[0.3, 0.7], [0.6, 1.0], [0.2, 0.4], [0.6, 0.9]]
}

/// The non-unit leaf that contains the known zero on its `v = 0.2` face.
fn zero_bearing_leaf() -> Box4 {
    [[0.2, 0.6], [0.2, 0.6], [0.2, 0.5], [0.5, 0.8]]
}

/// The zero-free leaf: `s in [0.85, 1.0]` is disjoint from the contact curve's
/// `s = 0.3`, so both the inclusion function and the sign scan certify it.
fn zero_free_leaf() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.85, 1.0], [0.0, 1.0]]
}

// ---------------------------------------------------------------------------
// The Bernstein form of the same transversal fixture: `F = N_p - N_q` at unit
// weight, built from the exact degree-(1,1) Bernstein coefficients.
// ---------------------------------------------------------------------------

fn unit_weights(degree: (usize, usize)) -> ScalarNet {
    let count = (degree.0 + 1) * (degree.1 + 1);
    ScalarNet::try_new(degree, vec![1.0; count]).expect("unit weights admit")
}

fn patch(degree: (usize, usize), coeffs: Vec<[f64; 3]>) -> RationalPatch {
    let numerator = VectorNet::try_new(degree, coeffs).expect("the numerator admits");
    RationalPatch::try_new(numerator, unit_weights(degree)).expect("the rational patch admits")
}

fn patch_weighted(
    degree: (usize, usize),
    coeffs: Vec<[f64; 3]>,
    weights: Vec<f64>,
) -> RationalPatch {
    let numerator = VectorNet::try_new(degree, coeffs).expect("the numerator admits");
    let weights = ScalarNet::try_new(degree, weights).expect("the weight net admits");
    RationalPatch::try_new(numerator, weights).expect("the rational patch admits")
}

/// The exact Bernstein form of [`transversal`]:
/// `F_x = u - 0.5`, `F_y = s - 0.3`, `F_z = -0.5 - 0.3 v + t`.
fn transversal_homogeneous() -> HomogeneousPair {
    let degree = (1, 1);
    let p = patch(
        degree,
        vec![
            [0.0, 0.0, 0.1],
            [0.0, 0.0, -0.2],
            [1.0, 0.0, 0.1],
            [1.0, 0.0, -0.2],
        ],
    );
    let q = patch(
        degree,
        vec![
            [0.5, 0.3, 0.6],
            [0.5, 0.3, -0.4],
            [0.5, -0.7, 0.6],
            [0.5, -0.7, -0.4],
        ],
    );
    HomogeneousPair::new(&p, &q)
}

/// A disjoint-by-sign pair. The raw numerator control hulls overlap on every
/// axis (`x in [5,6]` against `x in [5,5.5]`, both `y,z` on `[0,1]`), so the
/// pair is a contact candidate on the recorded control data; yet the CLEARED
/// polynomial `F = N_p W_q - N_q W_p` is sign-definite positive on `x`, because
/// the weight scaling separates the rational control points (`p_x in [5,6]`
/// against `q_x in [5/1.3, 5.5/1.3]`). This is exactly the certificate the raw
/// control-hull reasoning cannot produce.
fn disjoint_by_sign_patches() -> (RationalPatch, RationalPatch) {
    let degree = (1, 1);
    let p = patch(
        degree,
        vec![
            [5.0, 0.0, 0.0],
            [6.0, 1.0, 0.0],
            [6.0, 0.0, 1.0],
            [5.0, 1.0, 1.0],
        ],
    );
    let q = patch_weighted(
        degree,
        vec![
            [5.0, 0.0, 0.0],
            [5.5, 1.0, 0.0],
            [5.5, 0.0, 1.0],
            [5.0, 1.0, 1.0],
        ],
        vec![1.3, 1.3, 1.3, 1.3],
    );
    (p, q)
}

fn tensor_fixture() -> TensorNet3 {
    let degrees = [2usize, 1, 2, 1];
    let mut coeffs = Vec::new();
    for a in 0..=degrees[0] {
        for b in 0..=degrees[1] {
            for c in 0..=degrees[2] {
                for d in 0..=degrees[3] {
                    let x = a as f64 * 0.5 - b as f64 * 0.25 + c as f64 * 0.125;
                    let y = b as f64 - c as f64 * 0.5 + d as f64 * 0.75;
                    let z = a as f64 * d as f64 * 0.1 - c as f64 * 0.3 + 1.0;
                    coeffs.push([x, y, z]);
                }
            }
        }
    }
    TensorNet3::try_new(degrees, coeffs).expect("the tensor net admits")
}

// ---------------------------------------------------------------------------
// (a) The 4-D restriction is exact.
// ---------------------------------------------------------------------------

#[test]
fn four_d_restrict_is_exact() {
    let net = tensor_fixture();
    let cell: [NetInterval; 4] = [[0.2, 0.7], [0.1, 0.9], [0.0, 0.5], [0.3, 1.0]];
    let restricted = net.restrict(&cell);
    assert_eq!(restricted.degrees(), net.degrees());

    for &local in &[
        [0.0, 0.0, 0.0, 0.0],
        [0.5, 0.5, 0.5, 0.5],
        [1.0, 1.0, 1.0, 1.0],
        [0.25, 0.75, 0.4, 0.6],
    ] {
        let global = [
            cell[0][0] + local[0] * (cell[0][1] - cell[0][0]),
            cell[1][0] + local[1] * (cell[1][1] - cell[1][0]),
            cell[2][0] + local[2] * (cell[2][1] - cell[2][0]),
            cell[3][0] + local[3] * (cell[3][1] - cell[3][0]),
        ];
        let a = restricted.eval(local);
        let b = net.eval(global);
        for axis in 0..3 {
            assert!(
                (a[axis] - b[axis]).abs() < 1.0e-9,
                "axis {axis} at local {local:?}: {} != {}",
                a[axis],
                b[axis]
            );
        }
    }

    // The full box is the identity; a degenerate axis collapses to the sample.
    let full = net.restrict(&[[0.0, 1.0]; 4]);
    assert_eq!(full.coeffs(), net.coeffs());
}

// ---------------------------------------------------------------------------
// (b) A disjoint-by-sign pair is closed at depth 0, witnessing component named.
// ---------------------------------------------------------------------------

#[test]
fn disjoint_by_sign_pair_is_closed_at_depth_zero() {
    let (p, q) = disjoint_by_sign_patches();

    // The landed separation test cannot decide: the separate control hulls
    // overlap on every axis.
    for axis in 0..3 {
        let (plo, phi) = p.numerator().component(axis).hull();
        let (qlo, qhi) = q.numerator().component(axis).hull();
        assert!(
            plo <= qhi && qlo <= phi,
            "axis {axis}: hulls [{plo}, {phi}] and [{qlo}, {qhi}] must overlap"
        );
    }

    let pair = HomogeneousPair::new(&p, &q);
    let (component, sign, margin) = pair
        .sign_certificate(&[[0.0, 1.0]; 4])
        .expect("the cleared pair is sign-definite on a component");
    assert_eq!(component, 0, "the x component is the witness");
    assert_eq!(sign, 1.0, "the x difference is positive");
    assert!(margin > 0.0, "the certificate carries a positive margin");
}

// ---------------------------------------------------------------------------
// (c) The completeness guard: a curve-bearing pair is never closed.
// ---------------------------------------------------------------------------

#[test]
fn curve_bearing_pair_is_not_closed_by_the_sign_test() {
    let pair = transversal_homogeneous();
    assert!(
        pair.sign_certificate(&[[0.0, 1.0]; 4]).is_none(),
        "a pair that carries a contact curve must not be closed at depth 0"
    );
    for leaf in [branch_a(), branch_b(), zero_bearing_leaf()] {
        assert!(
            pair.sign_certificate(&leaf).is_none(),
            "a curve-bearing leaf must not be sign-definite: {leaf:?}"
        );
    }

    // The zero-free leaf inside the same cover IS closed by the sign route.
    let (component, sign, margin) = pair
        .sign_certificate(&zero_free_leaf())
        .expect("the zero-free leaf is sign-definite");
    assert_eq!(component, 1, "the s - 0.3 component witnesses");
    assert_eq!(sign, 1.0);
    assert!(margin > 0.0);
}

// ---------------------------------------------------------------------------
// (d) The sign route excludes a leaf without a face solve, and the leaf
// accounting stays additive with the route counted separately.
// ---------------------------------------------------------------------------

#[test]
fn sign_excluded_leaf_never_pays_a_face_solve() {
    let homogeneous = transversal_homogeneous();
    let pair = transversal();
    let leaves = [zero_free_leaf(), branch_a()];

    let mut sign_excluded = 0usize;
    let mut seed_attempts = 0usize;
    let (set, census) = seed_pair_over_leaves(&leaves, |leaf| {
        if homogeneous.sign_certificate(leaf).is_some() {
            sign_excluded += 1;
            return Ok(SeedSet {
                boundary: Vec::new(),
                critical: Vec::new(),
                census: SeedCensus::default(),
            });
        }
        seed_attempts += 1;
        seed_pair(&pair, leaf, config())
    })
    .expect("the curve-bearing leaf certifies");

    assert_eq!(sign_excluded, 1, "the zero-free leaf is sign-excluded");
    assert_eq!(seed_attempts, 1, "only the curve-bearing leaf is seeded");
    assert!(!set.boundary.is_empty() || !set.critical.is_empty());

    assert_eq!(census.seed_leaf_boxes, 2);
    assert_eq!(census.seed_leaf_excluded, 1);
    assert_eq!(
        census.seed_leaf_excluded_certified, 0,
        "the sign route is not the landed inclusion-residual certificate"
    );
    assert_eq!(census.seed_leaf_certified, 1);
    assert_eq!(census.seed_leaf_refused, 0);
    assert_eq!(
        census.seed_leaf_boxes,
        census.seed_leaf_certified + census.seed_leaf_excluded + census.seed_leaf_refused,
        "the leaf accounting stays additive with the sign route counted"
    );
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn sign_scan_is_deterministic() {
    let first = transversal_homogeneous();
    let second = transversal_homogeneous();
    assert_eq!(
        first.sign_certificate(&zero_free_leaf()),
        second.sign_certificate(&zero_free_leaf())
    );
    assert_eq!(
        first.sign_certificate(&[[0.0, 1.0]; 4]),
        second.sign_certificate(&[[0.0, 1.0]; 4])
    );

    let (p, q) = disjoint_by_sign_patches();
    let a = HomogeneousPair::new(&p, &q);
    let b = HomogeneousPair::new(&p, &q);
    assert_eq!(
        a.sign_certificate(&[[0.0, 1.0]; 4]),
        b.sign_certificate(&[[0.0, 1.0]; 4])
    );
}

// ---------------------------------------------------------------------------
// (f) The trace body and the production wiring.
// ---------------------------------------------------------------------------

#[test]
fn sign_diag_trace_body_names_the_witness() {
    assert_eq!(
        format_sign_diag(3, "0", 1, 0.5),
        "sign_diag pair=3 depth=0 component=1 bound=5.00000000000000000e-1"
    );
    assert_eq!(
        format_sign_diag(7, "leaf", 2, -1.5),
        "sign_diag pair=7 depth=leaf component=2 bound=-1.50000000000000000e0"
    );
}

#[test]
fn the_sign_scan_is_wired_into_the_census() {
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "seed_sign_pairs_closed",
        "seed_sign_leaf_excluded",
        "format_sign_diag",
        "sign_certificate_of",
        "homogeneous_pair_of",
        "sign_diag pair=",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-L3-SIGN-TEST wiring `{present}` must appear in bd_bridge"
        );
    }
    let line = bridge
        .lines()
        .find(|line| line.contains("trace_projection candidate_pairs="))
        .expect("the trace_projection format string must be present");
    for field in ["seed_sign_pairs_closed={}", "seed_sign_leaf_excluded={}"] {
        assert!(
            line.contains(field),
            "trace_projection must carry `{field}`"
        );
    }

    let homogeneous = include_str!("../src/atlas/homogeneous.rs");
    for present in [
        "pub fn restrict(&self, cell: &[Interval; 4])",
        "pub fn sign_definite_component",
        "pub fn sign_certificate",
    ] {
        assert!(
            homogeneous.contains(present),
            "the LP-L3-SIGN-TEST primitive `{present}` must appear in homogeneous"
        );
    }
}
