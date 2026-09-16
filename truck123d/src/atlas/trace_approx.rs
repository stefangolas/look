//! CT-403B-APPROXIMANT-REMAINDER — P10 at k = 1: the order-k Taylor
//! approximant of the contact curve with a certified remainder.
//!
//! Build-spec Wave 4, tube tranche. Normative theory:
//! `docs/CONTACT_ATLAS_SPEC.md` §10 (certified trace approximation, the degree-k
//! approximant and the remainder constant `C_k`), §11 (tube area and selector
//! uncertainty), and §19 P10 ("prove the constant `C_k` and tube radius formula
//! used by each trace approximant"). The theory gap is
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md`.
//!
//! # The obligation
//!
//! CT-403a certifies, on every knot-free chart span, an enclosure of the contact
//! curve `c` and of its derivatives through order `k + 1`
//! ([`DerivativeEnclosure`]). This module consumes that enclosure and produces,
//! per sub-interval:
//!
//! 1. the order-k Taylor polynomial `T_k` of the contact curve anchored at the
//!    sub-interval midpoint, whose coefficients are the enclosure MIDPOINTS
//!    (pre-made judgement 1); and
//! 2. the certified Euclidean remainder radius `r(s)` with
//!    `||c(s) - T_k(s)|| <= r(s)` for every `s` in the sub-interval — the tube
//!    radius field, an interval in the parameter.
//!
//! # The remainder (pre-made judgements 1 and 2)
//!
//! With `ORDER = k + 1` the Taylor remainder theorem gives, for `s` in the span,
//!
//! ```text
//! ||c(s) - T_k(s)|| <= ||c^{(k+1)}||_sup / (k+1)! * |s - m|^(k+1),
//! ```
//!
//! where `m` is the midpoint and `||c^{(k+1)}||_sup` is the WORST-CASE
//! `(k+1)`-th derivative over the whole sub-interval: the per-axis enclosure
//! endpoints give the bound `max(|lo|, |hi|)` and the Euclidean norm of those
//! per-axis bounds is the certified curvature constant. The bound is loose by
//! design — tightening is CT-403d's business via `k` (pre-made judgement 2).
//! Every product is outward-rounded, and an exact-zero enclosure stays exactly
//! `[0, 0]` (outward rounding must not lift a zero bound).
//!
//! # The radius field as an interval in the parameter
//!
//! The bound function `r(s) = curvature / (k+1)! * |s - m|^(k+1)` vanishes at
//! the midpoint and is largest at the sub-interval ends, so its range over the
//! span is `[0, r_max]` ([`TubeRadius::interval`]). The tube consumer uses the
//! upper endpoint; a radius exceeding the chart box's half-width refuses
//! [`ApproxRefusal::TubeRadiusExcessive`] for that sub-interval — the tube would
//! leave the chart's certified validity region, and the caller subdivides
//! (pre-made judgement 3).
//!
//! # Seam splitting
//!
//! The knot split is CT-403a's: [`approximate_chart`] forwards the requested
//! parameter span to `enclose_chart_derivatives`, so every returned approximant
//! lies in a knot-free span and no radius field spans a knot.
//!
//! # Order as a const generic
//!
//! The chain is const-generic over `ORDER = k + 1`. CT-403b landed it at
//! `k = 1` (`ORDER = 2`); CT-403d flips the single [`ENCLOSURE_ORDER`] constant
//! to `k = 3` (`ORDER = 4`) with no change to the algorithm (pre-made judgement
//! 3 of CT-403d). The curved fixtures then measure the tube radius at `h` and
//! `h/2`: `k = 3` shrinks as `O(h^4)` against `k = 1`'s `O(h^2)`.
//!
//! # Module registration
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this Wave-4 leaf; the packet's `write_allow` covers only this module
//! and its suite, so no module-registration edit is made (the CT-403a
//! precedent). The suite compiles this file directly with `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::contract::next_up;
use crate::atlas::trace_deriv::{
    DerivativeEnclosure, RationalSpline, TraceDerivRefusal, enclose_chart_derivatives,
};

/// A closed interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// An interval triple: one interval per contact coordinate.
pub type Vec3 = [Interval; 3];

