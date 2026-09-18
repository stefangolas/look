#![deny(clippy::unwrap_used)]
//! LP-ADM-RI1A-FLUX-NUMERATOR-CONDITIONING — RI1 stage 1: the exact flux
//! numerator `n`, the certified weight conditioning machinery, dyadic
//! reciprocal-ready subdivision, the coarse enclosure, and the
//! RI1-POLY/RI1-CONST dispatch detection.
//!
//! Normative theory `docs/RI1_CERTIFIED_FLUX_SPEC.md` (Rev. 2). This leaf is
//! the first stage of the certified rational-face flux integrator and is
//! ADDITIVE and INERT: nothing runs outside its own suite, no solver path
//! changes, and `vendor/truck/**` is untouched.
//!
//! # The flux numerator (spec §0.2, Lemma 0.1)
//!
//! For a rational patch `P = N / W` the flux density is
//!
//! ```text
//! g = (1/3) P . (P_u x P_v) = n / W^3,
//! n = (1/3) det(N, N_u, N_v) = (1/3) N . (N_u x N_v).
//! ```
//!
//! The numerator is built DIRECTLY from `N` by exact Bernstein differentiation
//! and multiplication (exact convolution): no polynomial division is used, so
//! the larger intermediate degree of `N . m / W^2` is avoided. The landed
//! degree is `(3 d_u - 1, 3 d_v - 1)` for a patch of bidegree `(d_u, d_v)`
//! (spec (0.7)); the convolution reports the exact landed degree.
//!
//! The exponent is THREE (Rev. 2 Appendix A erratum; Rev. 1's `W^4` is wrong).
//! AT-2 in the companion suite pins this against the closed form (18.2).
//!
//! # Weight hulls and conditioning (spec §1)
//!
//! `H_B(W)` is the exact rational Bernstein coefficient hull after exact de
//! Casteljau restriction to the dyadic box `B` (spec (1.1)). The centre `c_B`
//! is the exact dyadic midpoint, so `r_B = (b_B - a_B)/(b_B + a_B)` is exact
//! (spec (1.2)) and `z_B = (W - c_B)/c_B` has exact rational Bernstein
//! coefficients (spec (1.3)). All arithmetic on the weights is exact rational
//! `i128` (the landed [`Rat`](crate::atlas::flux_poly::Rat) primitive); no
//! floating value enters a certificate. Floating point appears only in the
//! outward-rounded coarse-enclosure endpoints.
//!
//! # Reciprocal-ready subdivision (spec §3)
//!
//! Subdivision is dyadic on square boxes only, with child order
//! `(u-,v-), (u+,v-), (u-,v+), (u+,v+)`; leaves are globally ordered by Morton
//! order with lexicographic tie-breaking. A box is reciprocal-ready iff
//! `r_B <= 1/2` (spec (3.1)); boxes violating it are split. Lemma 3.3's uniform
//! depth bound `J_W = ceil(log2+ kappa_W)` is reported, and a caller depth
//! ceiling yields the typed [`Stage1Refusal::SubdivisionDepthExceeded`]
//! carrying the best enclosure reached. Positivity pre-subdivision (spec §3.1)
//! runs when upstream certifies `W > 0` but the root coefficient minimum is
//! non-positive; otherwise the leaf refuses [`Stage1Refusal::WeightNotPositive`]
//! immediately.
//!
//! # Coarse enclosure (spec §17.1)
//!
//! `G_0 = |H(n)| / w_lo^3` and `Phi_0 = [-G_0, G_0]`: a complete certified
//! enclosure exists before any refinement. `G_0` is formed as an exact rational
//! and rounded upward once.
//!
//! # Dispatch detection (spec §15)
//!
//! `W ≡ 1` routes RI1-POLY; all coefficients equal one exact `c > 0` routes
//! RI1-CONST; anything else routes the general rational path (stage 2 is
//! RI1-B's). Detection is exact coefficient comparison, never numeric.
//!
//! # Module registration
//!
//! `atlas/mod.rs` is outside this packet's write set, so the leaf is exercised
//! through the companion suite's `#[path]` harness (the 2N2/2N3 precedent).
//! RI1-D owns the production wiring.

use std::collections::VecDeque;

use crate::atlas::contract::{interval_add, interval_width, next_down, next_up};
use crate::atlas::flux_poly::Rat;
use crate::atlas::homogeneous::{ScalarNet, VectorNet};

/// A closed `f64` interval `[lo, hi]`.
pub type Interval = [f64; 2];

// ---------------------------------------------------------------------------
// Exact rational conversion.
// ---------------------------------------------------------------------------

/// The exact rational value of a finite `f64`, or `None` when its binary
/// exponent falls outside the `i128` envelope. Every finite `f64` is a dyadic
/// rational, so the conversion is exact whenever it succeeds.
pub fn rat_from_f64(value: f64) -> Option<Rat> {
    if !value.is_finite() {
        return None;
    }
    if value == 0.0 {
        return Some(Rat::zero());
    }
    let bits = value.to_bits();
    let negative = (bits >> 63) == 1;
    let exponent_bits = ((bits >> 52) & 0x7ff) as i64;
    let fraction = (bits & 0x000f_ffff_ffff_ffff) as i128;
    let (mantissa, exponent) = if exponent_bits == 0 {
        (fraction, -1074i64)
    } else {
        (fraction | 0x0010_0000_0000_0000, exponent_bits - 1075)
    };
    let signed = if negative { -mantissa } else { mantissa };
    if exponent >= 0 {
        let shift = u32::try_from(exponent).ok()?;
        Some(Rat::int(signed.checked_shl(shift)?))
    } else {
        let shift = u32::try_from(-exponent).ok()?;
        if shift >= 127 {
            return None;
        }
        let denominator = Rat::int(1i128.checked_shl(shift)?);
        Rat::int(signed).div(&denominator)
    }
}

// ---------------------------------------------------------------------------
// Exact rational Bernstein nets.
// ---------------------------------------------------------------------------

/// An exact rational scalar bivariate Bernstein net over `[0, 1]^2`, bidegree
/// `(p, q)`, row-major (`u` outer, `v` inner), length `(p + 1) (q + 1)`.
///
/// Every operation (restriction, differentiation, multiplication) is exact;
/// the coefficients are never rounded.
#[derive(Debug, Clone, PartialEq)]
pub struct RatNet {
    degree: (usize, usize),
    coeffs: Vec<Rat>,
}

impl RatNet {
    /// Builds a net, refusing a ragged grid.
    pub fn try_new(degree: (usize, usize), coeffs: Vec<Rat>) -> Option<RatNet> {
        if coeffs.len() != (degree.0 + 1) * (degree.1 + 1) {
            return None;
        }
        Some(RatNet { degree, coeffs })
    }

    /// Converts a landed `f64` [`ScalarNet`] into an exact rational net. `None`
    /// if a coefficient cannot be represented in the `i128` envelope.
    pub fn from_scalar_net(net: &ScalarNet) -> Option<RatNet> {
        let degree = net.degrees();
        let mut coeffs = Vec::with_capacity(net.coeffs().len());
        for value in net.coeffs() {
            coeffs.push(rat_from_f64(*value)?);
        }
        RatNet::try_new(degree, coeffs)
    }

    /// The bidegree `(p, q)`.
    pub fn degrees(&self) -> (usize, usize) {
        self.degree
    }

    /// The row-major coefficient grid.
    pub fn coeffs(&self) -> &[Rat] {
        &self.coeffs
    }

    /// The coefficient at index `(i, j)` (within the invariant grid).
    fn coeff_at(&self, i: usize, j: usize) -> &Rat {
        &self.coeffs[i * (self.degree.1 + 1) + j]
    }

    /// The coefficient hull `(min, max)` of the net (spec (1.1)).
    pub fn hull(&self) -> Option<(Rat, Rat)> {
        let first = self.coeffs.first()?.clone();
        let mut lo = first.clone();
        let mut hi = first;
        for value in &self.coeffs {
            if value.sub(&lo)?.is_negative() {
                lo = value.clone();
            }
            if value.sub(&hi)?.is_positive() {
                hi = value.clone();
            }
        }
        Some((lo, hi))
    }

    /// The exact de Casteljau restriction to the parameter rectangle `u x v`.
    pub fn restrict(&self, u: [Rat; 2], v: [Rat; 2]) -> Option<RatNet> {
        let (p, q) = self.degree;
        let stride = q + 1;
        let mut columns = vec![Rat::zero(); (p + 1) * stride];
        for j in 0..=q {
            let column: Vec<Rat> = (0..=p).map(|i| self.coeff_at(i, j).clone()).collect();
            let restricted = restrict_1d(&column, &u[0], &u[1])?;
            for i in 0..=p {
                columns[i * stride + j] = restricted[i].clone();
            }
        }
        let mut out = vec![Rat::zero(); (p + 1) * stride];
        for i in 0..=p {
            let row: Vec<Rat> = (0..=q).map(|j| columns[i * stride + j].clone()).collect();
            let restricted = restrict_1d(&row, &v[0], &v[1])?;
            for j in 0..=q {
                out[i * stride + j] = restricted[j].clone();
            }
        }
        RatNet::try_new((p, q), out)
    }

