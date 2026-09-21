//! LP-W1-MECHANICAL-EVAL required suite — the four mechanical eval-path
//! reductions (grid hoist, psi dedup, basis reuse, route reorder).
//!
//! The reductions are semantics-preserving by construction, so this suite pins
//! the acceptance contract rather than the implementation:
//!
//! * (a) an exact verdict battery over the LP-L2 / LP-RES-POLY fixtures: every
//!   fixture's certified/refused verdict is UNCHANGED;
//! * (b) the §18.4 route counters stay additive (leaf accumulation and the
//!   full-dovetail exhaustive measurement) and the exhaustive measurement is
//!   deterministic;
//! * (c) a timing table (eval-call counts and wall time) over the shared
//!   fixtures, printed to stdout.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! LP-L2 / LP-RES-POLY suites compile their leaves, so the fixtures drive the
//! real seed machinery.

#![allow(
    clippy::indexing_slicing,
    clippy::needless_range_loop,
    clippy::excessive_precision,
    clippy::result_large_err,
    clippy::type_complexity,
    clippy::too_many_arguments
)]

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

use std::cell::Cell;
use std::time::Instant;

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedFailure, SeedRefusal, SeedSet,
    interior_critical_seeds, measure_psi_route_boxes, seed_pair, seed_pair_over_leaves,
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

