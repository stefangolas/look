//! CT-403A-DERIVATIVE-ENCLOSURES — P9: certified derivative enclosures
//! through order k+1, seam-split at knots.
//!
//! Build-spec Wave 4, tube tranche. Normative theory:
//! `docs/CONTACT_ATLAS_SPEC.md` §10 (certified trace approximation, the
//! derivative constant `H_i >= sup ||c^{(k+1)}||`), §11 (tube area and selector
//! uncertainty), and §19 P9 ("for each supported patch representation and trace
//! degree, certify the implicit derivatives required through order k+1,
//! respecting knot/seam continuity"). The theory gap is
//! `docs/THEORY_GAPS_ADMISSION_CONTACT.md`.
//!
//! # The obligation
//!
//! A certified C1 chart (CT-402a) selects one *marching coordinate* of the
//! contact system and exposes the contact curve as a graph over the chart
//! parameter `t`. The trace tube (spec Theorem 13) needs a certified upper
//! bound `H_i >= sup_t ||c^{(k+1)}(t)||` on every knot-free span `I_i`, so this
//! module encloses the contact curve's derivatives through order `k+1` as
//! interval functions of the chart parameter.
//!
//! # Automatic differentiation in interval arithmetic
//!
//! The contact curve of one certified chart span is a rational spline: on each
//! segment `C(u) = (A_x(u)/W(u), A_y(u)/W(u), A_z(u)/W(u))`, with `A_x, A_y,
//! A_z, W` Bernstein polynomials of the same degree. The enclosure is forward
//! automatic differentiation of that rational evaluator in outward-rounded
//! interval arithmetic — no finite differences and no sampling
//! (pre-made judgement 1):
//!
//! 1. the exact `j`-th derivative Bernstein coefficients of each homogeneous
//!    component are formed by the standard `n (c_{i+1} - c_i)` recurrence,
//!    rounded outward at every op;
//! 2. the coefficients are restricted to the knot-free span and hulled to an
//!    interval (the Bernstein convex-hull property);
//! 3. the rational quotient recurrence
//!    `C_j = (X_j - sum_{i<j} C(j,i) C_i W_{j-i}) / W_0`
//!    differentiates the quotient exactly and encloses every remainder term in
//!    interval arithmetic. `W_0` is sign-definite by the positive-weight
//!    certificate of the spline.
//!
//! The result is a [`DerivativeEnclosure`]: the curve position and each
//! derivative `1..=ORDER` enclosed over one knot-free span, in the chart
//! parameter `t`.
//!
//! # Seam splitting (pre-made judgement 2)
//!
//! Continuation across a spline knot is undefined: the knot is a typed event,
//! not an inconvenience. The chart parameter interval is split at the knots
//! BEFORE any enclosure is built ([`RationalSpline::split_span`]), so an
//! enclosure never spans a knot. The enclosure width may blow up near a knot —
//! that is the seam doing its job, not a defect. Each returned enclosure carries
//! the identity of its spline segment ([`DerivativeEnclosure::segment`]), and
//! the interior knots are exposed as typed [`KnotEvent`]s.
//!
//! # Order as a const generic (pre-made judgement 3)
//!
//! The enclosure type is generic over the order: `DerivativeEnclosure<ORDER>`
//! stores derivatives `1..=ORDER` (plus the position). `k = 1` instantiates
//! `ORDER = k + 1 = 2`; the CT-403d upgrade to `k = 3` flips the constant
//! (`ORDER = 4`) with no change to the algorithm.
//!
//! # Module registration
//!
//! The CT-000 spine (`truck123d/src/atlas/mod.rs`) is frozen and does not
//! declare this Wave-4 leaf; the packet's `write_allow` covers only this module
//! and its suite, so no module-registration edit is made (the CT-402 / CT-405
//! precedent). The suite compiles this file directly with `#[path]`.

use serde::{Deserialize, Serialize};

use crate::atlas::contract::{interval_add, interval_scale, interval_width, next_down, next_up};

/// A closed interval `[lo, hi]`, `lo <= hi`.
pub type Interval = [f64; 2];

/// An interval triple: one interval per contact coordinate.
pub type Vec3 = [Interval; 3];

/// The degenerate interval `[x, x]`.
fn point(x: f64) -> Interval {
    [x, x]
}

/// The zero interval `[0, 0]`.
fn zero() -> Interval {
    [0.0, 0.0]
}

