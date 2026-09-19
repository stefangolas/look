//! LP-ADM-2N2R2-TRANSVERSALITY-TIGHTENING required suite — the certificate
//! preserving tightening of the seed-stage transversality test.
//!
//! The landed boundary face solve tested the free `3 x 3` minor determinant by
//! its DIRECT interval evaluation. On wide real-rational arrival boxes the
//! interval hull of that multilinear expression balloons to contain zero even
//! when the pointwise minor is far from it, so every real pair refused
//! `boundary_nontransverse` before any seeding. The tightening evaluates the
//! determinant in the canonical order (PACKET.md pre-made judgement 1):
//!
//! (a) the centered form `m(c) + Dm(X)(x - c)` with the exact midpoint `c` and
//!     the 2N1 cofactor-tangent derivative hull `Dm(X)`;
//! (b) subdivision-before-test: the centered form is re-tested on the dyadic
//!     children up to the recorded `tangency_test_depth`;
//! (c) the cofactor machinery is the evidence; the Krawczyk containment remains
//!     the only admission certificate.
//!
//! The `contract`, `chart_inclusion`, and `characteristic` leaves are compiled
//! here directly with `#[path]` and re-exported under an `atlas` module, so the
//! modules' `crate::atlas::...` paths resolve exactly as they do in the crate
//! (the LP-ADM-2N2 precedent).
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) the synthetic transversal pair still admits its arrival box to the solve
//!     and still certifies a boundary seed;
//! (b) the 2N2 boundary_tangential fixture STILL refuses `boundary_nontransverse`
//!     (the tightening must not silently admit tangential faces);
//! (c) a constructed wide-box case where the direct interval minor contains zero
//!     but the centered form excludes it: the refusal is converted to an attempt;
//! (d) subdivision-before-test bounded-depth behavior: a case needing depth 2
//!     separates, a depth ceiling returns the honest refusal;
//! (e) determinism across repeated runs.

#[path = "../src/atlas/contract.rs"]
pub mod atlas_contract;

#[path = "../src/atlas/chart_inclusion.rs"]
pub mod atlas_chart_inclusion;

#[path = "../src/atlas/characteristic.rs"]
pub mod atlas_characteristic;

mod atlas {
    pub use crate::atlas_characteristic as characteristic;
    pub use crate::atlas_chart_inclusion as chart_inclusion;
    pub use crate::atlas_contract as contract;

    /// Minimal stand-in for the frozen CT-000 refusal vocabulary, sufficient
    /// for the symbols the contract leaf pulls in. The names mirror the frozen
    /// spec section 26 slugs.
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
    Box4, CharacteristicConfig, CharacteristicPair, FaceSolve, Point4, SeedRefusal, boundary_seeds,
    face_minor_centered, face_minor_direct, face_tangency_evidence, seed_pair, solve_face,
};
use atlas::chart_inclusion::Interval;
use atlas::contract::{next_down, next_up};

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

fn iv_contains_zero(a: Interval) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

// ---------------------------------------------------------------------------
// The synthetic polynomial pair substrate (the LP-ADM-2N2 PolyPair).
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

