//! CT-405B-RESOLVED-FLUX-RATIONAL — RI1: the rational case via the landed
//! FHC-G1 reciprocal-power machinery.
//!
//! Build-spec Wave 4, flux tranche, last core obligation. Normative theory
//! `docs/CONTACT_ATLAS_SPEC.md` §13 (RI1, the rational resolved-region
//! integrator). This module extends CT-405A's exact Green-contour flux from
//! polynomial boundary arcs to RATIONAL boundary arcs — the contact curve
//! between two rational spline patches is rational, not polynomial.
//!
//! # What is inherited unchanged from CT-405A
//!
//! The residual model, the exact-rational contract, the tube correction
//! (spec eq. 12, with the rational upper bound `355/113` for `pi`), and the
//! orientation contract are all CT-405A's, reused verbatim: the exact rational
//! [`Rat`] arithmetic, the [`TubeSpan`] data, the [`FluxCertificate`] shape and
//! the walk-role orientation refusal. This module only changes the arc type.
//!
//! # The rational extension
//!
//! A rational boundary arc is `c(t) = (U(t)/W(t), V(t)/W(t))`, `t in [0, 1]`,
//! with exact rational polynomial numerators `U`, `V` and a certified strictly
//! positive weight `W` (a rational spline span's weight polynomial). With the
//! polynomial `u`-antiderivative `Q` of the flux density `g_p` (Green's theorem,
//! spec §13), the arc's contribution is `integral_0^1 Q(c(t)) v'(t) dt`. On a
//! rational arc this pullback is rational:
//!
//! ```text
//! Q(c(t)) = Q~(t) / W(t)^{d},   v'(t) = (V'W - VW')(t) / W(t)^2,
//! ```
//!
//! so the arc contributes `integral_0^1 N(t) W(t)^{-k} dt` with
//! `N = Q~ (V'W - VW')` and `k = d + 2`. This is exactly the reciprocal-power
//! form the landed FHC-G1 kernel (Theorem 5.2 / Theorem D) reduces.
//!
//! # Composition with FHC-G1 (pre-made judgement 1)
//!
//! The reciprocal-power reduction is FHC-G1's and is not re-derived here. The
//! module consumes its certificate structure:
//!
//! * the CERTIFIED WEIGHT HULL `0 < w_lo <= W <= w_hi` (the Bernstein hull);
//! * the POSITIVITY ADMISSION: a hull with `w_lo <= 0` has a zero/pole of the
//!   rational integrand on the face, and refuses
//!   [`RationalRefusal::RationalPoleInsideFace`] (pre-made judgement 2) — never
//!   a principal value;
//! * the RECIPROCAL-POWER REDUCTION `W^{-k} = w0^{-k} (1 + e)^{-k}` with
//!   `w0 = (w_lo+w_hi)/2`, `e = W/w0 - 1`, truncated at order `r` to an EXACT
//!   rational polynomial `Q_r` with the certified geometric tail `eps_r`
//!   (`bd_bridge::reciprocal_power_integral`, `truck-evidence`'s Theorem D).
//!
//! Two regimes follow from that certificate:
//!
//! 1. **Finite (exact) reduction.** When `W` is affine, `t -> s = W(t)` turns
//!    `integral N W^{-k} dt` into a reciprocal-power sum
//!    `sum_j n_j s^{j-k+1} / (j-k+1)` (plus the simple-pole log term
//!    `n_{k-1} ln s`). When the log coefficient vanishes the antiderivative is
//!    a FINITE reciprocal-power sum and the value is exact rational; the tail is
//!    exactly zero. This is the exact channel of pre-made judgement 3.
//! 2. **Certified truncation.** Otherwise the FHC-G1 geometric-series
//!    polynomialization `Q_r` is integrated exactly (`integral N Q_r` is a
//!    rational number) and the certified tail `||N||inf * eps_r` is carried in
//!    the nonnegative correction channel beside the tube correction. The true
//!    flux then lies in `[exact - correction, exact + correction]` (RI1).
//!
//! The certified value is always exact rational arithmetic (pre-made judgement
//! 3); floating point appears only in the outward-rounded envelope, exactly as
//! CT-405A.
//!
//! # Module registration
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this Wave-4 leaf; the packet's `write_allow` covers only this module
//! and its suite, so no module-registration edit is made (the CT-202 / CT-400 /
//! CT-404 / CT-405A precedent). The suite compiles `contract.rs`, `flux_poly.rs`
//! and this file directly with `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::contract::{next_down, next_up};
use crate::atlas::flux_poly::{
    FluxCertificate, FluxRefusal, PolyIntegrand, PolyTerm, Rat, TubeSpan, antiderivative,
};
use crate::atlas::refusal::AtlasRefusal;

/// The highest FHC-G1 truncation order the certified path searches before it
/// accepts the tail it has. A dimensionless order (H-3), never a length.
const FHC_MAX_ORDER: usize = 48;

/// The FHC-G1 per-span absolute uniform tail budget: the search stops at the
/// first order whose certified geometric tail meets it.
fn fhc_tail_target() -> Rat {
    Rat::new(1, 1i128 << 30)
}

// ---------------------------------------------------------------------------
// Refusals.
// ---------------------------------------------------------------------------

/// Why a resolved rational face's flux could not be certified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RationalRefusal {
    /// The boundary walk's exact signed area contradicts its orientation role:
    /// a face with inconsistent orientation. Never a sign guess (inherited
    /// unchanged from CT-405A).
    ContourOrientationUncertified,
    /// The rational integrand has a pole INSIDE the face (the certified weight
    /// hull is not strictly positive, or the reciprocal-power reduction's
    /// simple-pole residue does not vanish). A pole is a topology event the
    /// arrangement (CT-404 junctions) should have isolated; its appearance here
    /// means upstream missed it, and the honest answer is refusal, not
    /// principal-value guessing.
    RationalPoleInsideFace,
    /// The face is malformed (empty, non-closed, non-rational, or a bad
    /// selector) or a non-orientation obligation failed.
    ResolvedFluxUncertified,
    /// The exact rational arithmetic overflowed its `i128` envelope.
    ArithmeticOverflow,
}

impl RationalRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            RationalRefusal::ContourOrientationUncertified => "contour_orientation_uncertified",
            RationalRefusal::RationalPoleInsideFace => "rational_pole_inside_face",
            RationalRefusal::ResolvedFluxUncertified => "resolved_flux_uncertified",
            RationalRefusal::ArithmeticOverflow => "arithmetic_overflow",
        }
    }

    /// The frozen atlas refusal this cause maps to. The pole refusal is a
    /// resolved-flux certification failure at the atlas boundary (there is no
    /// dedicated atlas variant; the cause is carried by this typed enum).
    pub fn atlas_refusal(self) -> AtlasRefusal {
        AtlasRefusal::ResolvedFluxUncertified
    }

    /// Binding note 2 (TOPO-LOCAL-M12 / theory addendum): the logically exact
    /// name of the positive-weight admission failure. The certified Bernstein
    /// hull supports only pole-NON-EXCLUSION (`w_lo <= 0`), never existence of
    /// an actual zero, so the honest assertion is "positivity uncertified".
    /// This is a sanctioned ALIAS of [`RationalRefusal::RationalPoleInsideFace`]:
    /// the discriminant, its machine slug `rational_pole_inside_face`, and the
    /// atlas refusal are unchanged.
    #[allow(non_upper_case_globals)]
    pub const RationalWeightPositivityUncertified: RationalRefusal =
        RationalRefusal::RationalPoleInsideFace;
}

/// Maps a CT-405A refusal into this module's vocabulary.
fn map_flux_refusal(refusal: FluxRefusal) -> RationalRefusal {
    match refusal {
        FluxRefusal::ContourOrientationUncertified => {
            RationalRefusal::ContourOrientationUncertified
        }
        FluxRefusal::ArithmeticOverflow => RationalRefusal::ArithmeticOverflow,
        FluxRefusal::ResolvedFluxUncertified => RationalRefusal::ResolvedFluxUncertified,
    }
}

// ---------------------------------------------------------------------------
// Input model.
// ---------------------------------------------------------------------------

/// One rational arc of a contour in the parameter plane, parameter `t` in
/// `[0, 1]`.
///
/// `u`, `v` are the exact monomial coefficients of the homogeneous numerators
/// `U(t)`, `V(t)`; `w` those of the weight `W(t)`. The arc is
/// `(U/W, V/W)`, and `W` must be certified strictly positive on `[0, 1]` (the
/// FHC-G1 positivity admission). `tube` is the inherited CT-403b/403c data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatArc {
    /// The monomial coefficients of `U`, lowest power first.
    pub u: Vec<Rat>,
    /// The monomial coefficients of `V`, lowest power first.
    pub v: Vec<Rat>,
    /// The monomial coefficients of `W`, lowest power first.
    pub w: Vec<Rat>,
    /// The certified CT-403b/403c tube data for this span.
    pub tube: TubeSpan,
}