/// The outward-rounded quotient (the denominator is certified positive on the
/// admitted domain).
fn iv_div(a: Interval, b: Interval) -> Interval {
    let candidates = [a[0] / b[0], a[0] / b[1], a[1] / b[0], a[1] / b[1]];
    let lo = candidates.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = candidates.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

// ---------------------------------------------------------------------------
// The synthetic bivariate polynomial substrate (the LP-L2 / LP-RES-POLY
// fixture family).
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

// ---------------------------------------------------------------------------
// The rational pair (the LP-RES-POLY fixture): `P = A_p / W_p`, `Q = A_q / W_q`
// with non-constant positive weights.
// ---------------------------------------------------------------------------

struct RatPair {
    ap: [Bivar; 3],
    wp: Bivar,
    aq: [Bivar; 3],
    wq: Bivar,
}

impl RatPair {
    fn patch_derivative_u(ap: &[Bivar; 3], wp: &Bivar, u: Interval, v: Interval) -> [Interval; 3] {
        let w = wp.eval_iv(u, v);
        let wu = wp.du(u, v);
        std::array::from_fn(|row| {
            iv_div(
                iv_sub(
                    iv_mul(ap[row].du(u, v), w),
                    iv_mul(ap[row].eval_iv(u, v), wu),
                ),
                iv_mul(w, w),
            )
        })
    }

    fn patch_derivative_v(ap: &[Bivar; 3], wp: &Bivar, u: Interval, v: Interval) -> [Interval; 3] {
        let w = wp.eval_iv(u, v);
        let wv = wp.dv(u, v);
        std::array::from_fn(|row| {
            iv_div(
                iv_sub(
                    iv_mul(ap[row].dv(u, v), w),
                    iv_mul(ap[row].eval_iv(u, v), wv),
                ),
                iv_mul(w, w),
            )
        })
    }
}

impl CharacteristicPair for RatPair {
    fn residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        let wp = self.wp.eval(u, v);
        let wq = self.wq.eval(s, t);
        std::array::from_fn(|row| self.ap[row].eval(u, v) / wp - self.aq[row].eval(s, t) / wq)
    }

    fn residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let wp = self.wp.eval_iv(u, v);
        let wq = self.wq.eval_iv(s, t);
        std::array::from_fn(|row| {
            iv_sub(
                iv_div(self.ap[row].eval_iv(u, v), wp),
                iv_div(self.aq[row].eval_iv(s, t), wq),
            )
        })
    }

    fn jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let p_u = RatPair::patch_derivative_u(&self.ap, &self.wp, u, v);
        let p_v = RatPair::patch_derivative_v(&self.ap, &self.wp, u, v);
        let q_s = RatPair::patch_derivative_u(&self.aq, &self.wq, s, t);
        let q_t = RatPair::patch_derivative_v(&self.aq, &self.wq, s, t);
        std::array::from_fn(|row| [p_u[row], p_v[row], iv_neg(q_s[row]), iv_neg(q_t[row])])
    }

    fn hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.cleared_hessian(b)
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        let du = RatPair::patch_derivative_u(&self.ap, &self.wp, u, v);
        let dv = RatPair::patch_derivative_v(&self.ap, &self.wp, u, v);
        iv_cross(du, dv)
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        let du = RatPair::patch_derivative_u(&self.aq, &self.wq, s, t);
        let dv = RatPair::patch_derivative_v(&self.aq, &self.wq, s, t);
        iv_cross(du, dv)
    }

    fn unit_weight(&self) -> bool {
        false
    }

    fn weights_interval(&self, b: &Box4) -> (Interval, Interval) {
        (self.wp.eval_iv(b[0], b[1]), self.wq.eval_iv(b[2], b[3]))
    }

    fn cleared_residual(&self, x: Point4) -> [f64; 3] {
        let (u, v, s, t) = (x[0], x[1], x[2], x[3]);
        let wp = self.wp.eval(u, v);
        let wq = self.wq.eval(s, t);
        std::array::from_fn(|row| wq * self.ap[row].eval(u, v) - wp * self.aq[row].eval(s, t))
    }

    fn cleared_residual_interval(&self, b: &Box4) -> [Interval; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let wp = self.wp.eval_iv(u, v);
        let wq = self.wq.eval_iv(s, t);
        std::array::from_fn(|row| {
            iv_sub(
                iv_mul(wq, self.ap[row].eval_iv(u, v)),
                iv_mul(wp, self.aq[row].eval_iv(s, t)),
            )
        })
    }

    fn cleared_jacobian(&self, b: &Box4) -> [[Interval; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let ap: [Interval; 3] = std::array::from_fn(|row| self.ap[row].eval_iv(u, v));
        let aq: [Interval; 3] = std::array::from_fn(|row| self.aq[row].eval_iv(s, t));
        let ap_u: [Interval; 3] = std::array::from_fn(|row| self.ap[row].du(u, v));
        let ap_v: [Interval; 3] = std::array::from_fn(|row| self.ap[row].dv(u, v));
        let aq_s: [Interval; 3] = std::array::from_fn(|row| self.aq[row].du(s, t));
        let aq_t: [Interval; 3] = std::array::from_fn(|row| self.aq[row].dv(s, t));
        let wp = self.wp.eval_iv(u, v);
        let wp_u = self.wp.du(u, v);
        let wp_v = self.wp.dv(u, v);
        let wq = self.wq.eval_iv(s, t);
        let wq_s = self.wq.du(s, t);
        let wq_t = self.wq.dv(s, t);
        std::array::from_fn(|row| {
            [
                iv_sub(iv_mul(wq, ap_u[row]), iv_mul(wp_u, aq[row])),
                iv_sub(iv_mul(wq, ap_v[row]), iv_mul(wp_v, aq[row])),
                iv_sub(iv_mul(wq_s, ap[row]), iv_mul(wp, aq_s[row])),
                iv_sub(iv_mul(wq_t, ap[row]), iv_mul(wp, aq_t[row])),
            ]
        })
    }

    fn cleared_hessian(&self, b: &Box4) -> [[[Interval; 4]; 4]; 3] {
        let (u, v, s, t) = (b[0], b[1], b[2], b[3]);
        let ap: [Interval; 3] = std::array::from_fn(|row| self.ap[row].eval_iv(u, v));
        let aq: [Interval; 3] = std::array::from_fn(|row| self.aq[row].eval_iv(s, t));
        let ap_u: [Interval; 3] = std::array::from_fn(|row| self.ap[row].du(u, v));
        let ap_v: [Interval; 3] = std::array::from_fn(|row| self.ap[row].dv(u, v));
        let ap_uu: [Interval; 3] = std::array::from_fn(|row| self.ap[row].duu(u, v));
        let ap_uv: [Interval; 3] = std::array::from_fn(|row| self.ap[row].duv(u, v));
        let ap_vv: [Interval; 3] = std::array::from_fn(|row| self.ap[row].dvv(u, v));
        let aq_s: [Interval; 3] = std::array::from_fn(|row| self.aq[row].du(s, t));
        let aq_t: [Interval; 3] = std::array::from_fn(|row| self.aq[row].dv(s, t));
        let aq_ss: [Interval; 3] = std::array::from_fn(|row| self.aq[row].duu(s, t));
        let aq_st: [Interval; 3] = std::array::from_fn(|row| self.aq[row].duv(s, t));
        let aq_tt: [Interval; 3] = std::array::from_fn(|row| self.aq[row].dvv(s, t));
        let wp = self.wp.eval_iv(u, v);
        let wp_u = self.wp.du(u, v);
        let wp_v = self.wp.dv(u, v);
        let wp_uu = self.wp.duu(u, v);
        let wp_uv = self.wp.duv(u, v);
        let wp_vv = self.wp.dvv(u, v);
        let wq = self.wq.eval_iv(s, t);
        let wq_s = self.wq.du(s, t);
        let wq_t = self.wq.dv(s, t);
        let wq_ss = self.wq.duu(s, t);
        let wq_st = self.wq.duv(s, t);
        let wq_tt = self.wq.dvv(s, t);
        std::array::from_fn(|row| {
            let mut h = [[deg(0.0); 4]; 4];
            h[0][0] = iv_sub(iv_mul(wq, ap_uu[row]), iv_mul(wp_uu, aq[row]));
            h[0][1] = iv_sub(iv_mul(wq, ap_uv[row]), iv_mul(wp_uv, aq[row]));
            h[1][0] = h[0][1];
            h[1][1] = iv_sub(iv_mul(wq, ap_vv[row]), iv_mul(wp_vv, aq[row]));
            h[2][2] = iv_sub(iv_mul(wq_ss, ap[row]), iv_mul(wp, aq_ss[row]));
            h[2][3] = iv_sub(iv_mul(wq_st, ap[row]), iv_mul(wp, aq_st[row]));
            h[3][2] = h[2][3];
            h[3][3] = iv_sub(iv_mul(wq_tt, ap[row]), iv_mul(wp, aq_tt[row]));
            h[0][2] = iv_sub(iv_mul(wq_s, ap_u[row]), iv_mul(wp_u, aq_s[row]));
            h[2][0] = h[0][2];
            h[0][3] = iv_sub(iv_mul(wq_t, ap_u[row]), iv_mul(wp_u, aq_t[row]));
            h[3][0] = h[0][3];
            h[1][2] = iv_sub(iv_mul(wq_s, ap_v[row]), iv_mul(wp_v, aq_s[row]));
            h[2][1] = h[1][2];
            h[1][3] = iv_sub(iv_mul(wq_t, ap_v[row]), iv_mul(wp_v, aq_t[row]));
            h[3][1] = h[1][3];
            h
        })
    }
}