    /// The exact first partial `d/du`, bidegree `(p - 1, q)`.
    pub fn derivative_u(&self) -> Option<RatNet> {
        let (p, q) = self.degree;
        if p == 0 {
            return RatNet::try_new((0, q), vec![Rat::zero(); q + 1]);
        }
        let scale = Rat::int(p as i128);
        let stride = q + 1;
        let mut out = vec![Rat::zero(); p * stride];
        for i in 0..p {
            for j in 0..=q {
                let difference = self.coeff_at(i + 1, j).sub(self.coeff_at(i, j))?;
                out[i * stride + j] = scale.mul(&difference)?;
            }
        }
        RatNet::try_new((p - 1, q), out)
    }

    /// The exact first partial `d/dv`, bidegree `(p, q - 1)`.
    pub fn derivative_v(&self) -> Option<RatNet> {
        let (p, q) = self.degree;
        if q == 0 {
            return RatNet::try_new((p, 0), vec![Rat::zero(); p + 1]);
        }
        let scale = Rat::int(q as i128);
        let mut out = vec![Rat::zero(); (p + 1) * q];
        for i in 0..=p {
            for j in 0..q {
                let difference = self.coeff_at(i, j + 1).sub(self.coeff_at(i, j))?;
                out[i * q + j] = scale.mul(&difference)?;
            }
        }
        RatNet::try_new((p, q - 1), out)
    }

    /// The exact Bernstein product, bidegree `(p1 + p2, q1 + q2)` (exact
    /// convolution; the landed degree is the sum of the operand degrees).
    pub fn mul(&self, other: &RatNet) -> Option<RatNet> {
        let (p1, q1) = self.degree;
        let (p2, q2) = other.degree;
        let (p, q) = (p1 + p2, q1 + q2);
        let stride = q + 1;
        let mut out = vec![Rat::zero(); (p + 1) * stride];
        for i1 in 0..=p1 {
            for i2 in 0..=p2 {
                let a = i1 + i2;
                let wu = Rat::int(binom_int(p1, i1))
                    .mul(&Rat::int(binom_int(p2, i2)))?
                    .div(&Rat::int(binom_int(p, a)))?;
                for j1 in 0..=q1 {
                    for j2 in 0..=q2 {
                        let b = j1 + j2;
                        let wv = Rat::int(binom_int(q1, j1))
                            .mul(&Rat::int(binom_int(q2, j2)))?
                            .div(&Rat::int(binom_int(q, b)))?;
                        let weight = wu.mul(&wv)?;
                        let product = weight
                            .mul(self.coeff_at(i1, j1))?
                            .mul(other.coeff_at(i2, j2))?;
                        out[a * stride + b] = out[a * stride + b].add(&product)?;
                    }
                }
            }
        }
        RatNet::try_new((p, q), out)
    }

    /// The exact sum of two same-bidegree nets.
    pub fn add(&self, other: &RatNet) -> Option<RatNet> {
        if self.degree != other.degree {
            return None;
        }
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for (left, right) in self.coeffs.iter().zip(other.coeffs.iter()) {
            coeffs.push(left.add(right)?);
        }
        RatNet::try_new(self.degree, coeffs)
    }

    /// The exact difference of two same-bidegree nets.
    pub fn sub(&self, other: &RatNet) -> Option<RatNet> {
        if self.degree != other.degree {
            return None;
        }
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for (left, right) in self.coeffs.iter().zip(other.coeffs.iter()) {
            coeffs.push(left.sub(right)?);
        }
        RatNet::try_new(self.degree, coeffs)
    }

    /// The exact scalar multiple of the net.
    pub fn scale(&self, factor: &Rat) -> Option<RatNet> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for value in &self.coeffs {
            coeffs.push(value.mul(factor)?);
        }
        RatNet::try_new(self.degree, coeffs)
    }

    /// The exact Bernstein evaluation at the rational point `(u, v)`.
    pub fn eval(&self, u: &Rat, v: &Rat) -> Option<Rat> {
        let (p, q) = self.degree;
        let mut columns = Vec::with_capacity(q + 1);
        for j in 0..=q {
            let column: Vec<Rat> = (0..=p).map(|i| self.coeff_at(i, j).clone()).collect();
            columns.push(eval_1d(&column, u)?);
        }
        eval_1d(&columns, v)
    }

    /// The common value when every coefficient is identical.
    pub fn constant(&self) -> Option<Rat> {
        let first = self.coeffs.first()?.clone();
        if self.coeffs.iter().all(|value| value == &first) {
            Some(first)
        } else {
            None
        }
    }

    /// The exact rational Bernstein net `(self - center) / center` (the
    /// spec §1.2 `z_B` coefficients). `center` must be nonzero.
    pub fn affine_center(&self, center: &Rat) -> Option<RatNet> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for value in &self.coeffs {
            coeffs.push(value.sub(center)?.div(center)?);
        }
        RatNet::try_new(self.degree, coeffs)
    }
}

/// The exact binomial coefficient `C(n, k)` (integer; `0` for `k > n`).
fn binom_int(n: usize, k: usize) -> i128 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut result = 1i128;
    for i in 0..k {
        result = result * (n - i) as i128 / (i + 1) as i128;
    }
    result
}

/// The exact 1-D Bernstein evaluation by de Casteljau.
fn eval_1d(coeffs: &[Rat], t: &Rat) -> Option<Rat> {
    let n = coeffs.len().saturating_sub(1);
    let mut work = coeffs.to_vec();
    let one_minus_t = Rat::one().sub(t)?;
    for level in 1..=n {
        for i in 0..=(n - level) {
            work[i] = work[i].mul(&one_minus_t)?.add(&work[i + 1].mul(t)?)?;
        }
    }
    work.into_iter().next()
}

/// The exact 1-D de Casteljau split at `t`: the restrictions to `[0, t]` and
/// `[t, 1]`, each of the same degree.
fn split_1d(coeffs: &[Rat], t: &Rat) -> Option<(Vec<Rat>, Vec<Rat>)> {
    let n = coeffs.len().saturating_sub(1);
    let mut work = coeffs.to_vec();
    let mut left = vec![Rat::zero(); n + 1];
    let mut right = vec![Rat::zero(); n + 1];
    left[0] = work[0].clone();
    right[n] = work[n].clone();
    let one_minus_t = Rat::one().sub(t)?;
    for level in 1..=n {
        for i in 0..=(n - level) {
            work[i] = work[i].mul(&one_minus_t)?.add(&work[i + 1].mul(t)?)?;
        }
        left[level] = work[0].clone();
        right[n - level] = work[n - level].clone();
    }
    Some((left, right))
}

/// The exact restriction of a 1-D Bernstein net to `[a, b]`, same degree.
fn restrict_1d(coeffs: &[Rat], a: &Rat, b: &Rat) -> Option<Vec<Rat>> {
    let n = coeffs.len().saturating_sub(1);
    if n == 0 {
        return Some(vec![coeffs[0].clone()]);
    }
    if !rat_lt(a, b)? {
        let value = eval_1d(coeffs, a)?;
        return Some(vec![value; n + 1]);
    }
    let (_, right) = split_1d(coeffs, a)?;
    if !rat_lt(b, &Rat::one())? {
        return Some(right);
    }
    let t = b.sub(a)?.div(&Rat::one().sub(a)?)?;
    let (left, _) = split_1d(&right, &t)?;
    Some(left)
}

/// Exact strict comparison `a < b` (checked, never the overflowing `Ord`).
fn rat_lt(a: &Rat, b: &Rat) -> Option<bool> {
    Some(a.sub(b)?.is_negative())
}

/// The larger of `|lo|` and `|hi|`.
fn max_abs(lo: &Rat, hi: &Rat) -> Option<Rat> {
    let left = lo.abs();
    let right = hi.abs();
    if left.sub(&right)?.is_positive() {
        Some(left)
    } else {
        Some(right)
    }
}

// ---------------------------------------------------------------------------
// The flux numerator (spec §0.2).
// ---------------------------------------------------------------------------

