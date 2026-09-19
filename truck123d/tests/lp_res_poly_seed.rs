//! LP-RES-POLY-SEED-REFORMULATION required suite — exact denominator clearing
//! and preconditioned localization at leaf scale.
//!
//! The contact system's components are differences of quotients
//! `G_i = P1_i/w1 - P2_i/w2`; outward-rounded interval division is the dominant
//! overestimation source. The reformulation replaces each component with the
//! exactly-equivalent polynomial form `G_poly_i = w2 P1_i - w1 P2_i` (identical
//! zero set wherever `w1, w2 > 0`), evaluates it as two multiplies and a
//! subtract, and applies the midpoint-inverse preconditioner inside the
//! per-direction localization. At unit weight the polynomial form IS the old
//! form, so the reformulated path is byte-identical to the pre-reform one.
//!
//! `characteristic` is compiled here directly with `#[path]`, exactly as the
//! 2N2 / 2N3 / 2P / wiring / accounting suites compile their leaves, so the
//! fixtures drive the real seed machinery.
//!
//! Coverage (PACKET.md done-when 2):
//!
//! (a) `rational_known_zero_is_certified_by_the_reformed_path` — a rational
//!     fixture whose contact curve passes through a recorded interior zero is
//!     certified and the enclosure contains that zero.
//! (b) `zero_free_rational_box_refuses_no_zero_in_cell` — the cleared inclusion
//!     certifies a zero-free box, which refuses `no_zero_in_cell` (not
//!     `seed_direction_unresolved`).
//! (c) `unit_weight_reformed_path_is_byte_identical` — at `w = 1` the cleared
//!     path reproduces the pre-packet path exactly (the F1-boundary control).
//! (d) `certificate_preservation_reproduces_the_pre_reform_certification` — the
//!     reformed Krawczyk reproduces the pre-reform certification on a fixture
//!     with a recorded expected zero.
//! (e) determinism across repeated runs.
//! (f) the production wiring is present.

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