/// The enclosure order constant of the landed tube chain: `ORDER = k + 1`.
///
/// CT-403b landed the chain at `k = 1` (`ORDER = 2`). CT-403d flips this single
/// constant to `k = 3` (`ORDER = 4`); because the chain is const-generic this is
/// a parameter change, not an algorithmic one — no type or function changes
/// shape. The certified remainder radius then shrinks as `O(h^4)` against the
/// `O(h^2)` of the `k = 1` chain.
pub const ENCLOSURE_ORDER: usize = 4;

/// Why an approximant could not be certified for a sub-interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApproxRefusal {
    /// The chart box half-width is not a positive finite length.
    DegenerateChartBox,
    /// The sub-interval span is non-finite or reversed.
    DegenerateSpan,
    /// The enclosure order is zero: there is no order-k polynomial to build.
    InsufficientOrder,
    /// The enclosure carries a non-finite endpoint; nothing is certified.
    NonFiniteEnclosure,
    /// The certified tube radius exceeds the chart box half-width: the tube
    /// would leave the chart's certified validity region. The caller subdivides.
    TubeRadiusExcessive,
    /// The underlying CT-403a derivative enclosure refused.
    Derivative(TraceDerivRefusal),
}

impl ApproxRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            ApproxRefusal::DegenerateChartBox => "degenerate_chart_box",
            ApproxRefusal::DegenerateSpan => "degenerate_span",
            ApproxRefusal::InsufficientOrder => "insufficient_order",
            ApproxRefusal::NonFiniteEnclosure => "non_finite_enclosure",
            ApproxRefusal::TubeRadiusExcessive => "tube_radius_excessive",
            ApproxRefusal::Derivative(refusal) => refusal.code(),
        }
    }
}

/// The certified tube radius field over one knot-free chart sub-interval.
///
/// For every `s` in [`TubeRadius::span`] the remainder bound `r(s)` lies in
/// [`TubeRadius::interval`]` = [0, r_max]`: the bound function is zero at the
/// sub-interval midpoint and largest at the ends. The upper endpoint is the
/// radius the tube must absorb.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubeRadius {
    /// The knot-free chart-parameter span `[lo, hi]`.
    pub span: [f64; 2],
    /// The range of the radius field over the span, `[min, max]`.
    pub interval: [f64; 2],
}

impl TubeRadius {
    /// The smallest certified radius over the span.
    pub fn min(self) -> f64 {
        self.interval[0]
    }

    /// The largest certified radius over the span.
    pub fn max(self) -> f64 {
        self.interval[1]
    }

    /// Whether the radius field range is the exact degenerate interval `[0, 0]`.
    pub fn is_exact_zero(self) -> bool {
        self.interval[0] == 0.0 && self.interval[1] == 0.0
    }

    /// Whether `radius` lies in the certified radius range.
    pub fn contains(self, radius: f64) -> bool {
        self.interval[0] <= radius && radius <= self.interval[1]
    }
}

/// The order-k Taylor approximant of one knot-free chart sub-interval and the
/// certified radius field of its remainder.
///
/// `coefficients[j]` is the Taylor coefficient `c^{(j)}(m) / j!` (as a point
/// vector) for `j = 0..=k`, with `k = ORDER - 1` and the anchor `m` the
/// sub-interval midpoint. `curvature` is the certified upper bound
/// `||c^{(k+1)}||_sup` over the span. `Serialize` is implemented by hand because
/// `serde`'s array impls are not generic over the array length, and the
/// coefficient list is `[[f64; 3]; ORDER]`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartApproximant<const ORDER: usize> {
    /// The chart's marching coordinate (`0 = x`, `1 = y`, `2 = t`).
    pub marching: usize,
    /// The identity of the spline segment this span lies in.
    pub segment: usize,
    /// The knot-free chart-parameter span `[lo, hi]`.
    pub span: [f64; 2],
    /// The sub-interval midpoint `m` at which the Taylor polynomial is anchored.
    pub midpoint: f64,
    /// The Taylor coefficients `c^{(j)}(m) / j!`, `j = 0..=k`.
    pub coefficients: [[f64; 3]; ORDER],
    /// The certified Euclidean curvature bound `||c^{(k+1)}||_sup`.
    pub curvature: f64,
    /// The certified tube radius field over the span.
    pub radius: TubeRadius,
}

