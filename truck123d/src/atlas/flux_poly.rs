//! CT-405A-RESOLVED-FLUX-POLY — P13 exact path: Green-contour flux over
//! resolved polynomial faces.
//!
//! Build-spec Wave 4, flux tranche. Normative theory `docs/CONTACT_ATLAS_SPEC.md`
//! §13 (Theorem 17, exact polynomial resolved-region flux). This module
//! discharges ONE obligation: for an arrangement face whose bounding contours
//! are polynomial-trace segments (the CT-403b approximants with certified
//! remainders), compute the flux integral EXACTLY.
//!
//! # The exact path
//!
//! The residual model is the landed [`crate::atlas::contract`] one. The
//! resolved-region integrand is a polynomial `g_p(u, v)`; the spec's Green
//! reduction chooses a polynomial antiderivative `P` with
//! `∂P/∂u = g_p` and evaluates
//!
//! ```text
//! integral_R g_p du dv = contour_integral_{dR} P dv.
//! ```
//!
//! Composition of a polynomial `P` with a polynomial boundary arc is again
//! polynomial, so the line integral is a rational number. This module computes
//! it in EXACT rational arithmetic (`i128` numerator/denominator, always
//! normalized): no floating point enters the certified value (pre-made
//! judgement 1). The outward-rounded interval helpers of the CT-000 contract
//! wrap the exact rational ONLY to expose the certificate envelope.
//!
//! # Tube correction (pre-made judgement 2)
//!
//! The contour segments are the nominal polynomial approximants of true
//! projected contact arcs; the CT-403b remainder certificates bound each true
//! arc inside a tube of half-width `rho`. The tube's possible extra flux is
//! bounded by the CT-403c law (spec eq. 12)
//!
//! ```text
//! w_i <= S_i M_i (2 L_i rho_i + pi rho_i^2)
//! ```
//!
//! and is added as a separate, nonnegative CORRECTION term. The certificate is
//! `(exact-poly-flux ± tube-correction)`; the correction is reported on its own
//! so the consumer sees both the exact value and the envelope. `L_i` is a
//! rational upper bound on the arc length (the derivative `L1` norm), and
//! `pi` is replaced by the rational upper bound `355/113` so the correction
//! itself stays exact.
//!
//! # Orientation (pre-made judgement 3)
//!
//! Orientation is read from the arrangement face's boundary walk: the arcs of
//! a contour are given in walk order, the outer walk is counter-clockwise
//! (positive exact signed area) and every hole walk is clockwise (negative).
//! A face whose exact signed areas contradict their walk role refuses
//! [`FluxRefusal::ContourOrientationUncertified`] — never a sign guess.
//!
//! # Module registration
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this Wave-4 leaf; the packet's `write_allow` covers only this module
//! and its suite, so no module-registration edit is made (the CT-202 / CT-400 /
//! CT-404 precedent). The suite compiles this file directly with `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::contract::{next_down, next_up};
use crate::atlas::refusal::AtlasRefusal;

// ---------------------------------------------------------------------------
// Exact rational arithmetic.
// ---------------------------------------------------------------------------

/// An exact rational number: a normalized `i128` numerator over a positive
/// `i128` denominator. `PartialEq`/`Eq` are bit-exact by construction.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rat {
    num: i128,
    den: i128,
}

impl Rat {
    /// Builds `num / den`, normalized (positive denominator, lowest terms).
    ///
    /// # Panics
    ///
    /// Panics if `den == 0`.
    pub fn new(num: i128, den: i128) -> Rat {
        assert!(den != 0, "rational denominator must be nonzero");
        let (num, den) = if den < 0 { (-num, -den) } else { (num, den) };
        let divisor = gcd(num.unsigned_abs(), den as u128) as i128;
        Rat {
            num: num / divisor,
            den: den / divisor,
        }
    }

    /// The exact integer `value`.
    pub fn int(value: i128) -> Rat {
        Rat { num: value, den: 1 }
    }

    /// The exact zero.
    pub fn zero() -> Rat {
        Rat { num: 0, den: 1 }
    }

    /// The exact one.
    pub fn one() -> Rat {
        Rat { num: 1, den: 1 }
    }

    /// The numerator (carries the sign).
    pub fn num(&self) -> i128 {
        self.num
    }

    /// The denominator (always positive).
    pub fn den(&self) -> i128 {
        self.den
    }