// ---------------------------------------------------------------------------
// Fixtures (the LP-L2 and LP-RES-POLY shared batteries).
// ---------------------------------------------------------------------------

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
/// arrives tangentially at the face `u = 0`.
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

/// The 2N1 bump pair: the contact set is a closed circle strictly interior to
/// the cell — no boundary seed exists on any face.
fn bump() -> PolyPair {
    let eps = 1.0_f64;
    let r2 = 0.0625_f64;
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[1].c[0][1] = 1.0;
    p[2].c[0][0] = eps * (r2 - 0.5);
    p[2].c[1][0] = eps;
    p[2].c[2][0] = -eps;
    p[2].c[0][1] = eps;
    p[2].c[0][2] = -eps;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[1].c[0][1] = 1.0;
    PolyPair { p, q }
}

/// `P(u,v) = (u + 0.3 v, v, 0)`, `Q(s,t) = (s + 0.2 t, t, 0.5 + s - t)`: the
/// generic transversal contact curve of the LP-RES-POLY battery.
fn transversal_generic() -> PolyPair {
    let mut p = [Bivar::ZERO; 3];
    p[0].c[1][0] = 1.0;
    p[0].c[0][1] = 0.3;
    p[1].c[0][1] = 1.0;
    let mut q = [Bivar::ZERO; 3];
    q[0].c[1][0] = 1.0;
    q[0].c[0][1] = 0.2;
    q[1].c[0][1] = 1.0;
    q[2].c[0][0] = 0.5;
    q[2].c[1][0] = 1.0;
    q[2].c[0][1] = -1.0;
    PolyPair { p, q }
}

