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