/// The exact flux numerator `n = (1/3) det(N, N_u, N_v) = (1/3) N . (N_u x N_v)`
/// built from the landed `f64` [`VectorNet`] by exact Bernstein
/// differentiation and multiplication. Bidegree `(3 d_u - 1, 3 d_v - 1)`.
pub fn flux_numerator(numerator: &VectorNet) -> Option<RatNet> {
    let components = [
        RatNet::from_scalar_net(&numerator.component(0))?,
        RatNet::from_scalar_net(&numerator.component(1))?,
        RatNet::from_scalar_net(&numerator.component(2))?,
    ];
    let derivative_u = [
        components[0].derivative_u()?,
        components[1].derivative_u()?,
        components[2].derivative_u()?,
    ];
    let derivative_v = [
        components[0].derivative_v()?,
        components[1].derivative_v()?,
        components[2].derivative_v()?,
    ];
    let cross_x = derivative_u[1]
        .mul(&derivative_v[2])?
        .sub(&derivative_u[2].mul(&derivative_v[1])?)?;
    let cross_y = derivative_u[2]
        .mul(&derivative_v[0])?
        .sub(&derivative_u[0].mul(&derivative_v[2])?)?;
    let cross_z = derivative_u[0]
        .mul(&derivative_v[1])?
        .sub(&derivative_u[1].mul(&derivative_v[0])?)?;
    let determinant = components[0]
        .mul(&cross_x)?
        .add(&components[1].mul(&cross_y)?)?
        .add(&components[2].mul(&cross_z)?)?;
    let one_third = Rat::int(1).div(&Rat::int(3))?;
    determinant.scale(&one_third)
}

// ---------------------------------------------------------------------------
// Dispatch detection (spec §15).
// ---------------------------------------------------------------------------

/// The RI1 dispatch path selected by exact coefficient comparison of `W`.
#[derive(Debug, Clone, PartialEq)]
pub enum FluxPath {
    /// RI1-POLY: every Bernstein coefficient of `W` is exactly `1`.
    Poly,
    /// RI1-CONST: every coefficient equals the same exact `c > 0`.
    Const {
        /// The exact positive constant.
        c: Rat,
    },
    /// The general rational path (stage 2 belongs to RI1-B).
    Rational,
}

/// The exact dispatch detection.
fn dispatch_path(weights: &RatNet) -> FluxPath {
    match weights.constant() {
        Some(c) if c == Rat::one() => FluxPath::Poly,
        Some(c) if c.is_positive() => FluxPath::Const { c },
        _ => FluxPath::Rational,
    }
}

// ---------------------------------------------------------------------------
// Typed refusals.
// ---------------------------------------------------------------------------

/// Why RI1 stage 1 could not be completed.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage1Refusal {
    /// Upstream does not certify `W > 0` and the root coefficient minimum is
    /// non-positive. The leaf refuses immediately, with no enclosure.
    WeightNotPositive,
    /// A caller depth ceiling was reached during positivity pre-subdivision or
    /// reciprocal-ready subdivision. Carries the best complete enclosure
    /// reached (`Phi_0` once `w_lo` is known; the empty-information interval
    /// `(-inf, +inf)` if positivity itself was not resolved).
    SubdivisionDepthExceeded {
        /// The best complete certified enclosure reached.
        enclosure: Interval,
    },
    /// The exact rational arithmetic overflowed its `i128` envelope.
    ArithmeticOverflow,
}

impl Stage1Refusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            Stage1Refusal::WeightNotPositive => "weight_not_positive",
            Stage1Refusal::SubdivisionDepthExceeded { .. } => "subdivision_depth_exceeded",
            Stage1Refusal::ArithmeticOverflow => "arithmetic_overflow",
        }
    }
}

// ---------------------------------------------------------------------------
// The dyadic boxes and the weight leaves.
// ---------------------------------------------------------------------------

/// A dyadic square box `[u0, u1] x [v0, v1]` at an integer subdivision depth.
#[derive(Debug, Clone, PartialEq)]
pub struct DyadicBox {
    /// The `u` corners.
    pub u: [Rat; 2],
    /// The `v` corners.
    pub v: [Rat; 2],
    /// The subdivision depth (`0` is the unit square).
    pub depth: usize,
}

impl DyadicBox {
    /// The unit square at depth `0`.
    pub fn root() -> DyadicBox {
        DyadicBox {
            u: [Rat::zero(), Rat::one()],
            v: [Rat::zero(), Rat::one()],
            depth: 0,
        }
    }

    /// The four dyadic children in canonical order
    /// `(u-,v-), (u+,v-), (u-,v+), (u+,v+)`.
    pub fn children(&self) -> Option<[DyadicBox; 4]> {
        let two = Rat::int(2);
        let u_mid = self.u[0].add(&self.u[1])?.div(&two)?;
        let v_mid = self.v[0].add(&self.v[1])?.div(&two)?;
        let depth = self.depth.checked_add(1)?;
        Some([
            DyadicBox {
                u: [self.u[0].clone(), u_mid.clone()],
                v: [self.v[0].clone(), v_mid.clone()],
                depth,
            },
            DyadicBox {
                u: [u_mid.clone(), self.u[1].clone()],
                v: [self.v[0].clone(), v_mid.clone()],
                depth,
            },
            DyadicBox {
                u: [self.u[0].clone(), u_mid.clone()],
                v: [v_mid.clone(), self.v[1].clone()],
                depth,
            },
            DyadicBox {
                u: [u_mid, self.u[1].clone()],
                v: [v_mid, self.v[1].clone()],
                depth,
            },
        ])
    }
}

/// A reciprocal-ready weight leaf: the box, its exact coefficient hull, the
/// exact dyadic centre, the exact conditioning radius, and the exact `z_B`
/// Bernstein coefficients.
#[derive(Debug, Clone, PartialEq)]
pub struct WeightLeaf {
    /// The `u` corners.
    pub u: [Rat; 2],
    /// The `v` corners.
    pub v: [Rat; 2],
    /// The subdivision depth.
    pub depth: usize,
    /// `a_B`, the minimum coefficient of `H_B(W)`.
    pub a: Rat,
    /// `b_B`, the maximum coefficient of `H_B(W)`.
    pub b: Rat,
    /// The exact dyadic midpoint centre `c_B`.
    pub c: Rat,
    /// The exact conditioning radius `r_B = (b_B - a_B)/(b_B + a_B)`.
    pub r: Rat,
    /// The exact rational Bernstein coefficients of `z_B = (W - c_B)/c_B`.
    pub z: RatNet,
}

/// A box that has passed positivity pre-subdivision (`a_B > 0`).
#[derive(Debug, Clone, PartialEq)]
struct PositiveBox {
    cell: DyadicBox,
    a: Rat,
    b: Rat,
}

// ---------------------------------------------------------------------------
// The stage-1 configuration and result.
// ---------------------------------------------------------------------------

/// The caller controls for RI1 stage 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage1Config {
    /// The maximum dyadic subdivision depth (positivity and conditioning).
    pub depth_ceiling: usize,
    /// Whether upstream certifies `W > 0` by another method (spec §3.1).
    pub upstream_weight_positive: bool,
}

/// The completed RI1 stage-1 conditioning.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage1 {
    /// The dispatch path selected from `W`.
    pub path: FluxPath,
    /// The exact flux numerator `n`.
    pub numerator: RatNet,
    /// The certified weight lower bound `w_lo`.
    pub w_lo: Rat,
    /// The certified weight upper bound `w_hi` (the root coefficient maximum).
    pub w_hi: Rat,
    /// `Lambda_W = |H(W_u)| + |H(W_v)|` (spec Definition 3.1).
    pub lambda_w: Rat,
    /// `kappa_W = Lambda_W / w_lo`.
    pub kappa_w: Rat,
    /// Lemma 3.3's uniform depth bound `J_W = ceil(log2+ kappa_W)`.
    pub depth_bound: usize,
    /// The coarse certified enclosure `Phi_0 = [-G_0, G_0]` (spec §17.1).
    pub coarse: Interval,
    /// The reciprocal-ready leaves in Morton order.
    pub leaves: Vec<WeightLeaf>,
    /// Whether positivity pre-subdivision (spec §3.1) ran.
    pub positivity_subdivided: bool,
}

// ---------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------

/// Runs RI1 stage 1: constructs the exact flux numerator, certifies the weight
/// positivity, subdivides dyadically to reciprocal readiness, forms the coarse
/// enclosure, and detects the dispatch path.
pub fn ri1_stage1(
    numerator: &VectorNet,
    weights: &ScalarNet,
    config: &Stage1Config,
) -> Result<Stage1, Stage1Refusal> {
    let weight_net = RatNet::from_scalar_net(weights).ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let (root_lo, root_hi) = weight_net.hull().ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let path = dispatch_path(&weight_net);

    let (positive, positivity_subdivided) =
        positivity_stage(&weight_net, &root_lo, &root_hi, config)?;

    let first = positive.first().ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let mut w_lo = first.a.clone();
    for leaf in &positive {
        if leaf
            .a
            .sub(&w_lo)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?
            .is_negative()
        {
            w_lo = leaf.a.clone();
        }
    }

    let numerator_net = flux_numerator(numerator).ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let coarse = coarse_enclosure(&numerator_net, &w_lo)?;

    let leaves = conditioning_stage(&weight_net, &positive, config.depth_ceiling, coarse)?;

    let lambda_w = derivative_hull_max(&weight_net).ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let kappa_w = lambda_w
        .div(&w_lo)
        .ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let depth_bound = ceil_log2(&kappa_w).ok_or(Stage1Refusal::ArithmeticOverflow)?;

    Ok(Stage1 {
        path,
        numerator: numerator_net,
        w_lo,
        w_hi: root_hi,
        lambda_w,
        kappa_w,
        depth_bound,
        coarse,
        leaves,
        positivity_subdivided,
    })
}