    /// Whether the value is exactly zero.
    pub fn is_zero(&self) -> bool {
        self.num == 0
    }

    /// Whether the value is strictly negative.
    pub fn is_negative(&self) -> bool {
        self.num < 0
    }

    /// Whether the value is strictly positive.
    pub fn is_positive(&self) -> bool {
        self.num > 0
    }

    /// The additive inverse.
    pub fn neg(&self) -> Rat {
        Rat {
            num: -self.num,
            den: self.den,
        }
    }

    /// The absolute value.
    pub fn abs(&self) -> Rat {
        Rat {
            num: self.num.abs(),
            den: self.den,
        }
    }

    /// Exact addition; `None` on `i128` overflow.
    pub fn add(&self, other: &Rat) -> Option<Rat> {
        let num = self
            .num
            .checked_mul(other.den)?
            .checked_add(other.num.checked_mul(self.den)?)?;
        let den = self.den.checked_mul(other.den)?;
        Some(Rat::new(num, den))
    }

    /// Exact subtraction; `None` on `i128` overflow.
    pub fn sub(&self, other: &Rat) -> Option<Rat> {
        let num = self
            .num
            .checked_mul(other.den)?
            .checked_sub(other.num.checked_mul(self.den)?)?;
        let den = self.den.checked_mul(other.den)?;
        Some(Rat::new(num, den))
    }

    /// Exact multiplication; `None` on `i128` overflow.
    pub fn mul(&self, other: &Rat) -> Option<Rat> {
        let num = self.num.checked_mul(other.num)?;
        let den = self.den.checked_mul(other.den)?;
        Some(Rat::new(num, den))
    }

    /// Exact division; `None` for a zero divisor or on `i128` overflow.
    pub fn div(&self, other: &Rat) -> Option<Rat> {
        if other.num == 0 {
            return None;
        }
        let num = self.num.checked_mul(other.den)?;
        let den = self.den.checked_mul(other.num)?;
        Some(Rat::new(num, den))
    }

    /// The largest `f64` not exceeding the exact value.
    pub fn to_f64_down(&self) -> f64 {
        let approximate = self.num as f64 / self.den as f64;
        match f64_exact(approximate) {
            Some(exact) if exact > *self => approximate.next_down(),
            Some(_) => approximate,
            None => approximate.next_down(),
        }
    }

    /// The smallest `f64` not below the exact value.
    pub fn to_f64_up(&self) -> f64 {
        let approximate = self.num as f64 / self.den as f64;
        match f64_exact(approximate) {
            Some(exact) if exact < *self => approximate.next_up(),
            Some(_) => approximate,
            None => approximate.next_up(),
        }
    }

    /// The nearest `f64` (used only for report ratios, never the certificate).
    pub fn to_f64(&self) -> f64 {
        self.num as f64 / self.den as f64
    }
}

impl Ord for Rat {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

impl PartialOrd for Rat {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Greatest common divisor of two `u128`s (`1` when both are zero).
fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let remainder = a % b;
        a = b;
        b = remainder;
    }
    if a == 0 { 1 } else { a }
}

/// The exact rational value of a finite `f64`, or `None` when it cannot be
/// represented in the `i128` envelope (extreme exponents).
fn f64_exact(value: f64) -> Option<Rat> {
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
        Some(Rat::new(signed, 1i128.checked_shl(shift)?))
    }
}

// ---------------------------------------------------------------------------
// Refusals.
// ---------------------------------------------------------------------------

/// Why a resolved polynomial face's flux could not be certified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FluxRefusal {
    /// The boundary walk's exact signed area contradicts its orientation role:
    /// a face with inconsistent orientation. Never a sign guess.
    ContourOrientationUncertified,
    /// The face is malformed (empty, non-closed, non-polynomial, or a bad
    /// selector) or a non-orientation obligation failed.
    ResolvedFluxUncertified,
    /// The exact rational arithmetic overflowed its `i128` envelope.
    ArithmeticOverflow,
}

impl FluxRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            FluxRefusal::ContourOrientationUncertified => "contour_orientation_uncertified",
            FluxRefusal::ResolvedFluxUncertified => "resolved_flux_uncertified",
            FluxRefusal::ArithmeticOverflow => "arithmetic_overflow",
        }
    }

    /// The frozen atlas refusal this cause maps to.
    pub fn atlas_refusal(self) -> AtlasRefusal {
        AtlasRefusal::ResolvedFluxUncertified
    }
}