/// The rational reparameterization of [`transversal_generic`] with
/// non-constant positive weights `W_p = 1 + 0.1 u`, `W_q = 1 + 0.1 s`.
fn rational_transversal() -> RatPair {
    let mut wp = Bivar::ZERO;
    wp.c[0][0] = 1.0;
    wp.c[1][0] = 0.1;
    let mut ap = [Bivar::ZERO; 3];
    ap[0].c[1][0] = 1.0;
    ap[0].c[0][1] = 0.3;
    ap[0].c[2][0] = 0.1;
    ap[0].c[1][1] = 0.03;
    ap[1].c[0][1] = 1.0;
    ap[1].c[1][1] = 0.1;
    let mut wq = Bivar::ZERO;
    wq.c[0][0] = 1.0;
    wq.c[1][0] = 0.1;
    let mut aq = [Bivar::ZERO; 3];
    aq[0].c[1][0] = 1.0;
    aq[0].c[0][1] = 0.2;
    aq[0].c[2][0] = 0.1;
    aq[0].c[1][1] = 0.02;
    aq[1].c[0][1] = 1.0;
    aq[1].c[1][1] = 0.1;
    aq[2].c[0][0] = 0.5;
    aq[2].c[1][0] = 1.05;
    aq[2].c[0][1] = -1.0;
    aq[2].c[2][0] = 0.1;
    aq[2].c[1][1] = -0.1;
    RatPair { ap, wp, aq, wq }
}

/// The non-unit leaf that contains the known zero on its `v = 0.8` face.
fn zero_bearing_leaf() -> Box4 {
    [[0.0, 0.4], [0.8, 1.0], [0.0, 0.5], [0.7, 1.0]]
}

/// The zero-free leaf: `v in [0.6, 1.0]` and `t in [0.0, 0.4]` are disjoint, so
/// the residual component `v - t` excludes zero.
fn zero_free_leaf() -> Box4 {
    [[0.0, 1.0], [0.6, 1.0], [0.0, 1.0], [0.0, 0.4]]
}

// ---------------------------------------------------------------------------
// The verdict fingerprint.
// ---------------------------------------------------------------------------

fn verdict(result: &Result<SeedSet, SeedFailure>) -> String {
    match result {
        Ok(set) => format!(
            "ok boundary={} critical={}",
            set.boundary.len(),
            set.critical.len()
        ),
        Err(failure) => match &failure.refusal {
            SeedRefusal::BoundaryNontransverse { face } => {
                format!("err boundary_nontransverse face={face}")
            }
            SeedRefusal::NoZeroInCell { component } => {
                format!("err no_zero_in_cell component={component}")
            }
            other => format!("err {}", other.code()),
        },
    }
}

/// The shared fixture battery: name -> result.
fn battery() -> Vec<(&'static str, Result<SeedSet, SeedFailure>)> {
    let cfg = config();
    vec![
        ("transversal/unit", seed_pair(&transversal(), &unit(), cfg)),
        ("tangency/unit", seed_pair(&tangency(), &unit(), cfg)),
        ("bump/unit", seed_pair(&bump(), &unit(), cfg)),
        (
            "transversal/zero_bearing_leaf",
            seed_pair(&transversal(), &zero_bearing_leaf(), cfg),
        ),
        (
            "transversal/zero_free_leaf",
            seed_pair(&transversal(), &zero_free_leaf(), cfg),
        ),
        (
            "generic/zero_bearing_leaf",
            seed_pair(&transversal_generic(), &zero_bearing_leaf(), cfg),
        ),
        (
            "generic/zero_free_leaf",
            seed_pair(&transversal_generic(), &zero_free_leaf(), cfg),
        ),
        (
            "rational/zero_bearing_leaf",
            seed_pair(&rational_transversal(), &zero_bearing_leaf(), cfg),
        ),
        (
            "rational/zero_free_leaf",
            seed_pair(&rational_transversal(), &zero_free_leaf(), cfg),
        ),
    ]
}

// ---------------------------------------------------------------------------
// (a) The exact verdict battery is unchanged.
// ---------------------------------------------------------------------------