impl RatArc {
    /// The arc's start point `(u(0), v(0)) = (U(0)/W(0), V(0)/W(0))`.
    pub fn start(&self) -> Option<[Rat; 2]> {
        let w0 = self.w.first()?;
        Some([self.u.first()?.div(w0)?, self.v.first()?.div(w0)?])
    }

    /// The arc's end point `(u(1), v(1)) = (U(1)/W(1), V(1)/W(1))`.
    pub fn end(&self) -> Option<[Rat; 2]> {
        let w1 = poly_value_at_one(&self.w)?;
        Some([
            poly_value_at_one(&self.u)?.div(&w1)?,
            poly_value_at_one(&self.v)?.div(&w1)?,
        ])
    }
}

/// A closed rational contour: arcs in boundary-walk order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatContour {
    /// The arcs, in walk order; the last arc's end joins the first's start.
    pub arcs: Vec<RatArc>,
}

/// A resolved rational face: the selector value and the boundary walk.
///
/// `outer` is the counter-clockwise outer walk; `holes` are the clockwise hole
/// walks (mirroring `crate::atlas::arrangement::ArrFace`). `selector` is
/// `s_R` in `{-1, 0, +1}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RatFace {
    /// The certified Boolean selector `s_R` in `{-1, 0, +1}`.
    pub selector: i8,
    /// The counter-clockwise outer contour.
    pub outer: RatContour,
    /// The clockwise hole contours.
    pub holes: Vec<RatContour>,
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

/// Computes the exact resolved-region flux over a rational face, wrapped in
/// the certified nonnegative correction envelope.
///
/// The returned [`FluxCertificate::exact`] is the exact rational Green-contour
/// value (the finite reciprocal-power sum when it exists, otherwise the exact
/// integral of the FHC-G1 truncation `Q_r`);
/// [`FluxCertificate::correction`] carries the FHC-G1 truncation tail plus the
/// inherited CT-403c tube correction, and [`FluxCertificate::envelope`] is the
/// outward-rounded `[exact - correction, exact + correction]`. A weight hull
/// that is not strictly positive refuses
/// [`RationalRefusal::RationalPoleInsideFace`]; a mis-oriented walk refuses
/// [`RationalRefusal::ContourOrientationUncertified`].
pub fn flux_resolved_rational(
    face: &RatFace,
    integrand: &PolyIntegrand,
) -> Result<FluxCertificate, RationalRefusal> {
    if !(-1..=1).contains(&face.selector) {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    validate_contour(&face.outer, OrientationRole::CounterClockwise)?;
    for hole in &face.holes {
        validate_contour(hole, OrientationRole::Clockwise)?;
    }

    // P = the exact u-antiderivative of g_p (CT-405A's Lemma 9.2 form), so the
    // spec's Green reduction is flux = contour_integral P dv.
    let antiderivative = antiderivative(integrand).map_err(map_flux_refusal)?;

    let mut exact = Rat::zero();
    let mut truncation_tail = Rat::zero();
    let (outer_value, outer_tail) = contour_flux(&face.outer, &antiderivative)?;
    exact = exact
        .add(&outer_value)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    truncation_tail = truncation_tail
        .add(&outer_tail)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    for hole in &face.holes {
        let (value, tail) = contour_flux(hole, &antiderivative)?;
        exact = exact
            .add(&value)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        truncation_tail = truncation_tail
            .add(&tail)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }

    let selector = Rat::int(i128::from(face.selector));
    let selector_magnitude = Rat::int(i128::from(face.selector.unsigned_abs()));
    exact = exact
        .mul(&selector)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;

    let mut correction = contour_correction(&face.outer)?;
    for hole in &face.holes {
        correction = correction
            .add(&contour_correction(hole)?)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    correction = correction
        .add(&truncation_tail)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    correction = correction
        .mul(&selector_magnitude)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;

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

/// The certified reciprocal-power integral `integral_0^1 W(t)^{-k} dt` over an
/// exact rational weight polynomial (the FHC-G1 entry surface, exposed for the
/// suite).
///
/// Returns `(value, tail)` with the guarantee that the true integral lies in
/// `[value - tail, value + tail]`. For an affine weight whose reduction is
/// finite (no simple-pole residue) the tail is exactly zero and the value is
/// exact; otherwise the value is the exact integral of the FHC-G1 truncation
/// and the tail is the certified geometric remainder.
pub fn reciprocal_power_integral(
    weight: &[Rat],
    power: usize,
) -> Result<(Rat, Rat), RationalRefusal> {
    reciprocal_integral(&[Rat::one()], weight, power)
}

// ---------------------------------------------------------------------------
// M2 (TOPO-LOCAL-M12): the certified rational face-flux cascade.
//
// `certified_face_flux` is the dispatcher of the theory addendum's normative
// "Complete decision cascade": positivity, numerator sign, coarse integral,
// constant weight, exact-affine (the COEFFICIENT-PATTERN test), then the
// reciprocal-power tail `E_f = mu_f ||A_f||inf eps_r`. Every stage returns an
// ordinary [`FluxCertificate`] that provably contains the true face flux, or a
// named refusal before making an unsupported assertion. The 1D data are the
// restriction of the cell's homogenized numerator `A_f` and weight `W_f` onto
// one oriented face of the parameter box.
// ---------------------------------------------------------------------------

/// The decision-cascade stage that produced a [`FaceFluxCertificate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceFluxStage {
    /// Stage 2: the restricted numerator hull certified the flux sign.
    SignOnly,
    /// Stage 3: the coarse interval `mu_f [a_-,a_+][w_hi^-k, w_lo^-k]`.
    Coarse,
    /// Stage 4: `W_f` constant — exact polynomial integration times `w0^-k`.
    ConstantWeight,
    /// Stage 5: exact-affine `W_f` with a vanishing simple-pole residue.
    ExactAffine,
    /// Stage 6: general positive weight — the certified reciprocal-power tail.
    ReciprocalPower,
}

/// How much resolution the caller needs from the cascade. A stricter precision
/// never returns a weaker stage: `Sign` stops at the numerator-sign corollary,
/// `Coarse` at the coarse rational enclosure, `Full` runs to the exact-affine /
/// reciprocal-power branches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacePrecision {
    /// Stage 1-2 only (the sign-only corollary).
    Sign,
    /// Stage 1-3 (the coarse rational enclosure theorem).
    Coarse,
    /// Stages 1-6.
    Full,
}

/// A face-flux certificate together with the cascade stage that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceFluxCertificate {
    /// The certified flux enclosure (an ordinary [`FluxCertificate`]).
    pub certificate: FluxCertificate,
    /// The cascade stage that returned it.
    pub stage: FaceFluxStage,
}

/// The standard [`FluxCertificate`] from an exact value and a nonnegative
/// correction, outward-rounded at the arithmetic boundary.
fn certificate_from_exact(
    value: &Rat,
    correction: &Rat,
) -> Result<FluxCertificate, RationalRefusal> {
    let exact_lo = value.to_f64_down();
    let exact_hi = value.to_f64_up();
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
        selector: 1,
        exact: value.clone(),
        correction: correction.clone(),
        envelope: [lo, hi],
        width,
        correction_over_width,
    })
}