/// The outward-rounded interval difference `a - b`.
pub fn interval_sub(a: Interval, b: Interval) -> Interval {
    [next_down(a[0] - b[1]), next_up(a[1] - b[0])]
}

/// The outward-rounded interval product `a * b`.
pub fn interval_mul(a: Interval, b: Interval) -> Interval {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The outward-rounded interval quotient `a / b`, or `None` when `b` straddles
/// zero (the divisor sign is not certified).
pub fn interval_div(a: Interval, b: Interval) -> Option<Interval> {
    if b[0] <= 0.0 && b[1] >= 0.0 {
        return None;
    }
    let quotients = [a[0] / b[0], a[0] / b[1], a[1] / b[0], a[1] / b[1]];
    let lo = quotients.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = quotients.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some([next_down(lo), next_up(hi)])
}

// ---------------------------------------------------------------------------
// The rational spline evaluator.
// ---------------------------------------------------------------------------

/// Why a derivative enclosure could not be produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceDerivRefusal {
    /// The spline is malformed: no segments, a knot vector of the wrong length,
    /// or a non-ascending / degenerate segment width.
    MalformedSpline,
    /// A control point or weight was not finite.
    NonFiniteControl,
    /// A segment has fewer than two control points.
    TooFewControlPoints,
    /// A weight is not strictly positive, so the homogeneous denominator is not
    /// certified sign-definite by construction.
    WeightNotPositive,
    /// The requested chart parameter span is non-finite or reversed.
    DegenerateSpan,
    /// The interval denominator enclosure over a span straddled zero: the
    /// rational evaluator is not certified pole-free there.
    WeightSignUncertified,
}

impl TraceDerivRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            TraceDerivRefusal::MalformedSpline => "malformed_spline",
            TraceDerivRefusal::NonFiniteControl => "non_finite_control",
            TraceDerivRefusal::TooFewControlPoints => "too_few_control_points",
            TraceDerivRefusal::WeightNotPositive => "weight_not_positive",
            TraceDerivRefusal::DegenerateSpan => "degenerate_span",
            TraceDerivRefusal::WeightSignUncertified => "weight_sign_uncertified",
        }
    }
}

/// One rational Bezier segment `C(u) = (sum B_i w_i P_i) / (sum B_i w_i)` over
/// the segment-local parameter `u in [0, 1]`.
///
/// `control[i]` is the homogeneous numerator point `P_i` and `weights[i]` the
/// positive weight `w_i`. The weights are certified strictly positive at
/// construction, so the denominator `W` is a positive combination of positive
/// weights on the whole segment (the Bernstein convex-hull property): the
/// dehomogenization is pole-free.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RationalSegment {
    /// The control points, in Bernstein order.
    pub control: Vec<[f64; 3]>,
    /// The strictly positive weights, in Bernstein order.
    pub weights: Vec<f64>,
}

impl RationalSegment {
    /// Builds a segment, certifying the control points are finite, the lengths
    /// agree, there are at least two points, and every weight is strictly
    /// positive.
    pub fn new(control: Vec<[f64; 3]>, weights: Vec<f64>) -> Result<Self, TraceDerivRefusal> {
        if control.len() != weights.len() {
            return Err(TraceDerivRefusal::MalformedSpline);
        }
        if control.len() < 2 {
            return Err(TraceDerivRefusal::TooFewControlPoints);
        }
        for point in &control {
            if !point.iter().all(|coordinate| coordinate.is_finite()) {
                return Err(TraceDerivRefusal::NonFiniteControl);
            }
        }
        if !weights.iter().all(|weight| weight.is_finite()) {
            return Err(TraceDerivRefusal::NonFiniteControl);
        }
        if !weights.iter().all(|weight| *weight > 0.0) {
            return Err(TraceDerivRefusal::WeightNotPositive);
        }
        Ok(RationalSegment { control, weights })
    }

    /// The Bernstein degree `n = control.len() - 1`.
    pub fn degree(&self) -> usize {
        self.control.len() - 1
    }
}

/// A typed seam event: an interior spline knot, the parameter at which it sits,
/// and the two segment identities that meet there. Continuation across a knot is
/// undefined, so the knot is recorded rather than smoothed over.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KnotEvent {
    /// The knot parameter.
    pub parameter: f64,
    /// The segment ending at the knot.
    pub left_segment: usize,
    /// The segment starting at the knot.
    pub right_segment: usize,
}