#[test]
fn verdict_battery_is_exact_and_unchanged() {
    let actual = battery();
    for (name, result) in &actual {
        println!("W1_VERDICT fixture={name} {}", verdict(result));
    }
    let expected = [
        ("transversal/unit", "ok boundary=2 critical=0"),
        ("tangency/unit", "err boundary_nontransverse face=0"),
        ("bump/unit", "ok boundary=0 critical=1"),
        ("transversal/zero_bearing_leaf", "ok boundary=0 critical=0"),
        ("transversal/zero_free_leaf", "ok boundary=0 critical=0"),
        ("generic/zero_bearing_leaf", "ok boundary=2 critical=0"),
        ("generic/zero_free_leaf", "ok boundary=0 critical=0"),
        ("rational/zero_bearing_leaf", "ok boundary=2 critical=0"),
        ("rational/zero_free_leaf", "err no_zero_in_cell component=1"),
    ];
    assert_eq!(actual.len(), expected.len(), "the battery is complete");
    for (name, want) in expected {
        let (_, result) = actual
            .iter()
            .find(|(fixture, _)| *fixture == name)
            .unwrap_or_else(|| panic!("fixture `{name}` is missing"));
        assert_eq!(verdict(result), want, "verdict drift on `{name}`");
    }
}

#[test]
fn certified_points_are_confirmed_by_their_residuals() {
    let cfg = config();
    confirm(
        "transversal/unit",
        &transversal(),
        &seed_pair(&transversal(), &unit(), cfg),
    );
    confirm("bump/unit", &bump(), &seed_pair(&bump(), &unit(), cfg));
    confirm(
        "generic/zero_bearing_leaf",
        &transversal_generic(),
        &seed_pair(&transversal_generic(), &zero_bearing_leaf(), cfg),
    );
    confirm(
        "rational/zero_bearing_leaf",
        &rational_transversal(),
        &seed_pair(&rational_transversal(), &zero_bearing_leaf(), cfg),
    );
}

fn confirm<P: CharacteristicPair>(name: &str, pair: &P, result: &Result<SeedSet, SeedFailure>) {
    let Ok(set) = result else {
        return;
    };
    let points: Vec<Point4> = set
        .boundary
        .iter()
        .map(|seed| seed.point)
        .chain(set.critical.iter().map(|seed| seed.point))
        .collect();
    for point in points {
        let residual = pair
            .residual(point)
            .iter()
            .fold(0.0_f64, |acc, value| acc.max(value.abs()));
        assert!(
            residual < 1.0e-6, // H-3: unit-scale certified-point residual, not a length
            "`{name}` certified point {point:?} residual={residual}"
        );
    }
}

// ---------------------------------------------------------------------------
// (b) The §18.4 route counters stay additive and the exhaustive measurement is
// deterministic.
// ---------------------------------------------------------------------------

#[test]
fn route_counters_are_additive_and_the_exhaustive_measurement_is_stable() {
    // The exhaustive full-dovetail measurement is deterministic and bounds the
    // first-success production counters (the exhaustive flag is not loosened).
    let pair = bump();
    let cheap = CharacteristicConfig {
        samples: 4,
        direction_base_budget: 1,
        ..config()
    };
    let first = measure_psi_route_boxes(&pair, &unit(), cheap);
    let second = measure_psi_route_boxes(&pair, &unit(), cheap);
    assert_eq!(first, second, "the exhaustive route measurement is stable");
    let outcome = interior_critical_seeds(&pair, &unit(), cheap);
    assert!(
        outcome.boxes_minors <= first.0,
        "production minors {} exceeds the exhaustive {}",
        outcome.boxes_minors,
        first.0
    );
    assert!(
        outcome.boxes_expanded <= first.1,
        "production expanded {} exceeds the exhaustive {}",
        outcome.boxes_expanded,
        first.1
    );

    // Leaf accumulation is componentwise additive: two identical leaves sum.
    let cfg = config();
    let leaf = unit();
    let leaves = [leaf, leaf];
    let single = seed_pair(&pair, &leaf, cfg).expect("the single leaf seeds");
    let (union, census) =
        seed_pair_over_leaves(&leaves, |l| seed_pair(&pair, l, cfg)).expect("both leaves seed");
    assert_eq!(census.seed_leaf_boxes, 2);
    assert_eq!(census.seed_leaf_certified, 2);
    assert_eq!(census.seed_leaf_excluded, 0);
    assert_eq!(census.seed_leaf_refused, 0);
    assert_eq!(
        census.seed_leaf_boxes,
        census.seed_leaf_certified + census.seed_leaf_excluded + census.seed_leaf_refused
    );
    assert_eq!(
        census.seeds.critical_seed_boxes_minors,
        2 * single.census.critical_seed_boxes_minors
    );
    assert_eq!(
        census.seeds.critical_seed_boxes_expanded,
        2 * single.census.critical_seed_boxes_expanded
    );
    assert_eq!(
        census.seeds.directions_tried,
        2 * single.census.directions_tried
    );
    assert_eq!(union.critical.len(), 2 * single.critical.len());
}