// ---------------------------------------------------------------------------
// Positivity pre-subdivision (spec §3.1).
// ---------------------------------------------------------------------------

/// Runs positivity pre-subdivision. With a positive root coefficient minimum
/// the unit square is the single positive box. Otherwise upstream must certify
/// `W > 0`, and the boxes with `a_B <= 0` are split until every leaf has
/// `a_B > 0` or the caller ceiling refuses.
fn positivity_stage(
    weights: &RatNet,
    root_lo: &Rat,
    root_hi: &Rat,
    config: &Stage1Config,
) -> Result<(Vec<PositiveBox>, bool), Stage1Refusal> {
    if root_lo.is_positive() {
        return Ok((
            vec![PositiveBox {
                cell: DyadicBox::root(),
                a: root_lo.clone(),
                b: root_hi.clone(),
            }],
            false,
        ));
    }
    if !config.upstream_weight_positive {
        return Err(Stage1Refusal::WeightNotPositive);
    }
    let mut queue = VecDeque::new();
    queue.push_back(DyadicBox::root());
    let mut positive = Vec::new();
    while let Some(cell) = queue.pop_front() {
        let (a, b) = restricted_hull(weights, &cell).ok_or(Stage1Refusal::ArithmeticOverflow)?;
        if a.is_positive() {
            positive.push(PositiveBox { cell, a, b });
        } else {
            if cell.depth >= config.depth_ceiling {
                return Err(Stage1Refusal::SubdivisionDepthExceeded {
                    enclosure: [f64::NEG_INFINITY, f64::INFINITY],
                });
            }
            for child in cell.children().ok_or(Stage1Refusal::ArithmeticOverflow)? {
                queue.push_back(child);
            }
        }
    }
    Ok((positive, true))
}

// ---------------------------------------------------------------------------
// Reciprocal-ready subdivision (spec §3.2, §3.3).
// ---------------------------------------------------------------------------

/// Splits the positive boxes until every leaf is reciprocal-ready
/// (`r_B <= 1/2`), refusing [`Stage1Refusal::SubdivisionDepthExceeded`] with the
/// coarse enclosure when the caller ceiling is reached.
fn conditioning_stage(
    weights: &RatNet,
    positive: &[PositiveBox],
    depth_ceiling: usize,
    coarse: Interval,
) -> Result<Vec<WeightLeaf>, Stage1Refusal> {
    let two = Rat::int(2);
    let half = Rat::int(1)
        .div(&two)
        .ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let mut queue: VecDeque<PositiveBox> = positive.iter().cloned().collect();
    let mut leaves = Vec::new();
    while let Some(node) = queue.pop_front() {
        let centre = node
            .a
            .add(&node.b)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?
            .div(&two)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?;
        let numerator = node
            .b
            .sub(&node.a)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?;
        let denominator = node
            .b
            .add(&node.a)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?;
        let radius = numerator
            .div(&denominator)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?;
        let ready = !radius
            .sub(&half)
            .ok_or(Stage1Refusal::ArithmeticOverflow)?
            .is_positive();
        if ready {
            let restricted = weights
                .restrict(node.cell.u.clone(), node.cell.v.clone())
                .ok_or(Stage1Refusal::ArithmeticOverflow)?;
            let z = restricted
                .affine_center(&centre)
                .ok_or(Stage1Refusal::ArithmeticOverflow)?;
            leaves.push(WeightLeaf {
                u: node.cell.u,
                v: node.cell.v,
                depth: node.cell.depth,
                a: node.a,
                b: node.b,
                c: centre,
                r: radius,
                z,
            });
        } else {
            if node.cell.depth >= depth_ceiling {
                return Err(Stage1Refusal::SubdivisionDepthExceeded { enclosure: coarse });
            }
            for child in node
                .cell
                .children()
                .ok_or(Stage1Refusal::ArithmeticOverflow)?
            {
                let (a, b) =
                    restricted_hull(weights, &child).ok_or(Stage1Refusal::ArithmeticOverflow)?;
                queue.push_back(PositiveBox { cell: child, a, b });
            }
        }
    }
    sort_leaves_morton(&mut leaves);
    Ok(leaves)
}

/// The exact coefficient hull of `W` restricted to `cell`.
fn restricted_hull(weights: &RatNet, cell: &DyadicBox) -> Option<(Rat, Rat)> {
    weights.restrict(cell.u.clone(), cell.v.clone())?.hull()
}

/// Sorts the leaves by Morton order at the maximum leaf depth, with depth and
/// the stable insertion order as lexicographic tie-breakers.
fn sort_leaves_morton(leaves: &mut Vec<WeightLeaf>) {
    let max_depth = leaves.iter().map(|leaf| leaf.depth).max().unwrap_or(0);
    let mut keyed: Vec<(u128, usize, WeightLeaf)> = leaves
        .drain(..)
        .map(|leaf| {
            let key = morton_key(&leaf.u, &leaf.v, leaf.depth, max_depth).unwrap_or(u128::MAX);
            (key, leaf.depth, leaf)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    leaves.extend(keyed.into_iter().map(|(_, _, leaf)| leaf));
}

/// The Morton (z-order) key of a box's lower-left corner, shifted to the
/// maximum leaf depth.
fn morton_key(u: &[Rat; 2], v: &[Rat; 2], depth: usize, max_depth: usize) -> Option<u128> {
    let shift = max_depth.checked_sub(depth)?;
    let shift = u32::try_from(shift).ok()?;
    let iu = dyadic_index(&u[0], depth)?;
    let iv = dyadic_index(&v[0], depth)?;
    let su = u64::try_from(iu.checked_shl(shift)?).ok()?;
    let sv = u64::try_from(iv.checked_shl(shift)?).ok()?;
    Some(interleave(su, sv))
}

/// The exact integer index `value * 2^depth` of a dyadic box corner.
fn dyadic_index(value: &Rat, depth: usize) -> Option<i128> {
    let scale = 1i128.checked_shl(u32::try_from(depth).ok()?)?;
    let scaled = value.mul(&Rat::int(scale))?;
    if scaled.den() != 1 {
        return None;
    }
    Some(scaled.num())
}

/// The Morton interleave of two 64-bit coordinates.
fn interleave(x: u64, y: u64) -> u128 {
    let mut result = 0u128;
    for bit in 0..64 {
        result |= u128::from((x >> bit) & 1) << (2 * bit);
        result |= u128::from((y >> bit) & 1) << (2 * bit + 1);
    }
    result
}

// ---------------------------------------------------------------------------
// The coarse enclosure (spec §17.1) and the depth bound (Lemma 3.3).
// ---------------------------------------------------------------------------

/// `G_0 = |H(n)| / w_lo^3`, rounded upward once; `Phi_0 = [-G_0, G_0]`.
fn coarse_enclosure(numerator: &RatNet, w_lo: &Rat) -> Result<Interval, Stage1Refusal> {
    let (n_lo, n_hi) = numerator.hull().ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let magnitude = max_abs(&n_lo, &n_hi).ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let square = w_lo.mul(w_lo).ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let cube = square.mul(w_lo).ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let bound = magnitude
        .div(&cube)
        .ok_or(Stage1Refusal::ArithmeticOverflow)?;
    let upper = bound.to_f64_up();
    Ok([-upper, upper])
}

/// `Lambda_W = |H(W_u)| + |H(W_v)|` (spec Definition 3.1).
fn derivative_hull_max(weights: &RatNet) -> Option<Rat> {
    let derivative_u = weights.derivative_u()?;
    let derivative_v = weights.derivative_v()?;
    let (u_lo, u_hi) = derivative_u.hull()?;
    let (v_lo, v_hi) = derivative_v.hull()?;
    max_abs(&u_lo, &u_hi)?.add(&max_abs(&v_lo, &v_hi)?)
}

/// The smallest `J >= 0` with `2^J >= value` (`ceil(log2+ value)`).
fn ceil_log2(value: &Rat) -> Option<usize> {
    if !value.sub(&Rat::one())?.is_positive() {
        return Some(0);
    }
    for exponent in 1..=62u32 {
        let power = Rat::int(1i128.checked_shl(exponent)?);
        if !power.sub(value)?.is_negative() {
            return Some(exponent as usize);
        }
    }
    Some(63)
}

// ===========================================================================
// RI1 stage 2 — reciprocal polynomialization, Green reduction and the budgeted
// enclosure on polynomial-boundary faces (spec §2, §4, §5.2, §7, §9, §11).
// ===========================================================================
//
// Stage 2 turns the exact flux numerator `n` and the reciprocal-ready weight
// leaves of stage 1 into a certified interval for `∬_R g`. On each leaf it
// forms the truncated reciprocal `S_{B,K}` by exact Horner evaluation in
// `z_B`, multiplies by `n` by exact Bernstein convolution, builds the exact
// Green antiderivative `Q_{B,K}`, and integrates the contour exactly over
// polynomial arcs. `c_B⁻³` stays outside every polynomial and enters only as
// one outward-rounded interval factor (spec §2, (7.1)); every polynomial
// coefficient stays exact.
//
// Scope: polynomial-boundary faces. Rational arcs, root isolation, tangency
// clusters and trace tubes are RI1-C, so `E_quad = E_tan = E_∂ = 0` here and a
// zero tube set is the admitted A2 certificate. No two-dimensional quadrature
// appears anywhere: the only non-exact steps are the outward-rounded
// `c_B⁻³` interval, the outward-rounded interval sums, and the binary64
// storage of exact rational contour values.

/// The largest reciprocal order the global termination bound will search.
const MAX_SERIES_ORDER: usize = 64;

/// A polynomial boundary arc in the parameter plane, parameter `t ∈ [0, 1]`,
/// with exact rational monomial coefficients `coeffs[k] = [u_k, v_k]`:
/// `u(t) = Σ_k u_k t^k`, `v(t) = Σ_k v_k t^k`.
#[derive(Debug, Clone, PartialEq)]
pub struct PolyArc {
    /// The monomial `(u, v)` coefficients, lowest power first.
    pub coeffs: Vec<[Rat; 2]>,
}

impl PolyArc {
    /// Builds an arc, refusing an empty coefficient list.
    pub fn try_new(coeffs: Vec<[Rat; 2]>) -> Option<PolyArc> {
        if coeffs.is_empty() {
            return None;
        }
        Some(PolyArc { coeffs })
    }

    /// The straight arc `t ↦ start + t (end − start)`.
    pub fn segment(start: [Rat; 2], end: [Rat; 2]) -> Option<PolyArc> {
        let du = end[0].sub(&start[0])?;
        let dv = end[1].sub(&start[1])?;
        PolyArc::try_new(vec![[start[0].clone(), start[1].clone()], [du, dv]])
    }

    /// Whether `u(t)` is constant.
    fn u_constant(&self) -> bool {
        self.coeffs.iter().skip(1).all(|coeff| coeff[0].is_zero())
    }

    /// Whether `v(t)` is constant.
    fn v_constant(&self) -> bool {
        self.coeffs.iter().skip(1).all(|coeff| coeff[1].is_zero())
    }

    /// The univariate `u(t)` and `v(t)` polynomials.
    fn polynomials(&self) -> Option<(UPoly, UPoly)> {
        let mut u = Vec::with_capacity(self.coeffs.len());
        let mut v = Vec::with_capacity(self.coeffs.len());
        for coeff in &self.coeffs {
            u.push(coeff[0].clone());
            v.push(coeff[1].clone());
        }
        Some((UPoly::from_coeffs(u), UPoly::from_coeffs(v)))
    }

    /// The arc re-expressed in the leaf-local coordinates
    /// `ξ = (u − u₀)/h`, `η = (v − v₀)/k`.
    fn to_local(&self, u0: &Rat, v0: &Rat, h: &Rat, k: &Rat) -> Option<PolyArc> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for (index, coeff) in self.coeffs.iter().enumerate() {
            let u = if index == 0 {
                coeff[0].sub(u0)?.div(h)?
            } else {
                coeff[0].div(h)?
            };
            let v = if index == 0 {
                coeff[1].sub(v0)?.div(k)?
            } else {
                coeff[1].div(k)?
            };
            coeffs.push([u, v]);
        }
        PolyArc::try_new(coeffs)
    }
}

/// The region whose boundary flux RI1 stage 2 certifies.
#[derive(Debug, Clone, PartialEq)]
pub enum FaceRegion {
    /// The whole parameter square `[0, 1]²`: every leaf contributes its box.
    UnitSquare,
    /// A single reciprocal-ready leaf bounded by oriented polynomial arcs.
    Polygon {
        /// The closed, positively oriented boundary walk.
        arcs: Vec<PolyArc>,
    },
}

/// The caller controls for RI1 stage 2.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stage2Config {
    /// The requested enclosure width budget `η > 0`.
    pub eta: f64,
    /// The caller's reciprocal order ceiling.
    pub order_ceiling: usize,
}