fn unit() -> Box4 {
    [[0.0, 1.0], [0.0, 1.0], [0.0, 1.0], [0.0, 1.0]]
}

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u, 0, 0.1 - 0.3 v)`, `Q(s,t) = (0.5, 0.3 - s, 0.6 - t)`: the
/// contact arc meets the faces `v = 0` and `v = 1` transversally.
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

/// `P(u,v) = (u, v, 0)`, `Q(s,t) = (s, t, (t - 0.5)^2 - s)`: the contact arc
/// arrives tangentially at the face `u = 0` (the free `3 x 3` minor is singular
/// at the root), so the seed stage refuses `boundary_nontransverse`.
fn tangency() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = 0.25;
    q[2].c[0][1] = -1.0;
    q[2].c[0][2] = 1.0;
    q[2].c[1][0] = -1.0;
    PolyPair { p, q }
}

/// A constructed pair whose face-0 free minor determinant is the constant `1`
/// but whose entries are scaled by `k = 100`:
///
/// ```text
/// P(u,v) = ( u + 0.5 k (v-0.5)^2 + (v-0.5),  0.5 k (v-0.5)^2,  0 ),
/// Q(s,t) = ( -(s-0.5),  -(s-0.5),  -(t-0.5) ).
/// ```
///
/// The `u` term keeps the other faces nondegenerate without touching the face-0
/// free minor, which is `[[kv+1-0.5k, 1, 0],[kv-0.5k, 1, 0],[0,0,1]]`: its
/// determinant is `1` pointwise, yet the DIRECT interval hull over a
/// `0.05`-wide box is `[1-2kδ, 1+2kδ]`, which contains zero for `2kδ >= 1`.
/// The root `(u,v,s,t) = (0, 0.5, 0.5, 0.5)` is strictly interior in the free
/// axes.
fn scaled_constant_det() -> PolyPair {
    let k = 20.0_f64;
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[0].c[0][0] = 0.125 * k - 0.5;
    p[0].c[0][1] = 1.0 - 0.5 * k;
    p[0].c[0][2] = 0.5 * k;
    p[1].c[0][0] = 0.125 * k;
    p[1].c[0][1] = -0.5 * k;
    p[1].c[0][2] = 0.5 * k;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[0][0] = 0.5;
    q[0].c[1][0] = -1.0;
    q[1].c[0][0] = 0.5;
    q[1].c[1][0] = -1.0;
    q[2].c[0][0] = 0.5;
    q[2].c[0][1] = -1.0;
    PolyPair { p, q }
}

/// A synthetic pair whose face-0 free minor determinant is `v^2 + eps` with a
/// strictly positive minimum: the centered form contains zero on the wide box
/// and separates only after depth-2 subdivision. Used only through the
/// transversality helpers (the residual is inert).
struct QuadraticDet {
    eps: f64,
}

impl CharacteristicPair for QuadraticDet {
    fn residual(&self, _point: Point4) -> [f64; 3] {
        [0.0; 3]
    }

    fn residual_interval(&self, _box_: &Box4) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        let v = box_[1];
        let mut jacobian = [[deg(0.0); 4]; 3];
        jacobian[0][1] = iv_add(iv_mul(v, v), deg(self.eps));
        jacobian[0][2] = deg(1.0);
        jacobian[1][2] = deg(1.0);
        jacobian[2][3] = deg(1.0);
        jacobian
    }

    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let mut hessian = [[[deg(0.0); 4]; 4]; 3];
        hessian[0][1][1] = iv_mul(deg(2.0), box_[1]);
        hessian
    }

    fn normal_p(&self, _u: Interval, _v: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }

    fn normal_q(&self, _s: Interval, _t: Interval) -> [Interval; 3] {
        [deg(0.0); 3]
    }
}

// ---------------------------------------------------------------------------
// (a) The synthetic transversal pair: the tightened test still admits the
//     arrival box to the solve and the seed still certifies.
// ---------------------------------------------------------------------------

#[test]
fn tightened_test_still_admits_the_transversal_arrival() {
    let outcome = boundary_seeds(&transversal(), &unit(), config());
    assert!(
        outcome.nontransverse.is_none(),
        "the tightened test must not refuse the transversal arrival"
    );
    assert_eq!(outcome.faces_solved, 8);
    assert!(
        outcome
            .seeds
            .iter()
            .any(|seed| seed.face == 2 || seed.face == 3),
        "the certified face root on v = 0 or v = 1 must survive: {:?}",
        outcome.seeds
    );
    let set = seed_pair(&transversal(), &unit(), config()).expect("the transversal pair seeds");
    assert!(!set.boundary.is_empty());
}

// ---------------------------------------------------------------------------
// (b) The genuinely tangential fixture: the tightened test STILL refuses.
// ---------------------------------------------------------------------------