/// A piecewise rational Bezier contact curve parameterized by the chart
/// parameter `t`: `segments[i]` is defined on `[knots[i], knots[i+1]]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RationalSpline {
    /// The segments, in chart-parameter order.
    pub segments: Vec<RationalSegment>,
    /// The knot vector: `segments.len() + 1` non-decreasing parameters.
    pub knots: Vec<f64>,
}

impl RationalSpline {
    /// Builds a spline from its segments and knot vector, certifying the knot
    /// vector has one more entry than there are segments and that every segment
    /// has strictly positive width.
    pub fn new(segments: Vec<RationalSegment>, knots: Vec<f64>) -> Result<Self, TraceDerivRefusal> {
        if segments.is_empty() || knots.len() != segments.len() + 1 {
            return Err(TraceDerivRefusal::MalformedSpline);
        }
        if !knots.iter().all(|knot| knot.is_finite()) {
            return Err(TraceDerivRefusal::NonFiniteControl);
        }
        if knots.windows(2).any(|pair| !(pair[0] < pair[1])) {
            return Err(TraceDerivRefusal::MalformedSpline);
        }
        Ok(RationalSpline { segments, knots })
    }

    /// The interior knots as typed [`KnotEvent`]s, ascending.
    pub fn knot_events(&self) -> Vec<KnotEvent> {
        (1..self.knots.len() - 1)
            .map(|index| KnotEvent {
                parameter: self.knots[index],
                left_segment: index - 1,
                right_segment: index,
            })
            .collect()
    }