impl<const ORDER: usize> Serialize for ChartApproximant<ORDER> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("ChartApproximant", 7)?;
        state.serialize_field("marching", &self.marching)?;
        state.serialize_field("segment", &self.segment)?;
        state.serialize_field("span", &self.span)?;
        state.serialize_field("midpoint", &self.midpoint)?;
        state.serialize_field("coefficients", self.coefficients.as_slice())?;
        state.serialize_field("curvature", &self.curvature)?;
        state.serialize_field("radius", &self.radius)?;
        state.end()
    }
}

impl<const ORDER: usize> ChartApproximant<ORDER> {
    /// The polynomial degree `k = ORDER - 1` (`0` for the degenerate order).
    pub fn degree(&self) -> usize {
        ORDER.saturating_sub(1)
    }

    /// Evaluates the Taylor polynomial at the chart parameter `s` (Horner form
    /// over the exact f64 coefficients).
    pub fn evaluate(&self, s: f64) -> [f64; 3] {
        let offset = s - self.midpoint;
        let mut out = [0.0; 3];
        for coefficient in self.coefficients.iter().rev() {
            for axis in 0..3 {
                out[axis] = out[axis] * offset + coefficient[axis];
            }
        }
        out
    }

    /// The certified remainder bound `r(s)` at the chart parameter `s`:
    /// `curvature / (k+1)! * |s - m|^(k+1)`.
    pub fn radius_at(&self, s: f64) -> f64 {
        if self.curvature == 0.0 {
            return 0.0;
        }
        let offset = (s - self.midpoint).abs();
        if offset == 0.0 {
            return 0.0;
        }
        (self.curvature / factorial(ORDER)) * offset.powi(ORDER as i32)
    }

    /// The largest certified radius over the span.
    pub fn max_radius(&self) -> f64 {
        self.radius.max()
    }

    /// Whether the certified radius field contains the Euclidean error between
    /// the true point `point` at parameter `s` and the approximant.
    pub fn contains_point(&self, s: f64, point: [f64; 3]) -> bool {
        let approximation = self.evaluate(s);
        let mut squared = 0.0;
        for axis in 0..3 {
            let error = point[axis] - approximation[axis];
            squared += error * error;
        }
        squared.sqrt() <= self.radius_at(s)
    }
}

// ---------------------------------------------------------------------------
// The entry points.
// ---------------------------------------------------------------------------

/// Builds the order-k Taylor approximant and certified radius field from one
/// CT-403a derivative enclosure (one knot-free sub-interval).
///
/// `ORDER = k + 1`; the landed chain selects it through [`ENCLOSURE_ORDER`]
/// (`k = 3` gives `ORDER = 4`). A chart box half-width that is
/// not a positive finite length refuses [`ApproxRefusal::DegenerateChartBox`]; a
/// certified radius exceeding it refuses
/// [`ApproxRefusal::TubeRadiusExcessive`] (the caller subdivides). Nothing is
/// silently clamped.
pub fn approximate_span<const ORDER: usize>(
    enclosure: &DerivativeEnclosure<ORDER>,
    chart_half_width: f64,
) -> Result<ChartApproximant<ORDER>, ApproxRefusal> {
    if !(chart_half_width.is_finite() && chart_half_width > 0.0) {
        return Err(ApproxRefusal::DegenerateChartBox);
    }
    if ORDER == 0 {
        return Err(ApproxRefusal::InsufficientOrder);
    }
    let span = enclosure.span;
    if !(span[0].is_finite() && span[1].is_finite() && span[0] <= span[1]) {
        return Err(ApproxRefusal::DegenerateSpan);
    }
    if !enclosure.derivatives.iter().all(|derivative| {
        derivative
            .iter()
            .all(|axis| axis.iter().all(|end| end.is_finite()))
    }) || !enclosure
        .position
        .iter()
        .all(|axis| axis.iter().all(|end| end.is_finite()))
    {
        return Err(ApproxRefusal::NonFiniteEnclosure);
    }

    let midpoint = span[0] + (span[1] - span[0]) * 0.5;

    // The Taylor coefficients from the enclosure midpoints (pre-made judgement
    // 1): coefficient[j] = midpoint(c^{(j)}) / j!.
    let mut coefficients = [[0.0; 3]; ORDER];
    for (order, coefficient) in coefficients.iter_mut().enumerate() {
        let derivative = enclosure
            .derivative(order)
            .ok_or(ApproxRefusal::InsufficientOrder)?;
        let factor = factorial(order);
        for axis in 0..3 {
            coefficient[axis] = interval_midpoint(derivative[axis]) / factor;
        }
    }

    // The worst-case (k+1)-th derivative over the span: per-axis enclosure
    // endpoints bound the supremum, and their Euclidean norm bounds the vector
    // supremum (pre-made judgement 2).
    let highest = enclosure
        .derivative(ORDER)
        .ok_or(ApproxRefusal::InsufficientOrder)?;
    let mut per_axis = [0.0; 3];
    for axis in 0..3 {
        per_axis[axis] = highest[axis][0].abs().max(highest[axis][1].abs());
    }
    let curvature = euclidean_upper(per_axis);

    let half_width = {
        let raw = (midpoint - span[0]).max(span[1] - midpoint);
        if raw == 0.0 { 0.0 } else { next_up(raw) }
    };
    let max_radius = remainder_upper(curvature, ORDER, half_width);
    if !max_radius.is_finite() {
        return Err(ApproxRefusal::NonFiniteEnclosure);
    }
    if max_radius > chart_half_width {
        return Err(ApproxRefusal::TubeRadiusExcessive);
    }

    Ok(ChartApproximant {
        marching: enclosure.marching,
        segment: enclosure.segment,
        span,
        midpoint,
        coefficients,
        curvature,
        radius: TubeRadius {
            span,
            interval: [0.0, max_radius],
        },
    })
}