use atlas::characteristic::{
    Box4, CharacteristicConfig, CharacteristicPair, Point4, SeedRefusal, leaf_exclusion, seed_pair,
    seed_pair_cleared,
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
// The synthetic bivariate polynomial substrate.
// ---------------------------------------------------------------------------

/// A bivariate polynomial of degree at most two in each variable,
/// `c[i][j] u^i v^j`, with outward-rounded interval evaluations.
#[derive(Clone, Copy)]
struct Bivar {
    c: [[f64; 3]; 3],
}

impl Bivar {
    const ZERO: Bivar = Bivar { c: [[0.0; 3]; 3] };

    fn constant(value: f64) -> Bivar {
        let mut out = Bivar::ZERO;
        out.c[0][0] = value;
        out
    }

    fn scale(&self, factor: f64) -> Bivar {
        Bivar {
            c: self.c.map(|row| row.map(|value| value * factor)),
        }
    }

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

// ---------------------------------------------------------------------------
// The unit-weight polynomial pair (the pre-reform / F1-boundary control).
// ---------------------------------------------------------------------------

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
// The rational pair: `P = A_p / W_p`, `Q = A_q / W_q`, with non-constant
// positive weights. The quotient form is the pre-reform evaluation; the
// cleared form is the reformulated polynomial one.
// ---------------------------------------------------------------------------

struct RatPair {
    ap: [Bivar; 3],
    wp: Bivar,
    aq: [Bivar; 3],
    wq: Bivar,
}

impl RatPair {
    /// The rational patch derivative `d(P)/du = (A_u W - A W_u) / W^2`.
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
        // The base Hessian is unused by the reformed path (the cleared form is
        // always consumed); it is delegated to the cleared Hessian so the
        // fixture satisfies the interface without duplicating the quotient
        // second-derivative algebra.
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
// Fixtures.
// ---------------------------------------------------------------------------

fn config() -> CharacteristicConfig {
    CharacteristicConfig::default()
}

/// `P(u,v) = (u + 0.3 v, v, 0)`, `Q(s,t) = (s + 0.2 t, t, 0.5 + s - t)`: the
/// contact curve is `u = 0.9 v - 0.5`, `s = v - 0.5`, `t = v`. The system is
/// generic (no coordinate separates), so every face's free minor is regular.
fn transversal() -> PolyPair {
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

/// The rational reparameterization of [`transversal`] with non-constant
/// positive weights `W_p = 1 + 0.1 u`, `W_q = 1 + 0.1 s`: identical contact
/// curve, quotient vs polynomial evaluation.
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

/// The constant-weight rational reparameterization of a unit-weight pair:
/// `A_p = cp P`, `W_p = cp`, `A_q = cq Q`, `W_q = cq`, so `P, Q` are unchanged
/// and the cleared system is `cp cq (P - Q)` — the exact certificate-preserving
/// scaling.
fn scaled_rational(base: &PolyPair, cp: f64, cq: f64) -> RatPair {
    RatPair {
        ap: base.p.map(|patch| patch.scale(cp)),
        wp: Bivar::constant(cp),
        aq: base.q.map(|patch| patch.scale(cq)),
        wq: Bivar::constant(cq),
    }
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

/// The recorded expected zero of the contact curve on [`zero_bearing_leaf`]
/// (`v = 0.8`): `u = 0.9 * 0.8 - 0.5 = 0.22`, `s = 0.3`, `t = 0.8`.
const EXPECTED_ZERO: Point4 = [0.22, 0.8, 0.3, 0.8];

fn certified_points(set: &atlas::characteristic::SeedSet) -> Vec<Point4> {
    set.boundary
        .iter()
        .map(|seed| seed.point)
        .chain(set.critical.iter().map(|seed| seed.point))
        .collect()
}

fn certified_domains(set: &atlas::characteristic::SeedSet) -> Vec<Box4> {
    set.boundary
        .iter()
        .map(|seed| seed.domain)
        .chain(set.critical.iter().map(|seed| seed.domain))
        .collect()
}

fn domain_contains(domain: &Box4, point: &Point4) -> bool {
    (0..4).all(|axis| point[axis] >= domain[axis][0] && point[axis] <= domain[axis][1])
}

// ---------------------------------------------------------------------------
// (a) A rational known zero is certified by the reformed path.
// ---------------------------------------------------------------------------

#[test]
fn rational_known_zero_is_certified_by_the_reformed_path() {
    let pair = rational_transversal();
    let leaf = zero_bearing_leaf();
    let set = seed_pair(&pair, &leaf, config()).expect("the rational leaf seeds");

    assert!(
        !set.boundary.is_empty() || !set.critical.is_empty(),
        "the reformed path must certify a seed: {set:?}"
    );
    let contains = certified_domains(&set)
        .iter()
        .any(|domain| domain_contains(domain, &EXPECTED_ZERO));
    assert!(
        contains,
        "the certified enclosure must contain the known zero {EXPECTED_ZERO:?}: {set:?}"
    );

    // The cleared form is exactly the same zero set: the point residual of the
    // polynomial form vanishes at the recorded zero.
    let value = pair.cleared_residual(EXPECTED_ZERO);
    assert!(
        value.iter().all(|component| component.abs() < 1.0e-9),
        "the cleared residual must vanish at the known zero: {value:?}"
    );
}

// ---------------------------------------------------------------------------
// (b) A zero-free rational box refuses `no_zero_in_cell`.
// ---------------------------------------------------------------------------

#[test]
fn zero_free_rational_box_refuses_no_zero_in_cell() {
    let pair = rational_transversal();
    let failure = seed_pair(&pair, &zero_free_leaf(), config())
        .expect_err("the zero-free rational box must refuse");

    assert_eq!(
        failure.refusal,
        SeedRefusal::NoZeroInCell { component: 1 },
        "the cleared inclusion certifies component 1 zero-free"
    );
    assert_eq!(failure.refusal.code(), "no_zero_in_cell");
    assert_ne!(
        failure.refusal,
        SeedRefusal::SeedDirectionUnresolved,
        "the certificate is the reformulated positive refusal, not the old unresolved one"
    );

    // The leaf-scale exclusion predicate agrees: the cleared inclusion certifies
    // the leaf empty before any direction runs.
    let excluded = leaf_exclusion(&pair, &zero_free_leaf())
        .expect("the cleared inclusion must certify the zero-free leaf");
    assert_eq!(excluded.census.leaf_excluded_certified, 1);
    assert!(excluded.boundary.is_empty() && excluded.critical.is_empty());
}

// ---------------------------------------------------------------------------
// (c) The unit-weight F1 boundary control: byte-identical.
// ---------------------------------------------------------------------------

#[test]
fn unit_weight_reformed_path_is_byte_identical() {
    let pair = transversal();
    assert!(pair.unit_weight(), "the polynomial fixture is unit weight");

    for cell in [zero_bearing_leaf(), zero_free_leaf()] {
        let pre = seed_pair(&pair, &cell, config());
        let reformed = seed_pair_cleared(&pair, &cell, config());
        assert_eq!(
            pre, reformed,
            "at w = 1 the cleared path must reproduce the pre-packet path"
        );
    }

    // The trait defaults are the quotient form at unit weight.
    let box_ = zero_bearing_leaf();
    assert_eq!(
        pair.cleared_residual_interval(&box_),
        pair.residual_interval(&box_)
    );
    assert_eq!(pair.cleared_jacobian(&box_), pair.jacobian(&box_));
    assert_eq!(pair.cleared_hessian(&box_), pair.hessian(&box_));
}

// ---------------------------------------------------------------------------
// (d) Certificate preservation.
// ---------------------------------------------------------------------------

#[test]
fn certificate_preservation_reproduces_the_pre_reform_certification() {
    let unit = transversal();
    let rational = scaled_rational(&unit, 2.0, 3.0);
    let leaf = zero_bearing_leaf();

    let pre = seed_pair(&unit, &leaf, config()).expect("the pre-reform path certifies");
    let reformed = seed_pair(&rational, &leaf, config()).expect("the reformed path certifies");

    // Both certifications enclose the recorded expected zero.
    assert!(
        certified_domains(&pre)
            .iter()
            .any(|domain| domain_contains(domain, &EXPECTED_ZERO)),
        "the pre-reform certification must contain the expected zero: {pre:?}"
    );
    assert!(
        certified_domains(&reformed)
            .iter()
            .any(|domain| domain_contains(domain, &EXPECTED_ZERO)),
        "the reformed certification must contain the expected zero: {reformed:?}"
    );

    // The reformed enclosure contains the pre-reform certified point (the
    // certificate-preservation contract).
    let reformed_domains = certified_domains(&reformed);
    for point in certified_points(&pre) {
        assert!(
            reformed_domains
                .iter()
                .any(|domain| domain_contains(domain, &point)),
            "the reformed enclosure must contain the pre-reform certified point {point:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (e) Determinism.
// ---------------------------------------------------------------------------

#[test]
fn reformulated_seeding_is_deterministic() {
    let pair = rational_transversal();
    let leaf = zero_bearing_leaf();
    let first = seed_pair(&pair, &leaf, config()).expect("first run certifies");
    let second = seed_pair(&pair, &leaf, config()).expect("second run certifies");
    assert_eq!(first, second);
    assert_eq!(format!("{:?}", first), format!("{:?}", second));

    let first_refusal =
        seed_pair(&pair, &zero_free_leaf(), config()).expect_err("first no-zero-in-cell refusal");
    let second_refusal =
        seed_pair(&pair, &zero_free_leaf(), config()).expect_err("second no-zero-in-cell refusal");
    assert_eq!(first_refusal, second_refusal);
    assert_eq!(
        format!("{:?}", first_refusal),
        format!("{:?}", second_refusal)
    );
}

// ---------------------------------------------------------------------------
// (f) The production wiring.
// ---------------------------------------------------------------------------

#[test]
fn reformulation_is_wired_into_the_kernel() {
    let characteristic = include_str!("../src/atlas/characteristic.rs");
    for present in [
        "NoZeroInCell",
        "no_zero_in_cell",
        "NonpositiveWeight",
        "nonpositive_weight",
        "cleared_residual_interval",
        "cleared_jacobian",
        "cleared_hessian",
        "weights_interval",
        "seed_pair_cleared",
        "ClearedPair",
    ] {
        assert!(
            characteristic.contains(present),
            "the LP-RES-POLY-SEED-REFORMULATION leaf `{present}` must appear in characteristic"
        );
    }
    let bridge = include_str!("../src/bd_bridge.rs");
    for present in [
        "cleared_residual_interval",
        "cleared_jacobian",
        "cleared_hessian",
        "weights_interval",
        "fn unit_weight",
    ] {
        assert!(
            bridge.contains(present),
            "the LP-RES-POLY-SEED-REFORMULATION wiring `{present}` must appear in bd_bridge"
        );
    }
}