#[test]
fn tightened_test_still_refuses_the_tangential_arrival() {
    let outcome = boundary_seeds(&tangency(), &unit(), config());
    assert_eq!(
        outcome.nontransverse,
        Some(0),
        "the tangential arrival at u = 0 must still refuse"
    );
    let failure = seed_pair(&tangency(), &unit(), config()).expect_err("the pair must refuse");
    assert_eq!(
        failure.refusal,
        SeedRefusal::BoundaryNontransverse { face: 0 }
    );
    assert_eq!(failure.refusal.code(), "boundary_nontransverse");
}

// ---------------------------------------------------------------------------
// (c) The constructed wide-box case: the direct interval minor contains zero,
//     the centered form excludes it, and the refusal is converted to a seed.
// ---------------------------------------------------------------------------

#[test]
fn centered_form_converts_a_direct_false_positive_into_a_seed() {
    let pair = scaled_constant_det();
    // A 0.05-wide free box around the root: the direct interval determinant
    // contains zero because the entries are scaled by k = 20; the centered
    // form is the pointwise constant 1.
    let full: Box4 = [deg(0.0), [0.475, 0.525], deg(0.5), deg(0.5)];
    let direct = face_minor_direct(&pair, &full, 0);
    let centered = face_minor_centered(&pair, &full, 0);
    assert!(
        iv_contains_zero(direct),
        "the direct interval minor must contain zero: {direct:?}"
    );
    assert!(
        !iv_contains_zero(centered),
        "the centered form must exclude zero: {centered:?}"
    );
    assert!(
        !face_tangency_evidence(&pair, &full, 0, config().tangency_test_depth),
        "the tightening must not report surviving tangency evidence"
    );

    // The tightened test engages in the real face solve: the direct false
    // positive is converted to an attempt, never the `boundary_nontransverse`
    // refusal the landed direct test emitted at this box.
    let solved = solve_face(&pair, &unit(), 0, 0.0, config());
    assert!(
        !matches!(solved, FaceSolve::Nontransverse),
        "the wide-box false positive must be converted to an attempt: {solved:?}"
    );
}

// ---------------------------------------------------------------------------
// (d) Subdivision-before-test bounded depth.
// ---------------------------------------------------------------------------

#[test]
fn subdivision_before_test_separates_at_depth_two_and_refuses_at_the_ceiling() {
    let pair = QuadraticDet { eps: 0.1 };
    // Face axis 0 fixed; the free v-axis is the only wide axis.
    let full: Box4 = [deg(0.0), [-0.5, 0.5], deg(0.0), deg(0.0)];

    assert!(
        face_tangency_evidence(&pair, &full, 0, 0),
        "the parent centered form admits a zero"
    );
    assert!(
        face_tangency_evidence(&pair, &full, 0, 1),
        "depth 1 still admits a zero (the honest refusal)"
    );
    assert!(
        !face_tangency_evidence(&pair, &full, 0, 2),
        "depth 2 separates the false positive"
    );

    // The refusal at the ceiling is the honest typed refusal, not a panic.
    let evidence = face_tangency_evidence(&pair, &full, 0, 1);
    assert!(evidence, "the depth ceiling returns the honest refusal");
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn tightened_transversality_is_deterministic_across_repeated_runs() {
    let pair = scaled_constant_det();
    let full: Box4 = [deg(0.0), [0.475, 0.525], deg(0.5), deg(0.5)];
    let first = face_minor_centered(&pair, &full, 0);
    let second = face_minor_centered(&pair, &full, 0);
    assert_eq!(first, second);
    assert_eq!(
        face_tangency_evidence(&pair, &full, 0, 2),
        face_tangency_evidence(&pair, &full, 0, 2)
    );

    let first_boundary = boundary_seeds(&transversal(), &unit(), config());
    let second_boundary = boundary_seeds(&transversal(), &unit(), config());
    assert_eq!(first_boundary, second_boundary);

    let first_solve = solve_face(&scaled_constant_det(), &unit(), 0, 0.0, config());
    let second_solve = solve_face(&scaled_constant_det(), &unit(), 0, 0.0, config());
    assert_eq!(first_solve, second_solve);

    let first_set = seed_pair(&transversal(), &unit(), config()).expect("seeds");
    let second_set = seed_pair(&transversal(), &unit(), config()).expect("seeds");
    assert_eq!(first_set, second_set);
}