/// Builds one order-k Taylor approximant per knot-free sub-interval of the
/// chart parameter span `span`, splitting at the spline knots first (CT-403a's
/// seam split).
///
/// The first sub-interval whose certified radius exceeds `chart_half_width`
/// refuses [`ApproxRefusal::TubeRadiusExcessive`]; the caller subdivides the
/// span and retries. A malformed spline or an uncertified denominator maps to
/// the CT-403a refusal through [`ApproxRefusal::Derivative`].
pub fn approximate_chart<const ORDER: usize>(
    spline: &RationalSpline,
    marching: usize,
    span: [f64; 2],
    chart_half_width: f64,
) -> Result<Vec<ChartApproximant<ORDER>>, ApproxRefusal> {
    let enclosures = enclose_chart_derivatives::<ORDER>(spline, marching, span)
        .map_err(ApproxRefusal::Derivative)?;
    enclosures
        .iter()
        .map(|enclosure| approximate_span(enclosure, chart_half_width))
        .collect()
}

// ---------------------------------------------------------------------------
// Outward-rounded helpers. An exact zero stays exactly zero.
// ---------------------------------------------------------------------------

/// The midpoint of an interval.
fn interval_midpoint(interval: Interval) -> f64 {
    interval[0] + (interval[1] - interval[0]) * 0.5
}

/// The exact factorial `n!` as an `f64` (small orders only).
fn factorial(n: usize) -> f64 {
    let mut out = 1.0f64;
    for index in 2..=n {
        out *= index as f64;
    }
    out
}

/// An outward-rounded upper bound on the Euclidean norm of a non-negative
/// component vector. A zero component contributes exactly zero, so an all-zero
/// input yields exactly zero.
fn euclidean_upper(components: [f64; 3]) -> f64 {
    let mut sum = 0.0f64;
    for component in components {
        if component == 0.0 {
            continue;
        }
        let square = next_up(component * component);
        sum = if sum == 0.0 {
            square
        } else {
            next_up(sum + square)
        };
    }
    if sum == 0.0 { 0.0 } else { next_up(sum.sqrt()) }
}

/// The certified Taylor remainder factor `curvature / n! * half_width^n`,
/// outward-rounded. Returns exactly zero for a zero curvature or a zero span.
fn remainder_upper(curvature: f64, n: usize, half_width: f64) -> f64 {
    if curvature == 0.0 || half_width == 0.0 {
        return 0.0;
    }
    let quotient = next_up(curvature / factorial(n));
    let power = next_up(half_width.powi(n as i32));
    next_up(quotient * power)
}