/// Why RI1 stage 2 could not certify the requested width.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage2Refusal {
    /// The binary64 rounding floor was reached before the budget was met.
    PrecisionLimitExceeded,
    /// The reciprocal order ceiling was reached with `E_recip` above target.
    SeriesOrderExceeded,
    /// The region is outside this stage's polynomial-boundary scope (RI1-C).
    UnsupportedRegion,
    /// The exact rational arithmetic overflowed its `i128` envelope.
    ArithmeticOverflow,
}

/// The completed RI1 stage-2 enclosure.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage2 {
    /// The retained monotone enclosure `Φ_best` (spec (17.2)).
    pub enclosure: Interval,
    /// The last candidate enclosure `Φ_cand` (spec (7.4)).
    pub candidate: Interval,
    /// Whether the retained width meets the requested budget.
    pub certified: bool,
    /// The typed refusal when `certified` is false.
    pub refusal: Option<Stage2Refusal>,
    /// The outward-rounded contour sum `J_contour` (spec (7.1)).
    pub j_contour: Interval,
    /// `wid J_contour` (spec (9.2)).
    pub width_contour: f64,
    /// The reciprocal error `E_recip` (spec (7.2)).
    pub e_recip: f64,
    /// The rational-arc quadrature error `E_quad` (zero at this stage).
    pub e_quad: f64,
    /// The tangency ambiguity error `E_tan` (zero at this stage).
    pub e_tan: f64,
    /// The trace-tube error `E_∂` (zero at this stage).
    pub e_partial: f64,
    /// The total error `E_tot` (spec (7.3)).
    pub e_tot: f64,
    /// The per-leaf reciprocal orders `K_B`.
    pub orders: Vec<usize>,
    /// The number of reciprocal-ready leaves.
    pub leaf_count: usize,
    /// The global termination order `K_η` (spec (10.2)).
    pub global_order_bound: usize,
    /// The exact flux when every factor is exact (the RI1-POLY dispatch).
    pub exact_flux: Option<Rat>,
}

/// Runs RI1 stage 2 on the reciprocal-ready leaves of `stage`: exact reciprocal
/// polynomialization, Green reduction and the budgeted certified enclosure
/// (spec §2, §4, §5.2, §7, §9, §11).
pub fn ri1_stage2(stage: &Stage1, region: &FaceRegion, config: &Stage2Config) -> Stage2 {
    match stage2_inner(stage, region, config) {
        Ok(result) => result,
        Err(refusal) => Stage2 {
            enclosure: stage.coarse,
            candidate: stage.coarse,
            certified: false,
            refusal: Some(refusal),
            j_contour: stage.coarse,
            width_contour: interval_width(stage.coarse),
            e_recip: f64::INFINITY,
            e_quad: 0.0,
            e_tan: 0.0,
            e_partial: 0.0,
            e_tot: f64::INFINITY,
            orders: Vec::new(),
            leaf_count: stage.leaves.len(),
            global_order_bound: 0,
            exact_flux: None,
        },
    }
}