// ---------------------------------------------------------------------------
// (c) The timing / eval-call table.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Counts {
    residual: usize,
    residual_interval: usize,
    jacobian: usize,
    hessian: usize,
    normal_p: usize,
    normal_q: usize,
}

/// A `CharacteristicPair` wrapper that counts the interval/point evaluations
/// the seed stage issues, so the mechanical reductions' eval savings are
/// measurable on the shared fixtures.
struct CountingPair<P: CharacteristicPair> {
    inner: P,
    residual: Cell<usize>,
    residual_interval: Cell<usize>,
    jacobian: Cell<usize>,
    hessian: Cell<usize>,
    normal_p: Cell<usize>,
    normal_q: Cell<usize>,
}

impl<P: CharacteristicPair> CountingPair<P> {
    fn new(inner: P) -> Self {
        CountingPair {
            inner,
            residual: Cell::new(0),
            residual_interval: Cell::new(0),
            jacobian: Cell::new(0),
            hessian: Cell::new(0),
            normal_p: Cell::new(0),
            normal_q: Cell::new(0),
        }
    }

    fn counts(&self) -> Counts {
        Counts {
            residual: self.residual.get(),
            residual_interval: self.residual_interval.get(),
            jacobian: self.jacobian.get(),
            hessian: self.hessian.get(),
            normal_p: self.normal_p.get(),
            normal_q: self.normal_q.get(),
        }
    }
}

impl<P: CharacteristicPair> CharacteristicPair for CountingPair<P> {
    fn residual(&self, point: Point4) -> [f64; 3] {
        self.residual.set(self.residual.get() + 1);
        self.inner.residual(point)
    }

    fn residual_interval(&self, box_: &Box4) -> [Interval; 3] {
        self.residual_interval.set(self.residual_interval.get() + 1);
        self.inner.residual_interval(box_)
    }

    fn jacobian(&self, box_: &Box4) -> [[Interval; 4]; 3] {
        self.jacobian.set(self.jacobian.get() + 1);
        self.inner.jacobian(box_)
    }

    fn hessian(&self, box_: &Box4) -> [[[Interval; 4]; 4]; 3] {
        self.hessian.set(self.hessian.get() + 1);
        self.inner.hessian(box_)
    }

    fn normal_p(&self, u: Interval, v: Interval) -> [Interval; 3] {
        self.normal_p.set(self.normal_p.get() + 1);
        self.inner.normal_p(u, v)
    }

    fn normal_q(&self, s: Interval, t: Interval) -> [Interval; 3] {
        self.normal_q.set(self.normal_q.get() + 1);
        self.inner.normal_q(s, t)
    }
}

fn time_fixture<P: CharacteristicPair>(
    name: &str,
    pair: P,
    cell: &Box4,
    cfg: CharacteristicConfig,
) {
    let counting = CountingPair::new(pair);
    let start = Instant::now();
    let result = seed_pair(&counting, cell, cfg);
    let elapsed = start.elapsed();
    let counts = counting.counts();
    println!(
        "W1_TIMING fixture={name} verdict={} residual={} residual_interval={} jacobian={} hessian={} normal_p={} normal_q={} wall_us={}",
        verdict(&result),
        counts.residual,
        counts.residual_interval,
        counts.jacobian,
        counts.hessian,
        counts.normal_p,
        counts.normal_q,
        elapsed.as_micros(),
    );
}

#[test]
fn mechanical_eval_timing_table() {
    let cfg = config();
    println!("W1_TIMING_TABLE begin");
    time_fixture("transversal/unit", transversal(), &unit(), cfg);
    time_fixture("bump/unit", bump(), &unit(), cfg);
    time_fixture("tangency/unit", tangency(), &unit(), cfg);
    time_fixture(
        "transversal/zero_bearing_leaf",
        transversal(),
        &zero_bearing_leaf(),
        cfg,
    );
    time_fixture(
        "transversal/zero_free_leaf",
        transversal(),
        &zero_free_leaf(),
        cfg,
    );
    println!("W1_TIMING_TABLE end");
}