    /// Splits the chart parameter span `[lo, hi]` at the knots, returning one
    /// `(segment index, sub-span)` per segment it overlaps, ascending. No
    /// returned sub-span contains a knot in its interior: the knot is an
    /// endpoint of the sub-spans that meet there, never an interior point.
    pub fn split_span(&self, span: [f64; 2]) -> Vec<(usize, [f64; 2])> {
        let mut out = Vec::new();
        if !(span[0].is_finite() && span[1].is_finite() && span[0] <= span[1]) {
            return out;
        }
        for index in 0..self.segments.len() {
            let lo = span[0].max(self.knots[index]);
            let hi = span[1].min(self.knots[index + 1]);
            if lo <= hi {
                out.push((index, [lo, hi]));
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// The enclosure.
// ---------------------------------------------------------------------------

/// The certified enclosure of the contact curve and its derivatives through
/// order `ORDER` over one knot-free chart-parameter span.
///
/// `position` encloses `c(t)`; `derivatives[j - 1]` encloses `c^{(j)}(t)` for
/// `j = 1..=ORDER`, all for `t` ranging over `span`. `segment` is the identity
/// of the spline segment the span lies in and `marching` the chart's marching
/// coordinate.
///
/// `Serialize` is implemented by hand because `serde`'s array impls are not
/// generic over the array length, and the derivative list is `[Vec3; ORDER]`.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivativeEnclosure<const ORDER: usize> {
    /// The chart's marching coordinate (`0 = x`, `1 = y`, `2 = t`).
    pub marching: usize,
    /// The identity of the spline segment this span lies in.
    pub segment: usize,
    /// The knot-free chart-parameter span `[lo, hi]`.
    pub span: [f64; 2],
    /// The enclosure of the curve position `c(t)`.
    pub position: Vec3,
    /// The enclosures of `c^{(1)}, ..., c^{(ORDER)}`.
    pub derivatives: [Vec3; ORDER],
}

impl<const ORDER: usize> Serialize for DerivativeEnclosure<ORDER> {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("DerivativeEnclosure", 5)?;
        state.serialize_field("marching", &self.marching)?;
        state.serialize_field("segment", &self.segment)?;
        state.serialize_field("span", &self.span)?;
        state.serialize_field("position", &self.position)?;
        state.serialize_field("derivatives", self.derivatives.as_slice())?;
        state.end()
    }
}

impl<const ORDER: usize> DerivativeEnclosure<ORDER> {
    /// The enclosure of the `order`-th derivative (`0` is the position), or
    /// `None` when `order > ORDER`.
    pub fn derivative(&self, order: usize) -> Option<Vec3> {
        if order == 0 {
            Some(self.position)
        } else if order <= ORDER {
            Some(self.derivatives[order - 1])
        } else {
            None
        }
    }

    /// The width of the `order`-th derivative enclosure: the largest per-axis
    /// interval width, `0.0` when `order > ORDER`.
    pub fn derivative_width(&self, order: usize) -> f64 {
        match self.derivative(order) {
            Some(interval) => vec3_width(interval),
            None => 0.0,
        }
    }

    /// The widths of the derivative enclosures `1..=ORDER`.
    pub fn derivative_widths(&self) -> [f64; ORDER] {
        let mut widths = [0.0; ORDER];
        for (index, interval) in self.derivatives.iter().enumerate() {
            widths[index] = vec3_width(*interval);
        }
        widths
    }

    /// The largest derivative-enclosure width over `1..=ORDER`.
    pub fn max_derivative_width(&self) -> f64 {
        self.derivatives
            .iter()
            .map(|interval| vec3_width(*interval))
            .fold(0.0, f64::max)
    }

    /// The relative width of the `order`-th derivative enclosure: the enclosure
    /// width divided by the enclosure magnitude. `0.0` when `order > ORDER`;
    /// the absolute width when the magnitude is zero.
    pub fn relative_width(&self, order: usize) -> f64 {
        let Some(interval) = self.derivative(order) else {
            return 0.0;
        };
        let width = vec3_width(interval);
        let magnitude = vec3_magnitude(interval);
        if magnitude > 0.0 {
            width / magnitude
        } else {
            width
        }
    }

    /// Whether the `order`-th derivative enclosure contains `value`.
    pub fn contains_derivative(&self, order: usize, value: [f64; 3]) -> bool {
        match self.derivative(order) {
            Some(interval) => (0..3)
                .all(|axis| interval[axis][0] <= value[axis] && value[axis] <= interval[axis][1]),
            None => false,
        }
    }
}

/// The largest per-axis width of an interval triple.
fn vec3_width(value: Vec3) -> f64 {
    value
        .iter()
        .map(|interval| interval_width(*interval))
        .fold(0.0, f64::max)
}

/// The largest per-axis magnitude of an interval triple.
fn vec3_magnitude(value: Vec3) -> f64 {
    value
        .iter()
        .flat_map(|interval| [interval[0].abs(), interval[1].abs()])
        .fold(0.0, f64::max)
}

// ---------------------------------------------------------------------------
// The entry point.
// ---------------------------------------------------------------------------

/// Encloses the contact curve's derivatives through order `ORDER` over the chart
/// parameter span `span`, splitting at the spline knots first.
///
/// `ORDER = k + 1` for the trace approximation degree `k`; `k = 1` gives
/// `ORDER = 2`. The returned enclosures are ascending by span and, within a
/// span, identify their spline segment. A malformed spline or a span whose
/// denominator sign is not certified is the typed [`TraceDerivRefusal`]; nothing
/// is silently dropped.
pub fn enclose_chart_derivatives<const ORDER: usize>(
    spline: &RationalSpline,
    marching: usize,
    span: [f64; 2],
) -> Result<Vec<DerivativeEnclosure<ORDER>>, TraceDerivRefusal> {
    if !(span[0].is_finite() && span[1].is_finite() && span[0] <= span[1]) {
        return Err(TraceDerivRefusal::DegenerateSpan);
    }
    if spline.segments.is_empty() || spline.knots.len() != spline.segments.len() + 1 {
        return Err(TraceDerivRefusal::MalformedSpline);
    }

    let levels = ORDER + 1;
    let mut out = Vec::new();
    for (segment, sub_span) in spline.split_span(span) {
        let knots = (&spline.knots[segment], &spline.knots[segment + 1]);
        let width = knots.1 - knots.0;
        if !(width > 0.0) {
            return Err(TraceDerivRefusal::MalformedSpline);
        }

        // The sub-span in segment-local coordinates, widened outward so the
        // restriction provably covers the requested span, then clamped to the
        // unit segment (de Casteljau does not extrapolate).
        let local_lo = (((sub_span[0] - knots.0) / width).next_down()).clamp(0.0, 1.0);
        let local_hi = (((sub_span[1] - knots.0) / width).next_up()).clamp(0.0, 1.0);

        let segment_ref = &spline.segments[segment];
        let jets = rational_enclosures(
            &segment_ref.control,
            &segment_ref.weights,
            local_lo,
            local_hi,
            levels,
        )
        .ok_or(TraceDerivRefusal::WeightSignUncertified)?;

        // d/dt = (1 / width) d/du; the j-th derivative scales by (1 / width)^j.
        let inverse_width = interval_div(point(1.0), point(width))
            .ok_or(TraceDerivRefusal::WeightSignUncertified)?;
        let mut derivatives = [[zero(); 3]; ORDER];
        let mut scale = inverse_width;
        for order in 1..=ORDER {
            if order > 1 {
                scale = interval_mul(scale, inverse_width);
            }
            for axis in 0..3 {
                derivatives[order - 1][axis] = interval_mul(jets[order][axis], scale);
            }
        }

        out.push(DerivativeEnclosure {
            marching,
            segment,
            span: sub_span,
            position: jets[0],
            derivatives,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The rational automatic differentiation.
// ---------------------------------------------------------------------------

/// Forward interval automatic differentiation of one rational segment over the
/// local span `[u0, u1]`: returns the position and the derivatives through
/// `levels - 1` (so `levels` entries, index `j` the `j`-th derivative). `None`
/// when the denominator enclosure is not sign-definite.
///
/// The rational curve is `C = A / W`. Its `j`-th derivative is the rational
/// function `C^{(j)} = N_j / W^{j+1}` with the polynomial recurrence
/// `N_{j+1} = N_j' W - (j + 1) N_j W'`, `N_0 = A`. Carrying the EXACT numerator
/// polynomial (rather than re-dividing enclosures) is what keeps the enclosure
/// tight: the `j`-th derivative is enclosed as
/// `hull(N_j) / hull(W^{j+1})` over the span, with no spurious dependency
/// between numerator and denominator.
fn rational_enclosures(
    control: &[[f64; 3]],
    weights: &[f64],
    u0: f64,
    u1: f64,
    levels: usize,
) -> Option<Vec<Vec3>> {
    let degree = control.len() - 1;

    // The homogeneous scalar Bernstein polynomials: A_x, A_y, A_z, W.
    let mut a_x = Vec::with_capacity(degree + 1);
    let mut a_y = Vec::with_capacity(degree + 1);
    let mut a_z = Vec::with_capacity(degree + 1);
    let mut a_w = Vec::with_capacity(degree + 1);
    for index in 0..=degree {
        let weight = point(weights[index]);
        a_x.push(interval_mul(weight, point(control[index][0])));
        a_y.push(interval_mul(weight, point(control[index][1])));
        a_z.push(interval_mul(weight, point(control[index][2])));
        a_w.push(weight);
    }
    let w_prime = derivative(&a_w);

    // The numerator polynomials and the denominator power, order by order.
    let mut n_x = a_x;
    let mut n_y = a_y;
    let mut n_z = a_z;
    let mut w_power = a_w.clone();
    let mut out = Vec::with_capacity(levels);
    for order in 0..levels {
        let numerator_x = hull(&restrict(&n_x, u0, u1));
        let numerator_y = hull(&restrict(&n_y, u0, u1));
        let numerator_z = hull(&restrict(&n_z, u0, u1));
        let denominator = hull(&restrict(&w_power, u0, u1));
        if !(denominator[0] > 0.0 || denominator[1] < 0.0) {
            return None;
        }
        out.push([
            interval_div(numerator_x, denominator)?,
            interval_div(numerator_y, denominator)?,
            interval_div(numerator_z, denominator)?,
        ]);

        if order + 1 < levels {
            let factor = (order + 1) as f64;
            n_x = poly_sub(
                &poly_mul(&derivative(&n_x), &a_w),
                &poly_scale(&poly_mul(&n_x, &w_prime), factor),
            );
            n_y = poly_sub(
                &poly_mul(&derivative(&n_y), &a_w),
                &poly_scale(&poly_mul(&n_y, &w_prime), factor),
            );
            n_z = poly_sub(
                &poly_mul(&derivative(&n_z), &a_w),
                &poly_scale(&poly_mul(&n_z, &w_prime), factor),
            );
            w_power = poly_mul(&w_power, &a_w);
        }
    }
    Some(out)
}

/// The interval Bernstein product of two polynomials, using the Bernstein
/// product formula with an interval ratio (outward rounded at every op).
fn poly_mul(a: &[Interval], b: &[Interval]) -> Vec<Interval> {
    let m = a.len() - 1;
    let n = b.len() - 1;
    let mut out = vec![zero(); m + n + 1];
    for k in 0..=m + n {
        let lower = k.saturating_sub(n);
        let upper = m.min(k);
        for i in lower..=upper {
            let j = k - i;
            let ratio = bernstein_product_ratio(m, i, n, j, k);
            let product = interval_mul(a[i], b[j]);
            out[k] = interval_add(out[k], interval_mul(product, ratio));
        }
    }
    out
}

/// The Bernstein product coefficient ratio `C(m,i) C(n,j) / C(m+n,k)`.
fn bernstein_product_ratio(m: usize, i: usize, n: usize, j: usize, k: usize) -> Interval {
    let numerator = binomial(m, i) * binomial(n, j);
    let denominator = binomial(m + n, k);
    interval_div(point(numerator), point(denominator))
        .unwrap_or_else(|| point(numerator / denominator))
}

/// The interval difference of two equal-degree Bernstein polynomials.
fn poly_sub(a: &[Interval], b: &[Interval]) -> Vec<Interval> {
    debug_assert_eq!(a.len(), b.len(), "Bernstein subtraction degree mismatch");
    let length = a.len().max(b.len());
    let mut out = Vec::with_capacity(length);
    for index in 0..length {
        let left = a.get(index).copied().unwrap_or_else(zero);
        let right = b.get(index).copied().unwrap_or_else(zero);
        out.push(interval_sub(left, right));
    }
    out
}

/// The interval scaling of a Bernstein polynomial by a scalar.
fn poly_scale(coefficients: &[Interval], factor: f64) -> Vec<Interval> {
    coefficients
        .iter()
        .map(|coefficient| interval_scale(*coefficient, factor))
        .collect()
}

/// The first-derivative Bernstein coefficients `n (c_{i+1} - c_i)`.
fn derivative(coefficients: &[Interval]) -> Vec<Interval> {
    if coefficients.len() <= 1 {
        return vec![zero()];
    }
    let degree = (coefficients.len() - 1) as f64;
    let mut out = Vec::with_capacity(coefficients.len() - 1);
    for index in 0..coefficients.len() - 1 {
        let difference = interval_sub(coefficients[index + 1], coefficients[index]);
        out.push(interval_scale(difference, degree));
    }
    out
}

/// Restricts a Bernstein polynomial on `[0, 1]` to the sub-span `[u0, u1]`,
/// returning its Bernstein coefficients there (de Casteljau, interval-valued).
fn restrict(coefficients: &[Interval], u0: f64, u1: f64) -> Vec<Interval> {
    let (_, right) = split(coefficients, u0);
    if u1 >= 1.0 || u0 >= 1.0 {
        return right;
    }
    let reparameterized = (u1 - u0) / (1.0 - u0);
    let (left, _) = split(&right, reparameterized);
    left
}

/// Splits a Bernstein polynomial at `t in [0, 1]` into the `[0, t]` and
/// `[t, 1]` coefficient lists (de Casteljau, interval-valued).
fn split(coefficients: &[Interval], t: f64) -> (Vec<Interval>, Vec<Interval>) {
    let degree = coefficients.len() - 1;
    let complement = [next_down(1.0 - t), next_up(1.0 - t)];
    let split_point = point(t);
    let mut column = coefficients.to_vec();
    let mut left = Vec::with_capacity(degree + 1);
    let mut right = Vec::with_capacity(degree + 1);
    left.push(column[0]);
    right.push(column[degree]);
    for _ in 0..degree {
        let mut next = Vec::with_capacity(column.len() - 1);
        for index in 0..column.len() - 1 {
            let lower = interval_mul(column[index], complement);
            let upper = interval_mul(column[index + 1], split_point);
            next.push(interval_add(lower, upper));
        }
        column = next;
        left.push(column[0]);
        right.push(column[column.len() - 1]);
    }
    right.reverse();
    (left, right)
}

/// The outward-rounded convex hull of a coefficient list: `[min lo, max hi]`.
fn hull(coefficients: &[Interval]) -> Interval {
    let lo = coefficients
        .iter()
        .map(|interval| interval[0])
        .fold(f64::INFINITY, f64::min);
    let hi = coefficients
        .iter()
        .map(|interval| interval[1])
        .fold(f64::NEG_INFINITY, f64::max);
    [next_down(lo), next_up(hi)]
}

/// The exact binomial coefficient `C(n, k)` as an `f64` (small degrees only).
fn binomial(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut accumulator: u128 = 1;
    for index in 0..k {
        accumulator = accumulator * (n - index) as u128 / (index + 1) as u128;
    }
    accumulator as f64
}