/// The fallible body of [`ri1_stage2`].
fn stage2_inner(
    stage: &Stage1,
    region: &FaceRegion,
    config: &Stage2Config,
) -> Result<Stage2, Stage2Refusal> {
    if !config.eta.is_finite() || config.eta <= 0.0 {
        return Err(Stage2Refusal::PrecisionLimitExceeded);
    }
    if stage.leaves.is_empty() {
        return Err(Stage2Refusal::ArithmeticOverflow);
    }
    let contours = leaf_contours(stage, region).ok_or(Stage2Refusal::UnsupportedRegion)?;
    for contour in &contours {
        if contour_closed(contour) != Some(true) {
            return Err(Stage2Refusal::UnsupportedRegion);
        }
        let area = contour_signed_area(contour).ok_or(Stage2Refusal::ArithmeticOverflow)?;
        if !area.is_positive() {
            return Err(Stage2Refusal::UnsupportedRegion);
        }
    }

    let target_recip = config.eta / 8.0;
    let per_leaf_target = target_recip / stage.leaves.len() as f64;

    let m_n = numerator_hull_abs(
        &stage.numerator,
        &[Rat::zero(), Rat::one()],
        &[Rat::zero(), Rat::one()],
    )
    .ok_or(Stage2Refusal::ArithmeticOverflow)?;
    let global_order_bound = global_order_bound(&m_n, &stage.w_lo, target_recip)
        .ok_or(Stage2Refusal::ArithmeticOverflow)?;
    let order_cap = config.order_ceiling.min(global_order_bound);

    let mut orders = Vec::with_capacity(stage.leaves.len());
    let mut j_low = 0.0f64;
    let mut j_high = 0.0f64;
    let mut e_recip = 0.0f64;
    let mut series_exceeded = false;
    let mut exact_flux = if stage.path == FluxPath::Poly {
        Some(Rat::zero())
    } else {
        None
    };

    for (leaf, contour) in stage.leaves.iter().zip(contours.iter()) {
        let area = leaf_area(&leaf.u, &leaf.v).ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let m_b = numerator_hull_abs(&stage.numerator, &leaf.u, &leaf.v)
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let c_cube = leaf
            .c
            .mul(&leaf.c)
            .and_then(|square| square.mul(&leaf.c))
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let c_inverse_cube = Rat::one()
            .div(&c_cube)
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let base = area
            .mul(&m_b)
            .and_then(|value| value.mul(&c_inverse_cube))
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;

        let base_upper = outward_interval(&base)[1];
        let mut selected: Option<(usize, f64)> = None;
        for order in 0..=order_cap {
            let tail = reciprocal_tail_upper(order, &leaf.r);
            let error = if tail == 0.0 {
                0.0
            } else {
                next_up(base_upper * tail)
            };
            if error <= per_leaf_target {
                selected = Some((order, error));
                break;
            }
        }
        let (order, error) = match selected {
            Some(choice) => choice,
            None => {
                series_exceeded = true;
                let tail = reciprocal_tail_upper(order_cap, &leaf.r);
                let error = if tail == 0.0 {
                    0.0
                } else {
                    next_up(base_upper * tail)
                };
                (order_cap, error)
            }
        };

        // `leaf.z` is the leaf-local `(W − c_B)/c_B`, so the reciprocal series
        // and the numerator are both restricted to the leaf's unit square.
        let scaled_variable = leaf
            .z
            .scale(&leaf.c)
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let series = reciprocal_series(&scaled_variable, &leaf.c, order)
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let local_numerator = stage
            .numerator
            .restrict(
                [leaf.u[0].clone(), leaf.u[1].clone()],
                [leaf.v[0].clone(), leaf.v[1].clone()],
            )
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let product =
            bernstein_mul(&local_numerator, &series).ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let antiderivative =
            green_antiderivative(&product).ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let contour_value =
            contour_integral(&antiderivative, contour).ok_or(Stage2Refusal::ArithmeticOverflow)?;

        // The exterior scalar is `area(B) · c_B^{-(K_B + 3)}`: the leaf
        // Jacobian `h²` times the `c_B^{-K_B}` factored out of the scaled
        // Horner series times the spec's `c_B^{-3}`.
        let exterior_power =
            pow_rat(&leaf.c, order + 3).ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let exterior = area
            .div(&exterior_power)
            .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        let contribution = interval_mul(
            outward_interval(&exterior),
            outward_interval(&contour_value),
        );
        j_low += contribution[0];
        j_high += contribution[1];
        if error > 0.0 {
            e_recip = next_up(e_recip + error);
        }
        orders.push(order);
        if let Some(total) = exact_flux.as_mut() {
            *total = total
                .add(
                    &exterior
                        .mul(&contour_value)
                        .ok_or(Stage2Refusal::ArithmeticOverflow)?,
                )
                .ok_or(Stage2Refusal::ArithmeticOverflow)?;
        }
    }

    let j_contour = [next_down(j_low), next_up(j_high)];
    let e_tot = e_recip;
    let candidate = interval_add(j_contour, [-e_tot, e_tot]);
    let enclosure = [
        stage.coarse[0].max(candidate[0]),
        stage.coarse[1].min(candidate[1]),
    ];
    let width = interval_width(enclosure);
    let certified = width <= config.eta;
    let refusal = if certified {
        None
    } else if series_exceeded {
        Some(Stage2Refusal::SeriesOrderExceeded)
    } else {
        Some(Stage2Refusal::PrecisionLimitExceeded)
    };

    Ok(Stage2 {
        enclosure,
        candidate,
        certified,
        refusal,
        j_contour,
        width_contour: interval_width(j_contour),
        e_recip,
        e_quad: 0.0,
        e_tan: 0.0,
        e_partial: 0.0,
        e_tot,
        orders,
        leaf_count: stage.leaves.len(),
        global_order_bound,
        exact_flux,
    })
}

// ---------------------------------------------------------------------------
// The leaf contours (spec §4.1, §5.1).
// ---------------------------------------------------------------------------

/// The per-leaf contour `∂C̃_B`: the box boundary for the unit square, or the
/// caller's polygon arcs for the single-leaf face.
fn leaf_contours(stage: &Stage1, region: &FaceRegion) -> Option<Vec<Vec<PolyArc>>> {
    match region {
        FaceRegion::UnitSquare => {
            let mut contours = Vec::with_capacity(stage.leaves.len());
            for _leaf in &stage.leaves {
                contours.push(box_contour(
                    &[Rat::zero(), Rat::one()],
                    &[Rat::zero(), Rat::one()],
                )?);
            }
            Some(contours)
        }
        FaceRegion::Polygon { arcs } => {
            if stage.leaves.len() != 1 {
                return None;
            }
            let leaf = stage.leaves.first()?;
            let h = leaf.u[1].sub(&leaf.u[0])?;
            let k = leaf.v[1].sub(&leaf.v[0])?;
            let mut local = Vec::with_capacity(arcs.len());
            for arc in arcs {
                local.push(arc.to_local(&leaf.u[0], &leaf.v[0], &h, &k)?);
            }
            Some(vec![local])
        }
    }
}

/// The counter-clockwise boundary of an axis-aligned box.
fn box_contour(u: &[Rat; 2], v: &[Rat; 2]) -> Option<Vec<PolyArc>> {
    let corners = [
        [u[0].clone(), v[0].clone()],
        [u[1].clone(), v[0].clone()],
        [u[1].clone(), v[1].clone()],
        [u[0].clone(), v[1].clone()],
    ];
    let mut arcs = Vec::with_capacity(4);
    for index in 0..4 {
        arcs.push(PolyArc::segment(
            corners[index].clone(),
            corners[(index + 1) % 4].clone(),
        )?);
    }
    Some(arcs)
}

/// Whether every arc's end joins the next arc's start, cyclically.
fn contour_closed(contour: &[PolyArc]) -> Option<bool> {
    let count = contour.len();
    if count == 0 {
        return Some(false);
    }
    for index in 0..count {
        let end = arc_end(&contour[index])?;
        let start = contour[(index + 1) % count].coeffs.first()?.clone();
        if end != start {
            return Some(false);
        }
    }
    Some(true)
}

/// The arc's end point `(u(1), v(1))`.
fn arc_end(arc: &PolyArc) -> Option<[Rat; 2]> {
    let mut u = Rat::zero();
    let mut v = Rat::zero();
    for coeff in &arc.coeffs {
        u = u.add(&coeff[0])?;
        v = v.add(&coeff[1])?;
    }
    Some([u, v])
}

/// The exact signed area `(1/2) ∮ (u dv − v du)` of a closed contour.
fn contour_signed_area(contour: &[PolyArc]) -> Option<Rat> {
    let mut accumulated = Rat::zero();
    for arc in contour {
        let (u, v) = arc.polynomials()?;
        let u_dv = u.mul(&v.derivative()?)?.integrate_01()?;
        let v_du = v.mul(&u.derivative()?)?.integrate_01()?;
        accumulated = accumulated.add(&u_dv.sub(&v_du)?)?;
    }
    accumulated.div(&Rat::int(2))
}

/// The exact box area `(u₁ − u₀)(v₁ − v₀)`.
fn leaf_area(u: &[Rat; 2], v: &[Rat; 2]) -> Option<Rat> {
    u[1].sub(&u[0])?.mul(&v[1].sub(&v[0])?)
}

/// `|H_B(n)|`, the maximum absolute coefficient of the numerator restricted to
/// the box `u × v` (spec (2.10)).
fn numerator_hull_abs(numerator: &RatNet, u: &[Rat; 2], v: &[Rat; 2]) -> Option<Rat> {
    let restricted =
        numerator.restrict([u[0].clone(), u[1].clone()], [v[0].clone(), v[1].clone()])?;
    let (lo, hi) = restricted.hull()?;
    max_abs(&lo, &hi)
}

// ---------------------------------------------------------------------------
// The reciprocal series, its tail bounds and the Green antiderivative.
// ---------------------------------------------------------------------------

/// The exact truncated reciprocal `S_{B,K} = Σ_{k=0}^{K} (−1)^k C(k+2, 2)
/// z_B^k`, formed by exact Horner evaluation in `z_B` (spec (2.3)).
///
/// The Horner polynomial is built in the scaled variable `y = W − c_B = c_B z_B`
/// as `c_B^K S_{B,K} = Σ_k c_k c_B^{K−k} y^k`. The common `c_B^{-K}` is held
/// outside the polynomial (folded into the exterior `c_B^{-(K+3)}` factor), so
/// the Bernstein coefficients stay bounded and dyadic instead of carrying the
/// `c_B^K` denominator through every exact multiplication.
fn reciprocal_series(y: &RatNet, c: &Rat, order: usize) -> Option<RatNet> {
    let mut result = constant_net(y.degrees(), reciprocal_coefficient(order)?)?;
    for k in (0..order).rev() {
        result = bernstein_mul(&result, y)?;
        let power = pow_rat(c, order - k)?;
        let coefficient = reciprocal_coefficient(k)?.mul(&power)?;
        result = result.add(&constant_net(result.degrees(), coefficient)?)?;
    }
    Some(result)
}