// ---------------------------------------------------------------------------
// Input model.
// ---------------------------------------------------------------------------

/// One polynomial arc of a contour in the parameter plane, parameter `t` in
/// `[0, 1]`.
///
/// `coeffs[k] = [u_k, v_k]` is the monomial coefficient of `t^k`, so
/// `u(t) = sum_k u_k t^k` and `v(t) = sum_k v_k t^k`. Exact rational
/// coefficients keep the line integral rational.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyArc {
    /// The monomial `(u, v)` coefficients, lowest power first.
    pub coeffs: Vec<[Rat; 2]>,
    /// The certified CT-403b/403c tube data for this span.
    pub tube: TubeSpan,
}

impl PolyArc {
    /// The arc's start point `(u(0), v(0))`.
    pub fn start(&self) -> Option<[Rat; 2]> {
        self.coeffs.first().cloned()
    }

    /// The arc's end point `(u(1), v(1))`.
    pub fn end(&self) -> Option<[Rat; 2]> {
        let mut u = Rat::zero();
        let mut v = Rat::zero();
        for coeff in &self.coeffs {
            u = u.add(&coeff[0])?;
            v = v.add(&coeff[1])?;
        }
        Some([u, v])
    }
}

/// The CT-403b/403c certified tube data of one contour span (spec eq. 12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TubeSpan {
    /// The certified tube half-width `rho_i >= 0`.
    pub half_width: Rat,
    /// The selector diameter `S_i` in `[0, 2]`.
    pub selector_diameter: Rat,
    /// The certified flux-density bound `M_i >= 0` over the tube.
    pub flux_bound: Rat,
}

impl TubeSpan {
    /// The trivial zero-width span (no certified remainder).
    pub fn zero() -> TubeSpan {
        TubeSpan {
            half_width: Rat::zero(),
            selector_diameter: Rat::zero(),
            flux_bound: Rat::zero(),
        }
    }
}

/// A closed polynomial contour: arcs in boundary-walk order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyContour {
    /// The arcs, in walk order; the last arc's end joins the first's start.
    pub arcs: Vec<PolyArc>,
}

/// A resolved polynomial face: the selector value and the boundary walk.
///
/// `outer` is the counter-clockwise outer walk; `holes` are the clockwise hole
/// walks (mirroring `crate::atlas::arrangement::ArrFace`). `selector` is
/// `s_R` in `{-1, 0, +1}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyFace {
    /// The certified Boolean selector `s_R` in `{-1, 0, +1}`.
    pub selector: i8,
    /// The counter-clockwise outer contour.
    pub outer: PolyContour,
    /// The clockwise hole contours.
    pub holes: Vec<PolyContour>,
}

/// One monomial term `coeff * u^{u_pow} * v^{v_pow}` of the flux integrand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyTerm {
    /// The power of `u`.
    pub u_pow: u32,
    /// The power of `v`.
    pub v_pow: u32,
    /// The exact rational coefficient.
    pub coeff: Rat,
}

/// The polynomial flux integrand `g_p(u, v)` in monomial form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolyIntegrand {
    /// The monomial terms.
    pub terms: Vec<PolyTerm>,
}

impl PolyIntegrand {
    /// The identically-zero integrand.
    pub fn zero() -> PolyIntegrand {
        PolyIntegrand { terms: Vec::new() }
    }
}

// ---------------------------------------------------------------------------
// Output model.
// ---------------------------------------------------------------------------

/// The certified resolved-region flux.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FluxCertificate {
    /// The face selector `s_R`.
    pub selector: i8,
    /// The EXACT polynomial contribution `s_R * integral_R g_p` (rational).
    pub exact: Rat,
    /// The nonnegative tube-correction bound `|s_R| * sum_i w_i`.
    pub correction: Rat,
    /// The outward-rounded envelope `[exact - correction, exact + correction]`.
    pub envelope: [f64; 2],
    /// The envelope width `envelope[1] - envelope[0]`.
    pub width: f64,
    /// The report ratio `correction / width` (the correction's share of the
    /// certificate width; the consumer checks tightness against it).
    pub correction_over_width: f64,
}

// ---------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------

/// The orientation role a contour's walk must certify.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OrientationRole {
    /// Counter-clockwise, positive exact signed area.
    CounterClockwise,
    /// Clockwise, negative exact signed area.
    Clockwise,
}