/// The coarse stage-3 certificate `mu_f [a_-,a_+][w_hi^-k, w_lo^-k]` as an
/// ordinary [`FluxCertificate`].
fn coarse_certificate(
    a_lo: &Rat,
    a_hi: &Rat,
    w_lo: &Rat,
    w_hi: &Rat,
    power: usize,
    measure: &Rat,
) -> Result<FluxCertificate, RationalRefusal> {
    let w_hi_inverse = Rat::one()
        .div(w_hi)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let w_lo_inverse = Rat::one()
        .div(w_lo)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let w_hi_power =
        rat_int_pow(&w_hi_inverse, power as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let w_lo_power =
        rat_int_pow(&w_lo_inverse, power as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let corners = [
        a_lo.mul(&w_hi_power),
        a_lo.mul(&w_lo_power),
        a_hi.mul(&w_hi_power),
        a_hi.mul(&w_lo_power),
    ];
    let mut low = corners[0]
        .clone()
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let mut high = low.clone();
    for corner in corners.into_iter().skip(1) {
        let value = corner.ok_or(RationalRefusal::ArithmeticOverflow)?;
        if value < low {
            low = value.clone();
        }
        if value > high {
            high = value;
        }
    }
    let lo = low
        .mul(measure)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let hi = high
        .mul(measure)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let sum = lo.add(&hi).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let exact = sum
        .div(&Rat::int(2))
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let correction = hi
        .sub(&lo)
        .ok_or(RationalRefusal::ArithmeticOverflow)?
        .div(&Rat::int(2))
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    certificate_from_exact(&exact, &correction)
}

/// The exact monomial-to-Bernstein conversion of a coefficient list (degree
/// `n = coeffs.len()-1`), `b_i = sum_{j<=i} c_j C(i,j)/C(n,j)`.
pub fn bernstein_from_monomial(coeffs: &[Rat]) -> Result<Vec<Rat>, RationalRefusal> {
    if coeffs.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let degree = coeffs.len() - 1;
    let mut out = Vec::with_capacity(degree + 1);
    for i in 0..=degree {
        let mut bernstein = Rat::zero();
        for (j, coeff) in coeffs.iter().enumerate().take(i + 1) {
            if coeff.is_zero() {
                continue;
            }
            let num = binom(i as u64, j as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
            let den = binom(degree as u64, j as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
            let ratio = Rat::new(num, den);
            bernstein = bernstein
                .add(
                    &coeff
                        .mul(&ratio)
                        .ok_or(RationalRefusal::ArithmeticOverflow)?,
                )
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
        }
        out.push(bernstein);
    }
    Ok(out)
}

/// The exact coefficient-pattern test for an affine univariate Bernstein
/// polynomial over `[0,1]`: recover `L(t) = a0 + a1 t` from its endpoints and
/// verify every coefficient exactly (one pass). Degree elevation is therefore
/// not fooled — a bilinear net's elevated image is not affine. Returns `None`
/// when the net is not exactly affine.
pub fn affine_bernstein_1d(coeffs: &[Rat]) -> Option<[Rat; 2]> {
    if coeffs.is_empty() {
        return None;
    }
    let degree = coeffs.len() - 1;
    let a0 = coeffs.first()?.clone();
    let a1 = coeffs.last()?.sub(&a0)?;
    if degree == 0 {
        return Some([a0, Rat::zero()]);
    }
    let denom = Rat::int(degree as i128);
    for (i, coeff) in coeffs.iter().enumerate() {
        let predicted = a0.add(&a1.mul(&Rat::int(i as i128))?.div(&denom)?)?;
        if predicted != *coeff {
            return None;
        }
    }
    Some([a0, a1])
}

/// The exact coefficient-pattern test for an affine bivariate Bernstein net
/// over `[0,1]^2` (row-major `rows x cols`), `L(u,v) = a0 + a1 u + a2 v`.
/// The pure-second-difference test is WRONG here: `W(u,v) = uv` has
/// `Delta^2_u = Delta^2_v = 0` while bilinear (theory addendum, "Correct
/// exact-affine detection"); the coefficient scan below rejects it exactly.
pub fn affine_bernstein_2d(net: &[Rat], rows: usize, cols: usize) -> Option<[Rat; 3]> {
    if rows == 0 || cols == 0 || net.len() != rows * cols {
        return None;
    }
    let at = |i: usize, j: usize| net[i * cols + j].clone();
    let a0 = at(0, 0);
    let a1 = if rows > 1 {
        at(rows - 1, 0).sub(&a0)?
    } else {
        Rat::zero()
    };
    let a2 = if cols > 1 {
        at(0, cols - 1).sub(&a0)?
    } else {
        Rat::zero()
    };
    let du = if rows > 1 {
        Rat::int((rows - 1) as i128)
    } else {
        Rat::one()
    };
    let dv = if cols > 1 {
        Rat::int((cols - 1) as i128)
    } else {
        Rat::one()
    };
    for i in 0..rows {
        for j in 0..cols {
            let mut predicted = a0.clone();
            if !a1.is_zero() {
                predicted = predicted.add(&a1.mul(&Rat::int(i as i128))?.div(&du)?)?;
            }
            if !a2.is_zero() {
                predicted = predicted.add(&a2.mul(&Rat::int(j as i128))?.div(&dv)?)?;
            }
            if predicted != at(i, j) {
                return None;
            }
        }
    }
    Some([a0, a1, a2])
}

/// The six-stage certified face-flux cascade (theory addendum, "Complete
/// decision cascade").
///
/// `numerator` and `weight` are the exact monomial coefficients of the
/// restricted face numerator `A_f` and weight `W_f` (lowest power first);
/// `power` is `k = d + 2`; `measure` is `mu_f > 0`; `precision` selects the
/// stopping stage. The returned certificate contains the true oriented face
/// flux `Phi_f = integral_0^1 A_f W_f^{-k} dt` scaled by `mu_f`. A weight whose
/// Bernstein hull is not strictly positive refuses
/// [`RationalRefusal::RationalWeightPositivityUncertified`] (the alias of the
/// landed pole refusal) before the reciprocal is formed.
pub fn certified_face_flux(
    numerator: &[Rat],
    weight: &[Rat],
    power: usize,
    measure: &Rat,
    precision: FacePrecision,
) -> Result<FaceFluxCertificate, RationalRefusal> {
    if numerator.is_empty() || weight.is_empty() || power == 0 || !measure.is_positive() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    // Stage 1: positivity admission.
    let (w_lo, w_hi) = bernstein_hull(weight)?;
    if !w_lo.is_positive() {
        return Err(RationalRefusal::RationalWeightPositivityUncertified);
    }
    // Stage 2: numerator sign via the Bernstein hull.
    let (a_lo, a_hi) = bernstein_hull(numerator)?;
    let sign_resolved = a_lo.is_positive() || a_hi.is_negative();
    if precision == FacePrecision::Sign {
        if !sign_resolved {
            return Err(RationalRefusal::ResolvedFluxUncertified);
        }
        let certificate = coarse_certificate(&a_lo, &a_hi, &w_lo, &w_hi, power, measure)?;
        return Ok(FaceFluxCertificate {
            certificate,
            stage: FaceFluxStage::SignOnly,
        });
    }
    // Stage 3: coarse integral.
    let coarse = coarse_certificate(&a_lo, &a_hi, &w_lo, &w_hi, power, measure)?;
    if precision == FacePrecision::Coarse {
        return Ok(FaceFluxCertificate {
            certificate: coarse,
            stage: FaceFluxStage::Coarse,
        });
    }
    // Stage 4: constant weight.
    if weight.len() == 1 {
        let (value, tail) = constant_reciprocal_integral(numerator, &weight[0], power)?;
        let value = value
            .mul(measure)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let tail = tail
            .mul(measure)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        return Ok(FaceFluxCertificate {
            certificate: certificate_from_exact(&value, &tail)?,
            stage: FaceFluxStage::ConstantWeight,
        });
    }
    // Stage 5: exact affine (the coefficient-pattern test).
    let bernstein = bernstein_from_monomial(weight)?;
    if let Some([w0, w1]) = affine_bernstein_1d(&bernstein) {
        if !w1.is_zero() {
            if let Some(exact) = affine_reciprocal_exact(numerator, &w0, &w1, power)? {
                let value = exact
                    .mul(measure)
                    .ok_or(RationalRefusal::ArithmeticOverflow)?;
                return Ok(FaceFluxCertificate {
                    certificate: certificate_from_exact(&value, &Rat::zero())?,
                    stage: FaceFluxStage::ExactAffine,
                });
            }
        }
    }
    // Stage 6: general positive weight — the certified reciprocal-power tail.
    // If the exact reciprocal reduction leaves the fixed-width rational lattice
    // (a dense non-affine weight at high truncation order), the cascade degrades
    // GRACEFULLY to the always-valid coarse certificate rather than losing the
    // cell.
    let (value, tail) = match reciprocal_integral(numerator, weight, power) {
        Ok(outcome) => outcome,
        Err(RationalRefusal::ArithmeticOverflow) => {
            return Ok(FaceFluxCertificate {
                certificate: coarse,
                stage: FaceFluxStage::Coarse,
            });
        }
        Err(other) => return Err(other),
    };
    let value = value
        .mul(measure)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let tail = tail
        .mul(measure)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    Ok(FaceFluxCertificate {
        certificate: certificate_from_exact(&value, &tail)?,
        stage: FaceFluxStage::ReciprocalPower,
    })
}

// ---------------------------------------------------------------------------
// A4 Stage 1: the exact Bernstein antiderivative (Theorem 15) and the
// certified tube fallback (Theorem 18). A4 Stage 2: the exact contact-arc line
// integral (Theorem 16) and the canonical envelope summation (Theorem 23E).
//
// The bivariate Bernstein net is row-major `rows x cols`, `rho(u,v) =
// sum_{i,j} net[i*cols+j] B_i^{rows-1}(u) B_j^{cols-1}(v)`. Every value is an
// exact rational, so the antiderivative identity is an exact oracle rather
// than an approximation.
// ---------------------------------------------------------------------------

/// The exact Bernstein basis `B_0^n(t), ..., B_n^n(t)` at an exact rational `t`.
fn bernstein_basis(degree: usize, t: &Rat) -> Result<Vec<Rat>, RationalRefusal> {
    let one_minus = Rat::one()
        .sub(t)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let mut basis = Vec::with_capacity(degree + 1);
    for i in 0..=degree {
        let binomial = binom(degree as u64, i as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let t_power = rat_int_pow(t, i as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let complement = rat_int_pow(&one_minus, (degree - i) as u64)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let value = Rat::int(binomial)
            .mul(&t_power)
            .and_then(|scaled| scaled.mul(&complement))
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        basis.push(value);
    }
    Ok(basis)
}

/// Validates a row-major `rows x cols` bivariate Bernstein net's shape.
fn check_net_shape(net: &[Rat], rows: usize, cols: usize) -> Result<(), RationalRefusal> {
    if rows == 0 || cols == 0 || net.len() != rows * cols {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    Ok(())
}

/// Evaluates a bivariate Bernstein net at an exact rational point.
pub fn bernstein_net_eval(
    net: &[Rat],
    rows: usize,
    cols: usize,
    u: &Rat,
    v: &Rat,
) -> Result<Rat, RationalRefusal> {
    check_net_shape(net, rows, cols)?;
    let bu = bernstein_basis(rows - 1, u)?;
    let bv = bernstein_basis(cols - 1, v)?;
    let mut total = Rat::zero();
    for i in 0..rows {
        for j in 0..cols {
            let weight = bu[i]
                .mul(&bv[j])
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
            let term = net[i * cols + j]
                .mul(&weight)
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
            total = total
                .add(&term)
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
        }
    }
    Ok(total)
}

/// Theorem 15: the exact `u`-antiderivative `H` of a bivariate Bernstein net
/// `rho`, normalized to `H(0, v) = 0`.
///
/// With `n = rows - 1` and `h_0j = 0`, the cumulative recurrence
/// `h_{i+1,j} = h_ij + b_ij/(n+1)` produces the degree-`n+1` net
/// `H(u,v) = sum_{i,j} h_ij B_i^{n+1}(u) B_j^r(v)`, for which `dH/du = rho`
/// exactly. The construction is a single cumulative sum per column and
/// introduces no approximation beyond the exact rational arithmetic.
pub fn bernstein_antiderivative_u(
    net: &[Rat],
    rows: usize,
    cols: usize,
) -> Result<Vec<Rat>, RationalRefusal> {
    check_net_shape(net, rows, cols)?;
    let inverse_degree = Rat::new(1, rows as i128); // 1 / (n + 1)
    let mut antiderivative = vec![Rat::zero(); (rows + 1) * cols];
    for i in 0..rows {
        for j in 0..cols {
            let increment = net[i * cols + j]
                .mul(&inverse_degree)
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
            antiderivative[(i + 1) * cols + j] = antiderivative[i * cols + j]
                .add(&increment)
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
        }
    }
    Ok(antiderivative)
}

/// The exact `u`-derivative of a bivariate Bernstein net:
/// `d_i = n (b_{i+1} - b_i)` on the degree-`n-1` net. The degree-zero net has
/// an identically-zero derivative.
pub fn bernstein_net_derivative_u(
    net: &[Rat],
    rows: usize,
    cols: usize,
) -> Result<Vec<Rat>, RationalRefusal> {
    check_net_shape(net, rows, cols)?;
    if rows == 1 {
        return Ok(vec![Rat::zero(); cols]);
    }
    let degree = Rat::int((rows - 1) as i128);
    let mut derivative = vec![Rat::zero(); (rows - 1) * cols];
    for i in 0..(rows - 1) {
        for j in 0..cols {
            let difference = net[(i + 1) * cols + j]
                .sub(&net[i * cols + j])
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
            derivative[i * cols + j] = difference
                .mul(&degree)
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
        }
    }
    Ok(derivative)
}

/// The certified sup bound `M = max |b_ij|` of a Bernstein net over `[0,1]^2`
/// (the Bernstein convex-hull property: `|rho| <= max |coefficient|`).
pub fn bernstein_net_sup_abs(net: &[Rat]) -> Result<Rat, RationalRefusal> {
    let mut bound: Option<Rat> = None;
    for coeff in net {
        let magnitude = coeff.abs();
        bound = Some(match bound {
            Some(current) if current >= magnitude => current,
            _ => magnitude,
        });
    }
    bound.ok_or(RationalRefusal::ResolvedFluxUncertified)
}

/// The exact integral of a bivariate Bernstein net over the unit square,
/// `(1/((n+1)(r+1))) sum_{i,j} b_ij`.
pub fn bernstein_net_integral_unit(
    net: &[Rat],
    rows: usize,
    cols: usize,
) -> Result<Rat, RationalRefusal> {
    check_net_shape(net, rows, cols)?;
    let mut total = Rat::zero();
    for coeff in net {
        total = total
            .add(coeff)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    let count = Rat::int((rows * cols) as i128);
    total.div(&count).ok_or(RationalRefusal::ArithmeticOverflow)
}

/// Theorem 18: the certified tube flux envelope `[-M area, +M area]` from a
/// density bound `M >= sup |rho|` over a parameter enclosure of area `area`.
///
/// For every measurable subset `S` of the tube, `|integral_S rho| <= M area`,
/// so the exact contribution of an unresolved tube lies in the returned
/// outward interval.
pub fn tube_flux_envelope(m: &Rat, area: &Rat) -> Result<[Rat; 2], RationalRefusal> {
    if m.is_negative() || area.is_negative() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let bound = m.mul(area).ok_or(RationalRefusal::ArithmeticOverflow)?;
    Ok([bound.neg(), bound])
}

/// Theorem 16: the exact contact-arc flux contribution
/// `I_gamma = integral_0^1 H(u(tau), v(tau)) v'(tau) dtau` for a synthetic
/// graph arc `tau -> (u(tau), v(tau))` given by monomial coefficients.
///
/// `antiderivative` is the exact monomial `u`-primitive `H` of the flux density
/// (for example [`crate::atlas::flux_poly::antiderivative`] on a polynomial
/// integrand). The pullback and its integral are exact rational arithmetic.
pub fn contact_arc_line_integral(
    antiderivative: &[PolyTerm],
    u_coeffs: &[Rat],
    v_coeffs: &[Rat],
) -> Result<Rat, RationalRefusal> {
    if u_coeffs.is_empty() || v_coeffs.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let mut q_tilde = pzero();
    for term in antiderivative {
        let u_power =
            ppow(u_coeffs, term.u_pow as usize).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let v_power =
            ppow(v_coeffs, term.v_pow as usize).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let product = pmul(&u_power, &v_power).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let product = pscale(&product, &term.coeff).ok_or(RationalRefusal::ArithmeticOverflow)?;
        q_tilde = padd(&q_tilde, &product).ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    let v_derivative = pderiv(v_coeffs).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let integrand = pmul(&q_tilde, &v_derivative).ok_or(RationalRefusal::ArithmeticOverflow)?;
    pintegral_01(&integrand).ok_or(RationalRefusal::ArithmeticOverflow)
}

/// Theorem 23E: the canonical summation of resolved exact contributions and
/// unresolved outward envelopes. The result is the exact outward interval
/// containing the true contribution of the assembled partition.
pub fn canonical_envelope_sum(
    resolved: &[Rat],
    tubes: &[[Rat; 2]],
) -> Result<[Rat; 2], RationalRefusal> {
    let mut lo = Rat::zero();
    let mut hi = Rat::zero();
    for value in resolved {
        lo = lo.add(value).ok_or(RationalRefusal::ArithmeticOverflow)?;
        hi = hi.add(value).ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    for tube in tubes {
        lo = lo
            .add(&tube[0])
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        hi = hi
            .add(&tube[1])
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    Ok([lo, hi])
}

// ---------------------------------------------------------------------------
// TOPO-ATLAS-A4W: production wiring of the landed A4 primitives.
//
// A4 shipped the exact primitives (Theorem 16 contact-arc line integral,
// Theorem 18 tube envelope, Theorem 23E canonical sum) as code the archive
// suite read but the resolved-flux path did not. A4W wires them into one
// production assembly:
//
//   * a contact region whose boundary is covered by certified graph arcs
//     integrates each stitched arc by `contact_arc_line_integral` and assembles
//     the region by `assemble_contact_flux` (Theorems 16 / 23E);
//   * an unresolved arc keeps its certified tube envelope (`tube_flux_envelope`,
//     Theorem 18);
//   * the absolute budget `sum_i w_i <= eps |V|` refuses typed through
//     `BudgetRefusal` when the certificate floors cannot meet it (Theorem F.2);
//     a refusal asserts nothing geometric;
//   * the pre-continuation gate predicts segment width a priori from `SegBound`
//     (Theorems B.2 / B.4) computed once on a fixed reference box, and the
//     exact B.3 normal-form certifier reports the single-C `pi/4` limit.
//
// The aggregation (`canonical_envelope_sum`, `merge_partial_envelopes`)
// accumulates the lower and upper endpoints EXACTLY as rationals and rounds
// once, so it is bitwise independent of insertion order and of the number of
// partial sums (Theorem E.2).
// ---------------------------------------------------------------------------

/// A graph arc `tau -> (u(tau), v(tau))` in the admission patch's parameter
/// plane, with exact monomial coefficients (lowest power first). This is the
/// production shape of a certified A3 graph segment projected into `(u, v)`;
/// its contribution is Theorem 16's exact line integral.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphArc {
    /// The monomial coefficients of `u(tau)`.
    pub u: Vec<Rat>,
    /// The monomial coefficients of `v(tau)`.
    pub v: Vec<Rat>,
}

impl GraphArc {
    /// An exact graph arc from coefficient lists.
    pub fn new(u: Vec<Rat>, v: Vec<Rat>) -> GraphArc {
        GraphArc { u, v }
    }
}

/// Theorem 16 production assembly: the exact sum of
/// [`contact_arc_line_integral`] over a stitched chain of graph arcs. When the
/// whole boundary is covered by certified arcs this replaces cell-wise contact
/// refinement with one-dimensional exact integration.
pub fn stitched_arc_flux(
    antiderivative: &[PolyTerm],
    arcs: &[GraphArc],
) -> Result<Rat, RationalRefusal> {
    let mut total = Rat::zero();
    for arc in arcs {
        let value = contact_arc_line_integral(antiderivative, &arc.u, &arc.v)?;
        total = total
            .add(&value)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    Ok(total)
}

/// Theorem 23E production wiring: assembles a resolved contact region from its
/// exact stitched-arc line integrals and its unresolved certified tube
/// envelopes, returning the exact outward interval of the partition.
pub fn assemble_contact_flux(
    antiderivative: &[PolyTerm],
    resolved_arcs: &[GraphArc],
    unresolved_tube_envelopes: &[[Rat; 2]],
) -> Result<[Rat; 2], RationalRefusal> {
    let mut resolved = Vec::with_capacity(resolved_arcs.len());
    for arc in resolved_arcs {
        resolved.push(contact_arc_line_integral(antiderivative, &arc.u, &arc.v)?);
    }
    canonical_envelope_sum(&resolved, unresolved_tube_envelopes)
}

/// Theorem E.2 production merge: the exact accumulation of already-exact
/// partial endpoint pairs, one pair per chunk / thread. No per-step directed
/// rounding happens here; the caller rounds the exact endpoint pair once.
pub fn merge_partial_envelopes(parts: &[[Rat; 2]]) -> Result<[Rat; 2], RationalRefusal> {
    let mut lo = Rat::zero();
    let mut hi = Rat::zero();
    for part in parts {
        lo = lo
            .add(&part[0])
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        hi = hi
            .add(&part[1])
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    Ok([lo, hi])
}

/// One arc's certified width floor pair (Theorem F.0): `lower` is the
/// information-theoretic floor `f_i^low`, `upper` the achievable floor `f_i`,
/// and `width` the current enclosure width `w_i`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArcFloor {
    /// The information-theoretic floor `f_i^low` (Theorem F.0(b)).
    pub lower: Rat,
    /// The achievable floor `f_i = sup|rho| * area` (Theorem F.0(a)).
    pub upper: Rat,
    /// The current certified enclosure width `w_i`.
    pub width: Rat,
}

/// Theorem F.2 typed budget refusal. It records the requested budget and the
/// certified per-arc floors only; it asserts nothing about the flux value, the
/// geometry, or the impossibility of a tighter certificate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetRefusal {
    /// The requested absolute budget `B`.
    pub requested: Rat,
    /// The summed information-theoretic floors `sum_i f_i^low`.
    pub sum_floor_low: Rat,
    /// The summed achievable floors `sum_i f_i`.
    pub sum_floor_high: Rat,
    /// The per-arc floors that produced the refusal.
    pub per_arc: Vec<ArcFloor>,
}

impl BudgetRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        "budget_refusal"
    }

    /// The refusal asserts nothing geometric (Theorem F.2).
    pub fn asserts_geometry(&self) -> bool {
        false
    }
}

/// Theorem F.2: the certificate-only budget test. When the requested absolute
/// budget is strictly below the summed information-theoretic floors
/// `sum_i f_i^low`, no certificate-only discipline can meet it, so the typed
/// [`BudgetRefusal`] is returned. Otherwise the certified floor interval
/// `[sum f_i^low, sum f_i]`, which the pipeline can achieve within the budget
/// (Theorems F.1 / F.3), is returned.
pub fn allocate_budget(floors: &[ArcFloor], budget: &Rat) -> Result<[Rat; 2], BudgetRefusal> {
    let mut sum_low = Rat::zero();
    let mut sum_high = Rat::zero();
    let mut overflowed = false;
    for floor in floors {
        match (sum_low.add(&floor.lower), sum_high.add(&floor.upper)) {
            (Some(lo), Some(hi)) => {
                sum_low = lo;
                sum_high = hi;
            }
            _ => {
                overflowed = true;
                break;
            }
        }
    }
    if overflowed || budget < &sum_low {
        return Err(BudgetRefusal {
            requested: budget.clone(),
            sum_floor_low: sum_low,
            sum_floor_high: sum_high,
            per_arc: floors.to_vec(),
        });
    }
    Ok([sum_low, sum_high])
}

/// The certified rational lower and upper bounds on `pi/4` used by the exact
/// B.3 normal-form test (`15707963/20000000 < pi/4 < 7853982/10000000`).
fn pi_over_four_bounds() -> (Rat, Rat) {
    (
        Rat::new(15_707_963, 20_000_000),
        Rat::new(7_853_982, 10_000_000),
    )
}

/// Theorem B.3 (remark iii): for the normal form `F(x, tau) = R_z(tau) x - c`
/// with `C = I` and a symmetric segment of half-width `w`, a single-C Krawczyk
/// inclusion exists exactly for `w < pi/4`. The predicate reports `Some(true)`
/// below the certified lower bound on `pi/4`, `Some(false)` above the upper
/// bound, and `None` in the undecided band.
pub fn rotation_single_c_admits(w: &Rat) -> Option<bool> {
    let (low, high) = pi_over_four_bounds();
    if w < &low {
        Some(true)
    } else if w > &high {
        Some(false)
    } else {
        None
    }
}

/// The a priori segment-width gate inputs (Theorems B.2 / B.4). Every field is
/// a certified outward enclosure computed ONCE on a fixed reference box `X_0`,
/// so the gate is a genuine predictor, not a circular function of the candidate
/// segment. `beta_0` and `phi_0` are the floating-point carries the problem
/// statement omits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegBound {
    /// `kappa = ||C||_inf` (rounded up).
    pub kappa: Rat,
    /// `beta_0 = ||I - C D_xF(y, tau_0)||_inf` (rounded up).
    pub beta_0: Rat,
    /// `phi_0 = ||[F](y, tau_0)||_inf` (rounded up).
    pub phi_0: Rat,
    /// `g = ||[F_tau](y, T_0)||_inf` (rounded up).
    pub g: Rat,
    /// The tensor norm `L_xx` of `[D^2_xF]` over `X_0`.
    pub l_xx: Rat,
    /// The tensor norm `L_x_tau` of `[D_x_tauF]` over `X_0`.
    pub l_x_tau: Rat,
    /// `rho_max = min_i rad(Y_0)_i`, the largest admissible cube radius.
    pub rho_max: Rat,
    /// The segment half-width floor below which the gate refuses.
    pub w_min: Rat,
}

/// The accepted segment: the width `w` and the certified radius `rho`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegBoundAccept {
    /// The certified segment half-width.
    pub w: Rat,
    /// The certified cube radius `rho = 2 kappa (phi_0 + g w)`.
    pub rho: Rat,
}

/// The a priori gate verdict (Theorem B.4). `Accept` still runs the Krawczyk
/// check; `Refuse` is the typed alternative and is never a geometric assertion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SegBoundVerdict {
    /// The predictor closed; the caller runs the Krawczyk check.
    Accept(SegBoundAccept),
    /// The predictor refused at the `w_min` floor.
    Refuse,
}

impl SegBound {
    /// The B.4 gate loop: halve the target half-width until either the
    /// predictor conditions close or the `w_min` floor is crossed. The returned
    /// `w` is the first (widest) accepted half-width.
    pub fn predict(&self, w_init: &Rat) -> SegBoundVerdict {
        if !self.rho_max.is_positive() || !self.w_min.is_positive() {
            return SegBoundVerdict::Refuse;
        }
        let half = Rat::new(1, 2);
        let mut w = w_init.clone();
        loop {
            if let Some(verdict) = self.step(&w, &half) {
                return verdict;
            }
            if w < self.w_min {
                return SegBoundVerdict::Refuse;
            }
            match w.mul(&half) {
                Some(next) => w = next,
                None => return SegBoundVerdict::Refuse,
            }
        }
    }

    /// One B.4 iteration: `Some(Accept)` when both predictor conditions hold at
    /// `w`, `None` otherwise.
    fn step(&self, w: &Rat, half: &Rat) -> Option<SegBoundVerdict> {
        let gw = self.g.mul(w)?;
        let phi = self.phi_0.add(&gw)?;
        let rho = self.kappa.mul(&phi)?.mul(&Rat::int(2))?;
        let lxx_rho = self.l_xx.mul(&rho)?;
        let lxt_w = self.l_x_tau.mul(w)?;
        let contraction = self.beta_0.add(&self.kappa.mul(&lxx_rho.add(&lxt_w)?)?)?;
        if rho <= self.rho_max && contraction < *half {
            Some(SegBoundVerdict::Accept(SegBoundAccept {
                w: w.clone(),
                rho,
            }))
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Contour validation and orientation.
// ---------------------------------------------------------------------------

/// Validates the FHC-G1 positivity admission, closure, and the exact
/// signed-area orientation role.
fn validate_contour(contour: &RatContour, role: OrientationRole) -> Result<(), RationalRefusal> {
    if contour.arcs.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    for arc in &contour.arcs {
        let (w_lo, _w_hi) = certified_weight_hull(arc)?;
        if !w_lo.is_positive() {
            return Err(RationalRefusal::RationalPoleInsideFace);
        }
    }
    if !contour_is_closed(contour) {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let (area, tail) = contour_signed_area(contour)?;
    let certified = match role {
        OrientationRole::CounterClockwise => area
            .sub(&tail)
            .ok_or(RationalRefusal::ArithmeticOverflow)?
            .is_positive(),
        OrientationRole::Clockwise => area
            .add(&tail)
            .ok_or(RationalRefusal::ArithmeticOverflow)?
            .is_negative(),
    };
    if !certified {
        return Err(RationalRefusal::ContourOrientationUncertified);
    }
    Ok(())
}

/// Whether every arc's end joins the next arc's start, cyclically.
fn contour_is_closed(contour: &RatContour) -> bool {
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

/// The exact signed area `(1/2) contour_integral (u dv - v du)` of a rational
/// contour, with the FHC-G1 truncation tail of that integral.
fn contour_signed_area(contour: &RatContour) -> Result<(Rat, Rat), RationalRefusal> {
    let mut value = Rat::zero();
    let mut tail = Rat::zero();
    for arc in &contour.arcs {
        // u dv - v du = (U V' - V U') / W^2 dt on a rational arc.
        let numerator = psub(
            &pmul(&arc.u, &d(&arc.v)?).ok_or(RationalRefusal::ArithmeticOverflow)?,
            &pmul(&d(&arc.u)?, &arc.v).ok_or(RationalRefusal::ArithmeticOverflow)?,
        )
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let (arc_value, arc_tail) = reciprocal_integral(&numerator, &arc.w, 2)?;
        value = value
            .add(&arc_value)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        tail = tail
            .add(&arc_tail)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    let two = Rat::int(2);
    Ok((
        value.div(&two).ok_or(RationalRefusal::ArithmeticOverflow)?,
        tail.div(&two).ok_or(RationalRefusal::ArithmeticOverflow)?,
    ))
}

// ---------------------------------------------------------------------------
// The exact Green line integral.
// ---------------------------------------------------------------------------

/// The exact `contour_integral Q dv` over one rational contour, in walk order,
/// with the accumulated FHC-G1 truncation tail.
fn contour_flux(
    contour: &RatContour,
    antiderivative: &[PolyTerm],
) -> Result<(Rat, Rat), RationalRefusal> {
    let mut value = Rat::zero();
    let mut tail = Rat::zero();
    for arc in &contour.arcs {
        let pullback = pullback(arc, antiderivative)?;
        if pullback.numerator.iter().all(Rat::is_zero) {
            continue;
        }
        let (arc_value, arc_tail) =
            reciprocal_integral(&pullback.numerator, &arc.w, pullback.power)?;
        value = value
            .add(&arc_value)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        tail = tail
            .add(&arc_tail)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    Ok((value, tail))
}

/// The pulled-back arc integrand `N(t) W(t)^{-power}`.
struct Pullback {
    numerator: Vec<Rat>,
    power: usize,
}

/// Pulls the bivariate antiderivative `Q` back to a rational arc.
///
/// `Q(u, v) = sum q_ab u^a v^b` with `d = max(a+b)`. Over the arc,
/// `Q(c(t)) = Q~(t) / W(t)^d` with `Q~ = sum q_ab U^a V^b W^{d-a-b}`, and
/// `v' = (V'W - VW')/W^2`, so the arc integrand is
/// `N W^{-(d+2)}` with `N = Q~ (V'W - VW')`.
fn pullback(arc: &RatArc, antiderivative: &[PolyTerm]) -> Result<Pullback, RationalRefusal> {
    if arc.u.is_empty() || arc.v.is_empty() || arc.w.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let degree = antiderivative
        .iter()
        .map(|term| term.u_pow.saturating_add(term.v_pow))
        .max()
        .unwrap_or(0);
    let mut q_tilde = pzero();
    for term in antiderivative {
        let u_power =
            ppow(&arc.u, term.u_pow as usize).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let v_power =
            ppow(&arc.v, term.v_pow as usize).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let w_power = degree.saturating_sub(term.u_pow.saturating_add(term.v_pow)) as usize;
        let w_power = ppow(&arc.w, w_power).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let product = pmul(&u_power, &v_power).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let product = pmul(&product, &w_power).ok_or(RationalRefusal::ArithmeticOverflow)?;
        let product = pscale(&product, &term.coeff).ok_or(RationalRefusal::ArithmeticOverflow)?;
        q_tilde = padd(&q_tilde, &product).ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    let derivative = psub(
        &pmul(&d(&arc.v)?, &arc.w).ok_or(RationalRefusal::ArithmeticOverflow)?,
        &pmul(&arc.v, &d(&arc.w)?).ok_or(RationalRefusal::ArithmeticOverflow)?,
    )
    .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let numerator = pmul(&q_tilde, &derivative).ok_or(RationalRefusal::ArithmeticOverflow)?;
    Ok(Pullback {
        numerator,
        power: degree as usize + 2,
    })
}

// ---------------------------------------------------------------------------
// The reciprocal-power reduction (FHC-G1).
// ---------------------------------------------------------------------------

/// The certified weight hull `(w_lo, w_hi)` of an arc's weight polynomial.
fn certified_weight_hull(arc: &RatArc) -> Result<(Rat, Rat), RationalRefusal> {
    bernstein_hull(&arc.w)
}

/// `integral_0^1 N(t) W(t)^{-power} dt` as `(value, tail)`.
///
/// Constant weights integrate exactly. Affine weights take the finite
/// reciprocal-power substitution `s = W(t)`; when the simple-pole residue
/// vanishes the value is exact and the tail is zero. Everything else routes to
/// the FHC-G1 geometric-series polynomialization.
fn reciprocal_integral(
    numerator: &[Rat],
    weight: &[Rat],
    power: usize,
) -> Result<(Rat, Rat), RationalRefusal> {
    if power == 0 || numerator.is_empty() || weight.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    if numerator.iter().all(Rat::is_zero) {
        return Ok((Rat::zero(), Rat::zero()));
    }
    // The FHC-G1 positivity admission: a hull that is not strictly positive has
    // a zero/pole of the rational integrand in the face.
    let (w_lo, _w_hi) = bernstein_hull(weight)?;
    if !w_lo.is_positive() {
        return Err(RationalRefusal::RationalPoleInsideFace);
    }
    if weight.len() == 1 {
        return constant_reciprocal_integral(numerator, &weight[0], power);
    }
    if weight.len() == 2 {
        let w0 = weight[0].clone();
        let w1 = weight[1].clone();
        if w1.is_zero() {
            return constant_reciprocal_integral(numerator, &w0, power);
        }
        if let Some(exact) = affine_reciprocal_exact(numerator, &w0, &w1, power)? {
            return Ok((exact, Rat::zero()));
        }
    }
    fhc_reciprocal_truncation(numerator, weight, power)
}

/// The constant-weight reciprocal integral `(1/c^power) integral N dt`, exact.
fn constant_reciprocal_integral(
    numerator: &[Rat],
    constant: &Rat,
    power: usize,
) -> Result<(Rat, Rat), RationalRefusal> {
    if !constant.is_positive() {
        return Err(RationalRefusal::RationalPoleInsideFace);
    }
    let divisor = rat_int_pow(constant, power as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let value = pintegral_01(numerator)
        .ok_or(RationalRefusal::ArithmeticOverflow)?
        .div(&divisor)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    Ok((value, Rat::zero()))
}

/// The finite affine reciprocal-power sum for `integral_0^1 N(t) W(t)^{-k} dt`
/// with `W(t) = w0 + w1 t`, `w1 != 0`.
///
/// Substituting `s = W(t)` gives `integral N~ (s) s^{-k} ds / w1`; the
/// antiderivative is the reciprocal-power sum
/// `sum_{j != k-1} n~_j s^{j-k+1}/(j-k+1)` plus the log term
/// `n~_{k-1} ln s`. `Ok(None)` signals a nonvanishing log coefficient (the
/// simple-pole residue): the caller falls back to the certified truncation.
fn affine_reciprocal_exact(
    numerator: &[Rat],
    w0: &Rat,
    w1: &Rat,
    power: usize,
) -> Result<Option<Rat>, RationalRefusal> {
    let shift = vec![
        w0.neg()
            .div(w1)
            .ok_or(RationalRefusal::ArithmeticOverflow)?,
        Rat::one()
            .div(w1)
            .ok_or(RationalRefusal::ArithmeticOverflow)?,
    ];
    let mut transformed = pzero();
    for coeff in numerator.iter().rev() {
        let scaled = pmul(&transformed, &shift).ok_or(RationalRefusal::ArithmeticOverflow)?;
        transformed = padd(&scaled, std::slice::from_ref(coeff))
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    let residue_index = power - 1;
    if residue_index < transformed.len() && !transformed[residue_index].is_zero() {
        return Ok(None);
    }
    let s0 = w0.clone();
    let s1 = w0.add(w1).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let mut value = Rat::zero();
    for (index, coeff) in transformed.iter().enumerate() {
        if coeff.is_zero() || index == residue_index {
            continue;
        }
        let exponent = index as i128 - power as i128 + 1;
        let term = coeff
            .mul(&pow_term(&s1, &s0, exponent)?)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        value = value
            .add(&term)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    value = value.div(w1).ok_or(RationalRefusal::ArithmeticOverflow)?;
    Ok(Some(value))
}

/// The FHC-G1 geometric-series polynomialization of `W^{-k}` with its certified
/// tail, integrated against the polynomial numerator `N`.
///
/// `Q_r = w0^{-k} sum_{j<=r} (-1)^j C(j+k-1,k-1) e^j` with `e = W/w0 - 1` and
/// `w0 = (w_lo+w_hi)/2`; the certified tail is
/// `eps_r = w_lo^{-k} - w0^{-k} sum_{j<=r} C(j+k-1,k-1) rho^j` with
/// `rho = (w_hi-w_lo)/(w_hi+w_lo)`. The value `integral N Q_r` is exact; the
/// returned tail is `||N||inf * eps_r`.
fn fhc_reciprocal_truncation(
    numerator: &[Rat],
    weight: &[Rat],
    power: usize,
) -> Result<(Rat, Rat), RationalRefusal> {
    let (w_lo, w_hi) = bernstein_hull(weight)?;
    if !w_lo.is_positive() {
        return Err(RationalRefusal::RationalPoleInsideFace);
    }
    if w_hi
        .sub(&w_lo)
        .ok_or(RationalRefusal::ArithmeticOverflow)?
        .is_zero()
    {
        return constant_reciprocal_integral(numerator, &w_lo, power);
    }
    let two = Rat::int(2);
    let w0 = w_lo
        .add(&w_hi)
        .ok_or(RationalRefusal::ArithmeticOverflow)?
        .div(&two)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let rho = w_hi
        .sub(&w_lo)
        .ok_or(RationalRefusal::ArithmeticOverflow)?
        .div(&w_hi.add(&w_lo).ok_or(RationalRefusal::ArithmeticOverflow)?)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let w0_inverse = Rat::one()
        .div(&w0)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let w0_inverse_power =
        rat_int_pow(&w0_inverse, power as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let w_lo_inverse_power = rat_int_pow(
        &Rat::one()
            .div(&w_lo)
            .ok_or(RationalRefusal::ArithmeticOverflow)?,
        power as u64,
    )
    .ok_or(RationalRefusal::ArithmeticOverflow)?;

    let mut delta = pscale(weight, &w0_inverse).ok_or(RationalRefusal::ArithmeticOverflow)?;
    delta[0] = delta[0]
        .sub(&Rat::one())
        .ok_or(RationalRefusal::ArithmeticOverflow)?;

    let target = fhc_tail_target();
    let numerator_bound = psup_abs(numerator)?;
    let mut accumulated = pzero();
    let mut delta_power = pone();
    let mut rho_power = Rat::one();
    let mut series = Rat::one();
    let mut truncation = pzero();
    let mut tail = w_lo_inverse_power.clone();
    for order in 0..=FHC_MAX_ORDER {
        let binomial = binom(order as u64 + power as u64 - 1, power as u64 - 1)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let sign: i128 = if order % 2 == 0 { 1 } else { -1 };
        let term = pscale(&delta_power, &Rat::int(sign * binomial))
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        accumulated = padd(&accumulated, &term).ok_or(RationalRefusal::ArithmeticOverflow)?;
        truncation =
            pscale(&accumulated, &w0_inverse_power).ok_or(RationalRefusal::ArithmeticOverflow)?;
        tail = w_lo_inverse_power
            .sub(
                &w0_inverse_power
                    .mul(&series)
                    .ok_or(RationalRefusal::ArithmeticOverflow)?,
            )
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        if tail <= target || order == FHC_MAX_ORDER {
            break;
        }
        delta_power = pmul(&delta_power, &delta).ok_or(RationalRefusal::ArithmeticOverflow)?;
        rho_power = rho_power
            .mul(&rho)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let next_binomial = binom(order as u64 + power as u64, power as u64 - 1)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        series = series
            .add(
                &rho_power
                    .mul(&Rat::int(next_binomial))
                    .ok_or(RationalRefusal::ArithmeticOverflow)?,
            )
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }

    let product = pmul(numerator, &truncation).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let value = pintegral_01(&product).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let tail = numerator_bound
        .mul(&tail)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    Ok((value, tail))
}

/// The certified Bernstein hull `(w_lo, w_hi)` of a monomial weight polynomial:
/// `W` is a convex combination of its Bernstein coefficients, so its range on
/// `[0, 1]` lies between their extrema.
fn bernstein_hull(coeffs: &[Rat]) -> Result<(Rat, Rat), RationalRefusal> {
    if coeffs.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let degree = coeffs.len() - 1;
    let mut lo = coeffs[0].clone();
    let mut hi = coeffs[0].clone();
    for index in 1..=degree {
        let mut bernstein = Rat::zero();
        for power in 0..=index {
            if coeffs[power].is_zero() {
                continue;
            }
            let num =
                binom(index as u64, power as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
            let den =
                binom(degree as u64, power as u64).ok_or(RationalRefusal::ArithmeticOverflow)?;
            let ratio = Rat::new(num, den);
            bernstein = bernstein
                .add(
                    &coeffs[power]
                        .mul(&ratio)
                        .ok_or(RationalRefusal::ArithmeticOverflow)?,
                )
                .ok_or(RationalRefusal::ArithmeticOverflow)?;
        }
        if bernstein < lo {
            lo = bernstein.clone();
        }
        if bernstein > hi {
            hi = bernstein;
        }
    }
    Ok((lo, hi))
}

// ---------------------------------------------------------------------------
// The tube-correction bound (spec eq. 12), inherited from CT-405A.
// ---------------------------------------------------------------------------

/// A rational upper bound on `pi` (`355/113 > pi`).
fn pi_upper() -> Rat {
    Rat::new(355, 113)
}

/// The nonnegative tube-correction bound over one contour, summing spec eq. (12)
/// over its spans, with the rational arc-length upper bound.
fn contour_correction(contour: &RatContour) -> Result<Rat, RationalRefusal> {
    let mut accumulated = Rat::zero();
    for arc in &contour.arcs {
        let length = rational_arc_length_upper(arc)?;
        let rho = &arc.tube.half_width;
        let selector_diameter = &arc.tube.selector_diameter;
        let flux_bound = &arc.tube.flux_bound;
        if rho.is_negative() || selector_diameter.is_negative() || flux_bound.is_negative() {
            return Err(RationalRefusal::ResolvedFluxUncertified);
        }
        if selector_diameter > &Rat::int(2) {
            return Err(RationalRefusal::ResolvedFluxUncertified);
        }
        let linear = length
            .mul(rho)
            .ok_or(RationalRefusal::ArithmeticOverflow)?
            .mul(&Rat::int(2))
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let quadratic = rho
            .mul(rho)
            .ok_or(RationalRefusal::ArithmeticOverflow)?
            .mul(&pi_upper())
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let tube_area = linear
            .add(&quadratic)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        let span_width = selector_diameter
            .mul(flux_bound)
            .ok_or(RationalRefusal::ArithmeticOverflow)?
            .mul(&tube_area)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        accumulated = accumulated
            .add(&span_width)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    Ok(accumulated)
}

/// A rational upper bound on a rational arc's length:
/// `integral_0^1 |c'|_1 dt <= (||U'W - UW'||_inf + ||V'W - VW'||_inf) / w_lo^2`,
/// with the monomial `L1` norm as the sup bound. It reduces to CT-405A's
/// `sum_k k (|u_k| + |v_k|)` for a constant weight.
fn rational_arc_length_upper(arc: &RatArc) -> Result<Rat, RationalRefusal> {
    if arc.u.is_empty() || arc.v.is_empty() || arc.w.is_empty() {
        return Err(RationalRefusal::ResolvedFluxUncertified);
    }
    let (w_lo, _w_hi) = certified_weight_hull(arc)?;
    if !w_lo.is_positive() {
        return Err(RationalRefusal::RationalPoleInsideFace);
    }
    let u_numerator = psub(
        &pmul(&d(&arc.u)?, &arc.w).ok_or(RationalRefusal::ArithmeticOverflow)?,
        &pmul(&arc.u, &d(&arc.w)?).ok_or(RationalRefusal::ArithmeticOverflow)?,
    )
    .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let v_numerator = psub(
        &pmul(&d(&arc.v)?, &arc.w).ok_or(RationalRefusal::ArithmeticOverflow)?,
        &pmul(&arc.v, &d(&arc.w)?).ok_or(RationalRefusal::ArithmeticOverflow)?,
    )
    .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let numerator = psup_abs(&u_numerator)?
        .add(&psup_abs(&v_numerator)?)
        .ok_or(RationalRefusal::ArithmeticOverflow)?;
    let denominator = w_lo.mul(&w_lo).ok_or(RationalRefusal::ArithmeticOverflow)?;
    numerator
        .div(&denominator)
        .ok_or(RationalRefusal::ArithmeticOverflow)
}

// ---------------------------------------------------------------------------
// Exact univariate polynomial arithmetic (monomial basis, lowest first).
// ---------------------------------------------------------------------------

/// The zero polynomial.
fn pzero() -> Vec<Rat> {
    vec![Rat::zero()]
}

/// The constant-one polynomial.
fn pone() -> Vec<Rat> {
    vec![Rat::one()]
}

/// Trims high zero coefficients, leaving at least the zero polynomial.
fn trim(mut coeffs: Vec<Rat>) -> Vec<Rat> {
    while coeffs.len() > 1 && coeffs.last().is_some_and(Rat::is_zero) {
        coeffs.pop();
    }
    if coeffs.is_empty() {
        coeffs.push(Rat::zero());
    }
    coeffs
}

/// Exact polynomial addition.
fn padd(a: &[Rat], b: &[Rat]) -> Option<Vec<Rat>> {
    let length = a.len().max(b.len());
    let mut out = Vec::with_capacity(length);
    for index in 0..length {
        let left = a.get(index).cloned().unwrap_or_else(Rat::zero);
        let right = b.get(index).cloned().unwrap_or_else(Rat::zero);
        out.push(left.add(&right)?);
    }
    Some(trim(out))
}

/// Exact polynomial subtraction.
fn psub(a: &[Rat], b: &[Rat]) -> Option<Vec<Rat>> {
    let length = a.len().max(b.len());
    let mut out = Vec::with_capacity(length);
    for index in 0..length {
        let left = a.get(index).cloned().unwrap_or_else(Rat::zero);
        let right = b.get(index).cloned().unwrap_or_else(Rat::zero);
        out.push(left.sub(&right)?);
    }
    Some(trim(out))
}

/// Exact polynomial multiplication.
fn pmul(a: &[Rat], b: &[Rat]) -> Option<Vec<Rat>> {
    let mut out = vec![Rat::zero(); a.len() + b.len() - 1];
    for (left_index, left) in a.iter().enumerate() {
        for (right_index, right) in b.iter().enumerate() {
            let product = left.mul(right)?;
            out[left_index + right_index] = out[left_index + right_index].add(&product)?;
        }
    }
    Some(trim(out))
}

/// Exact scaling by a rational.
fn pscale(a: &[Rat], factor: &Rat) -> Option<Vec<Rat>> {
    let mut out = Vec::with_capacity(a.len());
    for coeff in a {
        out.push(coeff.mul(factor)?);
    }
    Some(trim(out))
}

/// The formal derivative, with the module's typed overflow cause.
fn d(a: &[Rat]) -> Result<Vec<Rat>, RationalRefusal> {
    pderiv(a).ok_or(RationalRefusal::ArithmeticOverflow)
}

/// The formal derivative.
fn pderiv(a: &[Rat]) -> Option<Vec<Rat>> {
    if a.len() <= 1 {
        return Some(pzero());
    }
    let mut out = Vec::with_capacity(a.len() - 1);
    for (index, coeff) in a.iter().enumerate().skip(1) {
        out.push(coeff.mul(&Rat::int(index as i128))?);
    }
    Some(trim(out))
}

/// The exact integral over `t in [0, 1]`.
fn pintegral_01(a: &[Rat]) -> Option<Rat> {
    let mut accumulated = Rat::zero();
    for (index, coeff) in a.iter().enumerate() {
        let divisor = Rat::int(index as i128 + 1);
        accumulated = accumulated.add(&coeff.div(&divisor)?)?;
    }
    Some(accumulated)
}

/// The exact integer power `a^n` for `n >= 0`.
fn ppow(a: &[Rat], n: usize) -> Option<Vec<Rat>> {
    let mut result = pone();
    for _ in 0..n {
        result = pmul(&result, a)?;
    }
    Some(result)
}

/// A sup bound on `|a(t)|` for `t in [0, 1]`: the sum of coefficient
/// magnitudes (`|sum_j a_j t^j| <= sum_j |a_j|`).
fn psup_abs(a: &[Rat]) -> Result<Rat, RationalRefusal> {
    let mut total = Rat::zero();
    for coeff in a {
        total = total
            .add(&coeff.abs())
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    Ok(total)
}

/// The value of a polynomial at `t = 1` (the coefficient sum).
fn poly_value_at_one(a: &[Rat]) -> Option<Rat> {
    let mut total = Rat::zero();
    for coeff in a {
        total = total.add(coeff)?;
    }
    Some(total)
}

/// The exact rational power `base^exponent` for `exponent >= 0`.
fn rat_int_pow(base: &Rat, exponent: u64) -> Option<Rat> {
    let mut result = Rat::one();
    for _ in 0..exponent {
        result = result.mul(base)?;
    }
    Some(result)
}

/// `(s1^e - s0^e) / e` for a nonzero integer exponent `e`.
fn pow_term(s1: &Rat, s0: &Rat, exponent: i128) -> Result<Rat, RationalRefusal> {
    if exponent == 0 {
        return Err(RationalRefusal::ArithmeticOverflow);
    }
    let magnitude =
        u64::try_from(exponent.unsigned_abs()).map_err(|_| RationalRefusal::ArithmeticOverflow)?;
    let mut p1 = rat_int_pow(s1, magnitude).ok_or(RationalRefusal::ArithmeticOverflow)?;
    let mut p0 = rat_int_pow(s0, magnitude).ok_or(RationalRefusal::ArithmeticOverflow)?;
    if exponent < 0 {
        p1 = Rat::one()
            .div(&p1)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
        p0 = Rat::one()
            .div(&p0)
            .ok_or(RationalRefusal::ArithmeticOverflow)?;
    }
    p1.sub(&p0)
        .ok_or(RationalRefusal::ArithmeticOverflow)?
        .div(&Rat::int(exponent))
        .ok_or(RationalRefusal::ArithmeticOverflow)
}

/// `C(n, k)` as an exact `i128`, `None` on overflow. `k = 0` and `k = n` give
/// `1`.
fn binom(n: u64, k: u64) -> Option<i128> {
    if k > n {
        return Some(0);
    }
    let k = k.min(n - k);
    let mut value: i128 = 1;
    for index in 0..k {
        value = value.checked_mul((n - index) as i128)?;
        value /= (index + 1) as i128;
    }
    Some(value)
}