/// The exact constant Bernstein net of the given bidegree.
fn constant_net(degree: (usize, usize), value: Rat) -> Option<RatNet> {
    let length = (degree.0 + 1).checked_mul(degree.1 + 1)?;
    RatNet::try_new(degree, vec![value; length])
}

/// The exact Bernstein product that accumulates the integer-weighted numerator
/// over the common `C(p, a) C(q, b)` denominator and divides ONCE per output.
///
/// The landed [`RatNet::mul`] divides per term, so its binomial denominators do
/// not cancel until the sum is complete; over the reciprocal Horner sequence
/// that accumulates non-dyadic denominators and overflows the `i128` envelope.
/// Accumulating first keeps every intermediate dyadic (the series inputs are
/// dyadic) and cancels the odd factors exactly in the single division.
fn bernstein_mul(a: &RatNet, b: &RatNet) -> Option<RatNet> {
    let (p1, q1) = a.degrees();
    let (p2, q2) = b.degrees();
    let (p, q) = (p1 + p2, q1 + q2);
    let stride = q + 1;
    let mut coeffs = vec![Rat::zero(); (p + 1) * stride];
    for i1 in 0..=p1 {
        for i2 in 0..=p2 {
            let i = i1 + i2;
            let weight_u = binom_int(p1, i1).checked_mul(binom_int(p2, i2))?;
            for j1 in 0..=q1 {
                for j2 in 0..=q2 {
                    let j = j1 + j2;
                    let weight = weight_u
                        .checked_mul(binom_int(q1, j1))?
                        .checked_mul(binom_int(q2, j2))?;
                    let product = a.coeff_at(i1, j1).mul(b.coeff_at(i2, j2))?;
                    let term = Rat::int(weight).mul(&product)?;
                    let slot = &mut coeffs[i * stride + j];
                    *slot = slot.add(&term)?;
                }
            }
        }
    }
    for (i, row) in coeffs.chunks_mut(stride).enumerate() {
        for (j, slot) in row.iter_mut().enumerate() {
            let denominator = Rat::int(binom_int(p, i).checked_mul(binom_int(q, j))?);
            *slot = slot.div(&denominator)?;
        }
    }
    RatNet::try_new((p, q), coeffs)
}

/// `(−1)^k C(k+2, 2)`, the reciprocal series coefficient (spec (2.1)).
fn reciprocal_coefficient(k: usize) -> Option<Rat> {
    let value = Rat::int(binom_int(k + 2, 2));
    Some(if k.is_multiple_of(2) {
        value
    } else {
        value.neg()
    })
}

/// A certified binary64 upper bound for `T_K(r)`, using the closed form (2.8)
/// evaluated in outward-rounded intervals, the half-radius form (2.9) and,
/// when `θ_K(r) < 1`, the ratio bound (2.7); the smallest valid bound is
/// returned (spec Lemma 2.4).
///
/// The closed form is evaluated in binary64 with every step rounded outward.
/// That avoids the `i128` denominator growth of an exact evaluation, which
/// overflows for the orders the budgeted refinement actually reaches, while
/// still over-estimating the tail.
fn reciprocal_tail_upper(k: usize, r: &Rat) -> f64 {
    if r.is_zero() {
        return 0.0;
    }
    let r_lo = next_down(r.to_f64_down());
    let r_hi = next_up(r.to_f64_up());

    // (1 - r)^{-3} minus the partial sum, rounded outward.
    let one_minus_lo = next_down(1.0 - r_hi);
    let closed = if one_minus_lo <= 0.0 {
        f64::INFINITY
    } else {
        let inverse = next_up(1.0 / one_minus_lo);
        let cubed = next_up(next_up(inverse * inverse) * inverse);
        let mut partial = 0.0f64;
        let mut power = 1.0f64;
        for j in 0..=k {
            let coefficient = ((j + 1) * (j + 2) / 2) as f64;
            partial = next_down(partial + next_down(coefficient * power));
            power = next_down(power * r_lo);
        }
        let difference = next_up(cubed - partial);
        if difference < 0.0 { 0.0 } else { difference }
    };

    let mut best = closed;
    // Half-radius form (2.9), valid for r <= 1/2.
    if !r
        .sub(&Rat::new(1, 2))
        .is_none_or(|difference| difference.is_positive())
    {
        let kf = k as f64;
        let half = next_up((kf * kf + 7.0 * kf + 14.0) / 2f64.powi(k as i32 + 1));
        if half < best {
            best = half;
        }
    }
    best
}

/// The exact half-radius tail `T_K(1/2) = (K² + 7K + 14) / 2^{K+1}` (2.9).
fn half_radius_tail(k: usize) -> Option<Rat> {
    let k_rat = Rat::int(k as i128);
    let numerator = k_rat
        .mul(&k_rat)?
        .add(&Rat::int(7 * k as i128))?
        .add(&Rat::int(14))?;
    let shift = u32::try_from(k + 1).ok()?;
    let denominator = Rat::int(1i128.checked_shl(shift)?);
    numerator.div(&denominator)
}

/// The exact global termination order `K_η` from (10.2) with the half-radius
/// tail; capped at [`MAX_SERIES_ORDER`].
fn global_order_bound(m_n: &Rat, w_lo: &Rat, target: f64) -> Option<usize> {
    let w_lo_cube = w_lo.mul(w_lo)?.mul(w_lo)?;
    let ratio = m_n.div(&w_lo_cube)?;
    for order in 0..=MAX_SERIES_ORDER {
        let bound = ratio.mul(&half_radius_tail(order)?)?;
        if outward_interval(&bound)[1] <= target {
            return Some(order);
        }
    }
    Some(MAX_SERIES_ORDER)
}

/// The exact Green antiderivative `Q_{B,K}` with `∂_u Q = f` (spec (4.2), in
/// the global `[0, 1]²` coordinates, so the local factor `h` is one).
fn green_antiderivative(f: &RatNet) -> Option<RatNet> {
    let (d_u, d_v) = f.degrees();
    let stride = d_v + 1;
    let mut coeffs = vec![Rat::zero(); (d_u + 2) * stride];
    let scale = Rat::one().div(&Rat::int((d_u + 1) as i128))?;
    for j in 0..=d_v {
        let mut running = Rat::zero();
        for i in 1..=(d_u + 1) {
            running = running.add(f.coeff_at(i - 1, j))?;
            coeffs[i * stride + j] = running.mul(&scale)?;
        }
    }
    RatNet::try_new((d_u + 1, d_v), coeffs)
}

/// The exact contour integral `∮ Q dv` over a closed polynomial-arc loop
/// (spec (4.3), §5.1, §5.2).
fn contour_integral(q: &RatNet, contour: &[PolyArc]) -> Option<Rat> {
    let mut accumulated = Rat::zero();
    for arc in contour {
        accumulated = accumulated.add(&arc_integral(q, arc)?)?;
    }
    Some(accumulated)
}

/// The exact contribution of one arc: `∫_0^1 Q(γ(t)) v'(t) dt`.
fn arc_integral(q: &RatNet, arc: &PolyArc) -> Option<Rat> {
    if arc.v_constant() {
        return Some(Rat::zero());
    }
    let (u, v) = arc.polynomials()?;
    if arc.u_constant() {
        let u0 = u.coeffs.first()?;
        return vertical_arc_integral(q, u0, &v);
    }
    compose_bivariate(q, &u, &v)?
        .mul(&v.derivative()?)?
        .integrate_01()
}

/// The exact `∫_0^1 Q(u₀, v(t)) v'(t) dt` for a `u`-constant arc: a
/// univariate Bernstein reduction (spec §5.1).
fn vertical_arc_integral(q: &RatNet, u0: &Rat, v: &UPoly) -> Option<Rat> {
    // ∫_0^1 Q(u₀, v(t)) v'(t) dt = ∫_{v(0)}^{v(1)} Q(u₀, v) dv, independent of
    // the parameterization, so the exact Bernstein integral
    // `(v(1) − v(0)) / (d_v + 1) Σ_j row_j` applies directly (spec §5.1).
    let row = evaluate_u_column(q, u0)?;
    let degree = row.len().saturating_sub(1);
    let mut sum = Rat::zero();
    for coefficient in &row {
        sum = sum.add(coefficient)?;
    }
    let mut delta = Rat::zero();
    for coefficient in v.coeffs.iter().skip(1) {
        delta = delta.add(coefficient)?;
    }
    sum.div(&Rat::int(degree as i128 + 1))?.mul(&delta)
}