/// Computes the exact resolved-region flux over a polynomial face, wrapped in
/// the certified tube-correction envelope.
///
/// The returned [`FluxCertificate::exact`] is the exact rational Green-contour
/// value; [`FluxCertificate::envelope`] additionally contains the tube
/// uncertainty of the CT-403b remainders. A mis-oriented boundary walk refuses
/// [`FluxRefusal::ContourOrientationUncertified`].
pub fn flux_resolved_poly(
    face: &PolyFace,
    integrand: &PolyIntegrand,
) -> Result<FluxCertificate, FluxRefusal> {
    if !(-1..=1).contains(&face.selector) {
        return Err(FluxRefusal::ResolvedFluxUncertified);
    }
    validate_contour(&face.outer, OrientationRole::CounterClockwise)?;
    for hole in &face.holes {
        validate_contour(hole, OrientationRole::Clockwise)?;
    }

    // P = the exact u-antiderivative of g_p, so dP/du = g_p and the spec's
    // Green reduction is flux = contour_integral P dv.
    let antiderivative = antiderivative(integrand)?;

    let mut exact = Rat::zero();
    exact = exact
        .add(&contour_flux(&face.outer, &antiderivative)?)
        .ok_or(FluxRefusal::ArithmeticOverflow)?;
    for hole in &face.holes {
        exact = exact
            .add(&contour_flux(hole, &antiderivative)?)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    let selector = Rat::int(i128::from(face.selector));
    exact = exact
        .mul(&selector)
        .ok_or(FluxRefusal::ArithmeticOverflow)?;

    let mut correction = Rat::zero();
    correction = correction
        .add(&contour_correction(&face.outer)?)
        .ok_or(FluxRefusal::ArithmeticOverflow)?;
    for hole in &face.holes {
        correction = correction
            .add(&contour_correction(hole)?)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    let selector_magnitude = Rat::int(i128::from(face.selector.unsigned_abs()));
    correction = correction
        .mul(&selector_magnitude)
        .ok_or(FluxRefusal::ArithmeticOverflow)?;

    let exact_lo = exact.to_f64_down();
    let exact_hi = exact.to_f64_up();
    let correction_hi = correction.to_f64_up();
    let lo = next_down(exact_lo - correction_hi);
    let hi = next_up(exact_hi + correction_hi);
    let width = hi - lo;
    let correction_over_width = if width > 0.0 {
        correction.to_f64() / width
    } else {
        0.0
    };

    Ok(FluxCertificate {
        selector: face.selector,
        exact,
        correction,
        envelope: [lo, hi],
        width,
        correction_over_width,
    })
}

/// The exact polynomial `u`-antiderivative `P` with `∂P/∂u = g_p`.
pub fn antiderivative(integrand: &PolyIntegrand) -> Result<Vec<PolyTerm>, FluxRefusal> {
    let mut out = Vec::with_capacity(integrand.terms.len());
    for term in &integrand.terms {
        let power = term
            .u_pow
            .checked_add(1)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let divisor = Rat::int(i128::from(power));
        let coeff = term
            .coeff
            .div(&divisor)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        out.push(PolyTerm {
            u_pow: power,
            v_pow: term.v_pow,
            coeff,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Contour validation and orientation.
// ---------------------------------------------------------------------------

/// Validates closure and the exact signed-area orientation role.
fn validate_contour(contour: &PolyContour, role: OrientationRole) -> Result<(), FluxRefusal> {
    if contour.arcs.is_empty() {
        return Err(FluxRefusal::ResolvedFluxUncertified);
    }
    if !contour_is_closed(contour) {
        return Err(FluxRefusal::ResolvedFluxUncertified);
    }
    let area = contour_signed_area(contour)?;
    let certified = match role {
        OrientationRole::CounterClockwise => area.is_positive(),
        OrientationRole::Clockwise => area.is_negative(),
    };
    if !certified {
        return Err(FluxRefusal::ContourOrientationUncertified);
    }
    Ok(())
}

/// Whether every arc's end joins the next arc's start, cyclically.
fn contour_is_closed(contour: &PolyContour) -> bool {
    let count = contour.arcs.len();
    if count == 0 {
        return false;
    }
    for index in 0..count {
        let Some(end) = contour.arcs[index].end() else {
            return false;
        };
        let Some(start) = contour.arcs[(index + 1) % count].start() else {
            return false;
        };
        if end != start {
            return false;
        }
    }
    true
}

/// The exact signed area `(1/2) contour_integral (u dv - v du)` of a contour.
fn contour_signed_area(contour: &PolyContour) -> Result<Rat, FluxRefusal> {
    let mut accumulated = Rat::zero();
    for arc in &contour.arcs {
        let (u, v) = arc_polynomials(arc)?;
        let u_dv = u
            .mul(&v.derivative()?)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .integrate_01()
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let v_du = v
            .mul(&u.derivative()?)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .integrate_01()
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        accumulated = accumulated
            .add(&u_dv.sub(&v_du).ok_or(FluxRefusal::ArithmeticOverflow)?)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    accumulated
        .div(&Rat::int(2))
        .ok_or(FluxRefusal::ArithmeticOverflow)
}

// ---------------------------------------------------------------------------
// The exact Green line integral.
// ---------------------------------------------------------------------------

/// The exact `contour_integral P dv` over one contour, in walk order.
fn contour_flux(contour: &PolyContour, antiderivative: &[PolyTerm]) -> Result<Rat, FluxRefusal> {
    let mut accumulated = Rat::zero();
    for arc in &contour.arcs {
        let (u, v) = arc_polynomials(arc)?;
        let evaluated = evaluate_on_arc(antiderivative, &u, &v)?;
        let integrand = evaluated
            .mul(&v.derivative()?)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let contribution = integrand
            .integrate_01()
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        accumulated = accumulated
            .add(&contribution)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    Ok(accumulated)
}

/// Substitutes the arc's `(u(t), v(t))` into a bivariate polynomial.
fn evaluate_on_arc(terms: &[PolyTerm], u: &Poly1, v: &Poly1) -> Result<Poly1, FluxRefusal> {
    let mut accumulated = Poly1::zero();
    for term in terms {
        let u_power = u.pow(term.u_pow)?;
        let v_power = v.pow(term.v_pow)?;
        let product = u_power
            .mul(&v_power)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .scale(&term.coeff)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        accumulated = accumulated
            .add(&product)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    Ok(accumulated)
}

/// Splits an arc into its exact univariate `u(t)` and `v(t)` polynomials.
fn arc_polynomials(arc: &PolyArc) -> Result<(Poly1, Poly1), FluxRefusal> {
    if arc.coeffs.is_empty() {
        return Err(FluxRefusal::ResolvedFluxUncertified);
    }
    let mut u = Vec::with_capacity(arc.coeffs.len());
    let mut v = Vec::with_capacity(arc.coeffs.len());
    for coeff in &arc.coeffs {
        u.push(coeff[0].clone());
        v.push(coeff[1].clone());
    }
    Ok((Poly1::from_coeffs(u), Poly1::from_coeffs(v)))
}

// ---------------------------------------------------------------------------
// The tube-correction bound (spec eq. 12).
// ---------------------------------------------------------------------------

/// A rational upper bound on `pi` (`355/113 > pi`).
fn pi_upper() -> Rat {
    Rat::new(355, 113)
}

/// The nonnegative correction bound over one contour, summing spec eq. (12)
/// over its spans.
fn contour_correction(contour: &PolyContour) -> Result<Rat, FluxRefusal> {
    let mut accumulated = Rat::zero();
    for arc in &contour.arcs {
        let length = arc_length_upper(arc)?;
        let rho = &arc.tube.half_width;
        let selector_diameter = &arc.tube.selector_diameter;
        let flux_bound = &arc.tube.flux_bound;
        if rho.is_negative() || selector_diameter.is_negative() || flux_bound.is_negative() {
            return Err(FluxRefusal::ResolvedFluxUncertified);
        }
        if selector_diameter > &Rat::int(2) {
            return Err(FluxRefusal::ResolvedFluxUncertified);
        }
        let linear = length
            .mul(rho)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .mul(&Rat::int(2))
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let quadratic = rho
            .mul(rho)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .mul(&pi_upper())
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let tube_area = linear
            .add(&quadratic)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let span_width = selector_diameter
            .mul(flux_bound)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .mul(&tube_area)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        accumulated = accumulated
            .add(&span_width)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    Ok(accumulated)
}

/// A rational upper bound on a polynomial arc's length: the derivative `L1`
/// norm `sum_k k (|u_k| + |v_k|) >= integral |c'(t)| dt` on `t in [0, 1]`.
fn arc_length_upper(arc: &PolyArc) -> Result<Rat, FluxRefusal> {
    let mut total = Rat::zero();
    for (index, coeff) in arc.coeffs.iter().enumerate() {
        if index == 0 {
            continue;
        }
        let weight = Rat::int(index as i128);
        let du = coeff[0]
            .abs()
            .mul(&weight)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        let dv = coeff[1]
            .abs()
            .mul(&weight)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
        total = total
            .add(&du)
            .ok_or(FluxRefusal::ArithmeticOverflow)?
            .add(&dv)
            .ok_or(FluxRefusal::ArithmeticOverflow)?;
    }
    Ok(total)
}

// ---------------------------------------------------------------------------
// Exact univariate polynomial arithmetic.
// ---------------------------------------------------------------------------

/// A univariate polynomial with exact rational coefficients, lowest first.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Poly1 {
    coeffs: Vec<Rat>,
}

impl Poly1 {
    /// The zero polynomial.
    fn zero() -> Poly1 {
        Poly1 {
            coeffs: vec![Rat::zero()],
        }
    }

    /// The constant-one polynomial.
    fn one() -> Poly1 {
        Poly1 {
            coeffs: vec![Rat::one()],
        }
    }

    /// Builds a polynomial, trimming high zero coefficients.
    fn from_coeffs(mut coeffs: Vec<Rat>) -> Poly1 {
        while coeffs.len() > 1 && coeffs.last().is_some_and(Rat::is_zero) {
            coeffs.pop();
        }
        if coeffs.is_empty() {
            coeffs.push(Rat::zero());
        }
        Poly1 { coeffs }
    }

    /// Exact addition; `None` on overflow.
    fn add(&self, other: &Poly1) -> Option<Poly1> {
        let length = self.coeffs.len().max(other.coeffs.len());
        let mut coeffs = Vec::with_capacity(length);
        for index in 0..length {
            let left = self.coeffs.get(index).cloned().unwrap_or_else(Rat::zero);
            let right = other.coeffs.get(index).cloned().unwrap_or_else(Rat::zero);
            coeffs.push(left.add(&right)?);
        }
        Some(Poly1::from_coeffs(coeffs))
    }

    /// Exact multiplication; `None` on overflow.
    fn mul(&self, other: &Poly1) -> Option<Poly1> {
        let mut coeffs = vec![Rat::zero(); self.coeffs.len() + other.coeffs.len() - 1];
        for (left_index, left) in self.coeffs.iter().enumerate() {
            for (right_index, right) in other.coeffs.iter().enumerate() {
                let product = left.mul(right)?;
                coeffs[left_index + right_index] =
                    coeffs[left_index + right_index].add(&product)?;
            }
        }
        Some(Poly1::from_coeffs(coeffs))
    }

    /// Exact scaling by a rational; `None` on overflow.
    fn scale(&self, factor: &Rat) -> Option<Poly1> {
        let mut coeffs = Vec::with_capacity(self.coeffs.len());
        for coeff in &self.coeffs {
            coeffs.push(coeff.mul(factor)?);
        }
        Some(Poly1::from_coeffs(coeffs))
    }

    /// Exact integer power; `None` on overflow.
    fn pow(&self, exponent: u32) -> Result<Poly1, FluxRefusal> {
        let mut result = Poly1::one();
        for _ in 0..exponent {
            result = result.mul(self).ok_or(FluxRefusal::ArithmeticOverflow)?;
        }
        Ok(result)
    }

    /// The formal derivative; `None` on overflow.
    fn derivative(&self) -> Result<Poly1, FluxRefusal> {
        if self.coeffs.len() <= 1 {
            return Ok(Poly1::zero());
        }
        let mut coeffs = Vec::with_capacity(self.coeffs.len() - 1);
        for (index, coeff) in self.coeffs.iter().enumerate().skip(1) {
            let scaled = coeff
                .mul(&Rat::int(index as i128))
                .ok_or(FluxRefusal::ArithmeticOverflow)?;
            coeffs.push(scaled);
        }
        Ok(Poly1::from_coeffs(coeffs))
    }

    /// The exact integral over `t in [0, 1]`; `None` on overflow.
    fn integrate_01(&self) -> Option<Rat> {
        let mut accumulated = Rat::zero();
        for (index, coeff) in self.coeffs.iter().enumerate() {
            let divisor = Rat::int(index as i128 + 1);
            accumulated = accumulated.add(&coeff.div(&divisor)?)?;
        }
        Some(accumulated)
    }
}