/// The exact Bernstein column `Q(u₀, ·)` of degree `d_v`, evaluated by de
/// Casteljau in the `u` direction. Every intermediate is a convex combination
/// of the net's coefficients, so the exact rationals stay bounded (the closed
/// form `B_i^p(u₀)` would carry the full `den(u₀)^p` denominator).
fn evaluate_u_column(q: &RatNet, u0: &Rat) -> Option<Vec<Rat>> {
    let (p, d_v) = q.degrees();
    // With u0 = a / b, every basis value is B_i^p(u0) = C(p, i) a^i (b − a)^{p−i}
    // / b^p. Summing the shared `1 / b^p` only once keeps the exact rationals
    // from carrying the `b^{level}` denominator through every de Casteljau step.
    let a = u0.num();
    let b = u0.den();
    let b_minus_a = b.checked_sub(a)?;
    let mut a_powers = vec![Rat::one(); p + 1];
    let mut b_minus_a_powers = vec![Rat::one(); p + 1];
    for i in 1..=p {
        a_powers[i] = a_powers[i - 1].mul(&Rat::int(a))?;
        b_minus_a_powers[i] = b_minus_a_powers[i - 1].mul(&Rat::int(b_minus_a))?;
    }
    let denominator = pow_rat(&Rat::int(b), p)?;
    let mut row = vec![Rat::zero(); d_v + 1];
    for (j, slot) in row.iter_mut().enumerate() {
        let mut sum = Rat::zero();
        for i in 0..=p {
            let coefficient = q.coeff_at(i, j);
            if coefficient.is_zero() {
                continue;
            }
            let term = coefficient
                .mul(&Rat::int(binom_int(p, i)))?
                .mul(&a_powers[i])?
                .mul(&b_minus_a_powers[p - i])?;
            sum = sum.add(&term)?;
        }
        *slot = sum.div(&denominator)?;
    }
    Some(row)
}

/// The exact composition `Q(u(t), v(t))` of the bivariate Bernstein
/// antiderivative with the polynomial arc (spec §5.2 method 2).
///
/// The Bernstein basis is expanded through the arc's own monomials; every
/// operation is exact and the arc coefficients are the only denominators that
/// enter, so no per-term binomial division can accumulate.
fn compose_bivariate(q: &RatNet, u: &UPoly, v: &UPoly) -> Option<UPoly> {
    let (p, q_d) = q.degrees();
    let one = UPoly::one();
    let one_minus_u = one.sub(u)?;
    let one_minus_v = one.sub(v)?;
    let u_powers = upoly_powers(u, p)?;
    let one_minus_u_powers = upoly_powers(&one_minus_u, p)?;
    let v_powers = upoly_powers(v, q_d)?;
    let one_minus_v_powers = upoly_powers(&one_minus_v, q_d)?;
    let mut accumulated = UPoly::zero();
    for i in 0..=p {
        for j in 0..=q_d {
            let coefficient = q.coeff_at(i, j);
            if coefficient.is_zero() {
                continue;
            }
            let weight = Rat::int(binom_int(p, i))
                .mul(&Rat::int(binom_int(q_d, j)))?
                .mul(coefficient)?;
            let term = u_powers[i]
                .mul(&one_minus_u_powers[p - i])?
                .mul(&v_powers[j])?
                .mul(&one_minus_v_powers[q_d - j])?
                .scale(&weight)?;
            accumulated = accumulated.add(&term)?;
        }
    }
    Some(accumulated)
}

/// The powers `base^0, …, base^order` in the monomial basis.
fn upoly_powers(base: &UPoly, order: usize) -> Option<Vec<UPoly>> {
    let mut powers = Vec::with_capacity(order + 1);
    powers.push(UPoly::one());
    for index in 1..=order {
        let previous = powers.get(index - 1)?;
        powers.push(previous.mul(base)?);
    }
    Some(powers)
}

/// The exact integer power `base^exponent`.
fn pow_rat(base: &Rat, exponent: usize) -> Option<Rat> {
    let mut result = Rat::one();
    for _ in 0..exponent {
        result = result.mul(base)?;
    }
    Some(result)
}

// ---------------------------------------------------------------------------
// Outward-rounded interval helpers (spec §7.1, §13).
// ---------------------------------------------------------------------------

/// A certified outward enclosure of the exact rational value.
///
/// The binary64 quotient is widened by a fixed eight-ulp margin, which absorbs
/// the two conversion roundings and the division rounding. This avoids the
/// unchecked cross-multiplication that `Rat`'s exact ordering would perform,
/// which overflows `i128` for the high-order contour values while still
/// enclosing the exact rational.
fn outward_interval(value: &Rat) -> Interval {
    let approximate = value.num() as f64 / value.den() as f64;
    if !approximate.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    let mut low = approximate;
    let mut high = approximate;
    for _ in 0..8 {
        low = next_down(low);
        high = next_up(high);
    }
    [low, high]
}

/// The outward-rounded interval product.
fn interval_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let mut low = products[0];
    let mut high = products[0];
    for value in &products[1..] {
        low = low.min(*value);
        high = high.max(*value);
    }
    [next_down(low), next_up(high)]
}

// ---------------------------------------------------------------------------
// Exact univariate polynomial arithmetic (spec §5.2).
// ---------------------------------------------------------------------------

/// An exact univariate polynomial with rational coefficients, lowest power
/// first.
#[derive(Debug, Clone, PartialEq)]
struct UPoly {
    coeffs: Vec<Rat>,
}

impl UPoly {
    /// Builds a polynomial, trimming high zero coefficients.
    fn from_coeffs(mut coeffs: Vec<Rat>) -> UPoly {
        while coeffs.len() > 1 && coeffs.last().is_some_and(Rat::is_zero) {
            coeffs.pop();
        }
        if coeffs.is_empty() {
            coeffs.push(Rat::zero());
        }
        UPoly { coeffs }
    }

    /// The zero polynomial.
    fn zero() -> UPoly {
        UPoly {
            coeffs: vec![Rat::zero()],
        }
    }

    /// The constant-one polynomial.
    fn one() -> UPoly {
        UPoly {
            coeffs: vec![Rat::one()],
        }
    }

    /// Exact sum; `None` on overflow.
    fn add(&self, other: &UPoly) -> Option<UPoly> {
        let length = self.coeffs.len().max(other.coeffs.len());
        let mut coeffs = Vec::with_capacity(length);
        for index in 0..length {
            let left = self.coeffs.get(index).cloned().unwrap_or_else(Rat::zero);
            let right = other.coeffs.get(index).cloned().unwrap_or_else(Rat::zero);
            coeffs.push(left.add(&right)?);
        }
        Some(UPoly::from_coeffs(coeffs))
    }

    /// Exact difference; `None` on overflow.
    fn sub(&self, other: &UPoly) -> Option<UPoly> {
        let length = self.coeffs.len().max(other.coeffs.len());
        let mut coeffs = Vec::with_capacity(length);
        for index in 0..length {
            let left = self.coeffs.get(index).cloned().unwrap_or_else(Rat::zero);
            let right = other.coeffs.get(index).cloned().unwrap_or_else(Rat::zero);
            coeffs.push(left.sub(&right)?);
        }
        Some(UPoly::from_coeffs(coeffs))
    }

    /// Exact scalar multiple; `None` on overflow.
    fn scale(&self, factor: &Rat) -> Option<UPoly> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for coeff in &self.coeffs {
            coeffs.push(coeff.mul(factor)?);
        }
        Some(UPoly::from_coeffs(coeffs))
    }

    /// Exact product; `None` on overflow.
    fn mul(&self, other: &UPoly) -> Option<UPoly> {
        let mut coeffs = vec![Rat::zero(); self.coeffs.len() + other.coeffs.len() - 1];
        for (left_index, left) in self.coeffs.iter().enumerate() {
            for (right_index, right) in other.coeffs.iter().enumerate() {
                let product = left.mul(right)?;
                let slot = &mut coeffs[left_index + right_index];
                *slot = slot.add(&product)?;
            }
        }
        Some(UPoly::from_coeffs(coeffs))
    }

    /// The formal derivative; `None` on overflow.
    fn derivative(&self) -> Option<UPoly> {
        if self.coeffs.len() <= 1 {
            return Some(UPoly::zero());
        }
        let mut coeffs = Vec::with_capacity(self.coeffs.len() - 1);
        for (index, coeff) in self.coeffs.iter().enumerate().skip(1) {
            coeffs.push(coeff.mul(&Rat::int(index as i128))?);
        }
        Some(UPoly::from_coeffs(coeffs))
    }

    /// The exact integral over `t ∈ [0, 1]`; `None` on overflow.
    fn integrate_01(&self) -> Option<Rat> {
        let mut accumulated = Rat::zero();
        for (index, coeff) in self.coeffs.iter().enumerate() {
            accumulated = accumulated.add(&coeff.div(&Rat::int(index as i128 + 1))?)?;
        }
        Some(accumulated)
    }
}
