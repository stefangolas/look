#![deny(clippy::unwrap_used)]

//! RZ-40b: the B-spline + rational carrier.
//!
//! A [`CarrierClass::Spline`](super::CarrierClass::Spline) face reaches R2 with
//! the [`RationalNet`](super::nary::RationalNet) R1 authored beside its polygon
//! loop (RZ-39); the carrier evaluates that net directly. Boundaries minted
//! before the net was carried still determine the degree-`(1, 1)`
//! tensor-product Bezier patch of their four loop corners. Either way the
//! rational tensor-product machinery below is the carrier's evaluation input.
//!
//! The four carrier operations are certified, never sampled:
//!
//! * [`RationalPatch::eval`] / [`RationalPatch::jet`] evaluate the rational
//!   patch in homogeneous coordinates; the denominator is certified one-signed
//!   at admission, so a division by a vanishing weight polynomial is refused
//!   ([`RefusalKind::WeightDegenerate`]) rather than silently dividing by zero.
//! * [`RationalPatch::enclose`] restricts the Bernstein net to the requested
//!   parameter box and returns the convex hull of the restricted net (valid for
//!   a rational patch with a certified one-signed denominator), outward-rounded
//!   by one ulp.
//! * [`BSplineCarrier::invert`] certifies a transverse root with a Krawczyk
//!   inclusion test; an unresolved pair is a typed refusal, never a guessed
//!   chart.
//!
//! Rational admission follows the adjudicated P1 rule. A denominator polynomial
//! with a zero in the patch domain is the obstruction: the patch is admitted
//! only when a Bernstein subdivision certifies `inf |W| > 0`. A net whose
//! certified sign is negative is normalized by multiplying every weight by
//! `-1` (the homogeneous coordinates change by the same factor, so the Euclidean
//! surface is unchanged). Mixed-sign sub-nets that cannot be separated are
//! refused as [`RefusalKind::WeightDegenerate`].

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};
use truck_epistemics::P2Grade;

use super::super::arrangement::exclusion::{ComponentWitness, ExclusionOracle, ResidueCause};
use super::{
    not_built, Carrier, CarrierClass, CarrierFamily, CarrierJet, CertifiedTraceChain, ClaimVerdict,
    ConstructionGrade, FaceIncidencePair, FaceParam, FaceRef, GraphCell, IntersectionCover,
    LeafSolid, ParameterizedRootWitness, RegularChart, TraceFailure, UniformKrawczykData,
    UniquenessWitness, CARRIER_LINK,
};

/// World-space AABB enclosure paired with its epistemic construction grade.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GradedEnclosure {
    pub(crate) bounds: [[f64; 3]; 2],
    pub(crate) grade: P2Grade,
}

std::thread_local! {
    static ENCLOSURE_SCOPE_GRADES: std::cell::RefCell<Vec<ConstructionGrade>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn record_enclosure_grade(grade: &P2Grade) {
    ENCLOSURE_SCOPE_GRADES.with(|stack| {
        if let Some(top) = stack.borrow_mut().last_mut() {
            top.join(grade, 0.0);
        }
    });
}

/// Runs `f` inside a scoped enclosure-grade tracker, returning `(result, grade)`
/// where `grade` downgrades to `FloatDecided` if any `RationalPatch::enclose`
/// fell back to the 1-ULP hull during `f`.
#[allow(dead_code)]
pub(crate) fn with_enclosure_grade_scope<R>(f: impl FnOnce() -> R) -> (R, ConstructionGrade) {
    struct ScopeGuard;
    impl Drop for ScopeGuard {
        fn drop(&mut self) {
            ENCLOSURE_SCOPE_GRADES.with(|stack| {
                let _ = stack.borrow_mut().pop();
            });
        }
    }
    ENCLOSURE_SCOPE_GRADES.with(|stack| {
        stack.borrow_mut().push(ConstructionGrade::CERTIFIED);
    });
    let _guard = ScopeGuard;
    let out = f();
    let grade = ENCLOSURE_SCOPE_GRADES.with(|stack| {
        stack
            .borrow()
            .last()
            .cloned()
            .unwrap_or(ConstructionGrade::CERTIFIED)
    });
    (out, grade)
}

/// The subdivision depth used to certify the rational denominator's sign.
const WEIGHT_SIGN_DEPTH: u32 = 6;

/// One interval `[lo, hi]` with outward-rounded arithmetic.
type Iv = [f64; 2];

/// The interval value and first derivatives of a patch over a parameter box.
struct IntervalJet {
    value: [Iv; 3],
    du: [Iv; 3],
    dv: [Iv; 3],
}

/// The outward-rounded interval sum.
fn iv_add(a: Iv, b: Iv) -> Iv {
    [(a[0] + b[0]).next_down(), (a[1] + b[1]).next_up()]
}

/// The downward-rounded interval difference.
fn iv_sub(a: Iv, b: Iv) -> Iv {
    [(a[0] - b[1]).next_down(), (a[1] - b[0]).next_up()]
}

/// The outward-rounded interval product.
fn iv_mul(a: Iv, b: Iv) -> Iv {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [lo.next_down(), hi.next_up()]
}

/// The outward-rounded interval quotient; `None` when the divisor straddles
/// zero.
fn iv_div(a: Iv, b: Iv) -> Option<Iv> {
    if b[0] <= 0.0 && b[1] >= 0.0 {
        return None;
    }
    let quotients = [a[0] / b[0], a[0] / b[1], a[1] / b[0], a[1] / b[1]];
    let lo = quotients.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = quotients.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some([lo.next_down(), hi.next_up()])
}

/// The exact interval negation.
fn iv_neg(a: Iv) -> Iv {
    [-a[1], -a[0]]
}

/// Whether the interval contains zero.
fn iv_contains_zero(a: Iv) -> bool {
    a[0] <= 0.0 && a[1] >= 0.0
}

/// Whether the interval is finite.
fn iv_finite(a: Iv) -> bool {
    a[0].is_finite() && a[1].is_finite()
}

/// The interval midpoint.
fn iv_center(a: Iv) -> f64 {
    0.5 * (a[0] + a[1])
}

/// The largest absolute value in the interval.
fn iv_sup(a: Iv) -> f64 {
    a[0].abs().max(a[1].abs())
}

/// Whether `inner` lies strictly inside `outer`.
fn iv_inside(inner: Iv, outer: Iv) -> bool {
    inner[0] > outer[0] && inner[1] < outer[1]
}

/// The binomial coefficient `C(n, k)` for small `n`.
fn binomial(n: usize, k: usize) -> f64 {
    let k = k.min(n - k);
    let mut value = 1.0;
    for i in 0..k {
        value = value * (n - i) as f64 / (i + 1) as f64;
    }
    value
}

/// The Bernstein basis of `degree` at `t`.
fn bernstein(degree: usize, t: f64) -> Vec<f64> {
    let complement = 1.0 - t;
    (0..=degree)
        .map(|i| binomial(degree, i) * t.powi(i as i32) * complement.powi((degree - i) as i32))
        .collect()
}

/// The largest degree whose bases `homogeneous` keeps on the stack.
const STACK_DEGREE: usize = 15;

/// `bernstein(degree, t)` written into `out[..=degree]`, element for element.
fn bernstein_fill(degree: usize, t: f64, out: &mut [f64]) {
    let complement = 1.0 - t;
    for (i, slot) in out.iter_mut().enumerate().take(degree + 1) {
        *slot = binomial(degree, i) * t.powi(i as i32) * complement.powi((degree - i) as i32);
    }
}

/// `bernstein_derivative(degree, t)` written into `out[..=degree]`, element
/// for element; `scratch` holds the degree-1 basis.
fn bernstein_derivative_fill(degree: usize, t: f64, scratch: &mut [f64], out: &mut [f64]) {
    if degree == 0 {
        if let Some(first) = out.first_mut() {
            *first = 0.0;
        }
        return;
    }
    bernstein_fill(degree - 1, t, scratch);
    let scale = degree as f64;
    // B'_i = n (B_{i-1} - B_i) over the degree-1 basis, zero outside 0..degree.
    let lower = scratch.iter().copied().take(degree);
    let shifted = std::iter::once(0.0).chain(lower.clone());
    let unshifted = lower.chain(std::iter::once(0.0));
    for (slot, (left, right)) in out.iter_mut().zip(shifted.zip(unshifted)) {
        *slot = scale * (left - right);
    }
}

/// The derivative of the Bernstein basis of `degree` with respect to `t`.
fn bernstein_derivative(degree: usize, t: f64) -> Vec<f64> {
    if degree == 0 {
        return vec![0.0];
    }
    let lower = bernstein(degree - 1, t);
    let scale = degree as f64;
    (0..=degree)
        .map(|i| {
            let left = if i == 0 { 0.0 } else { lower[i - 1] };
            let right = if i == degree { 0.0 } else { lower[i] };
            scale * (left - right)
        })
        .collect()
}

/// The interval Bernstein basis of `degree` over the parameter interval `t`.
fn bernstein_interval(degree: usize, t: Iv) -> Vec<Iv> {
    if degree == 0 {
        return vec![[1.0, 1.0]];
    }
    let mut basis = vec![[0.0, 0.0]; degree + 1];
    for i in 0..=degree {
        let coefficient = binomial(degree, i);
        let mut term = [coefficient, coefficient];
        for _ in 0..i {
            term = iv_mul(term, t);
        }
        for _ in 0..(degree - i) {
            term = iv_mul(term, iv_sub([1.0, 1.0], t));
        }
        basis[i] = term;
    }
    basis
}

/// The derivative of the interval Bernstein basis over `t`.
fn bernstein_interval_derivative(degree: usize, t: Iv) -> Vec<Iv> {
    if degree == 0 {
        return vec![[0.0, 0.0]];
    }
    let lower = bernstein_interval(degree - 1, t);
    let scale = degree as f64;
    (0..=degree)
        .map(|i| {
            let left = if i == 0 { [0.0, 0.0] } else { lower[i - 1] };
            let right = if i == degree { [0.0, 0.0] } else { lower[i] };
            let coefficient = [scale, scale];
            iv_mul(coefficient, iv_sub(left, right))
        })
        .collect()
}

/// One tensor-product rational Bezier patch over `[0, 1]^2`.
///
/// The control net is stored in homogeneous coordinates internally. Weights are
/// normalized to a certified positive sign at construction, so the denominator
/// `W(u, v)` is strictly positive over the whole domain.
#[derive(Clone, Debug)]
pub struct RationalPatch {
    degree_u: usize,
    degree_v: usize,
    points: Vec<[f64; 3]>,
    weights: Vec<f64>,
    margin: f64,
}

impl RationalPatch {
    /// Builds a rational patch from a tensor-product control net.
    ///
    /// `points` and `weights` are ordered `i + (degree_u + 1) * j` (the `u`
    /// index varies fastest). The denominator is admitted only when a
    /// Bernstein subdivision certifies it strictly one-signed over the domain.
    /// A certified negative denominator is normalized by negating every weight.
    pub fn new(
        points: Vec<[f64; 3]>,
        weights: Vec<f64>,
        degree_u: usize,
        degree_v: usize,
    ) -> Result<Self, Cause> {
        let expected = (degree_u + 1) * (degree_v + 1);
        if points.len() != expected || weights.len() != expected {
            return Err(uncertifiable(
                RefusalKind::NotBuilt {
                    link: CARRIER_LINK.to_string(),
                },
                Backing::NotBuilt,
                "the control net shape does not match the patch degree",
            ));
        }
        if points
            .iter()
            .flat_map(|point| point.iter())
            .any(|coordinate| !coordinate.is_finite())
            || weights.iter().any(|weight| !weight.is_finite())
        {
            return Err(uncertifiable(
                RefusalKind::NonFinite,
                Backing::Disproven,
                "the control net carries a non-finite coordinate",
            ));
        }
        if weights.iter().all(|weight| *weight == 0.0) {
            return Err(weight_degenerate(
                "the rational denominator is identically zero",
            ));
        }
        let (sign, margin) = certify_weight_sign(&weights, degree_u, degree_v, WEIGHT_SIGN_DEPTH)?;
        let mut weights = weights;
        if sign < 0 {
            for weight in &mut weights {
                *weight = -*weight;
            }
        }
        Ok(Self {
            degree_u,
            degree_v,
            points,
            weights,
            margin,
        })
    }

    /// The certified lower bound of the (positive) denominator over the domain.
    pub fn denominator_margin(&self) -> f64 {
        self.margin
    }

    /// The patch degrees `(u, v)`.
    pub fn degrees(&self) -> (usize, usize) {
        (self.degree_u, self.degree_v)
    }

    /// Evaluates the patch at `(u, v)`.
    pub fn eval(&self, u: f64, v: f64) -> Result<[f64; 3], Cause> {
        if !u.is_finite() || !v.is_finite() {
            return Err(uncertifiable(
                RefusalKind::NonFinite,
                Backing::Disproven,
                "the face parameter is not finite",
            ));
        }
        let (homogeneous, _, _, denominator, _, _) = self.homogeneous(u, v);
        let [x, y, z] = homogeneous;
        if !denominator.is_finite() || denominator <= 0.0 {
            return Err(weight_degenerate(
                "the rational denominator is not certified positive at the parameter",
            ));
        }
        Ok([x / denominator, y / denominator, z / denominator])
    }

    /// Evaluates the patch and its two first partial derivatives at `(u, v)`.
    pub fn jet(&self, u: f64, v: f64) -> Result<([f64; 3], [f64; 3], [f64; 3]), Cause> {
        if !u.is_finite() || !v.is_finite() {
            return Err(uncertifiable(
                RefusalKind::NonFinite,
                Backing::Disproven,
                "the face parameter is not finite",
            ));
        }
        let (homogeneous, du, dv, denominator, denominator_u, denominator_v) =
            self.homogeneous(u, v);
        if !denominator.is_finite() || denominator <= 0.0 {
            return Err(weight_degenerate(
                "the rational denominator is not certified positive at the parameter",
            ));
        }
        let square = denominator * denominator;
        let point = [
            homogeneous[0] / denominator,
            homogeneous[1] / denominator,
            homogeneous[2] / denominator,
        ];
        let derivative_u = [
            (du[0] * denominator - homogeneous[0] * denominator_u) / square,
            (du[1] * denominator - homogeneous[1] * denominator_u) / square,
            (du[2] * denominator - homogeneous[2] * denominator_u) / square,
        ];
        let derivative_v = [
            (dv[0] * denominator - homogeneous[0] * denominator_v) / square,
            (dv[1] * denominator - homogeneous[1] * denominator_v) / square,
            (dv[2] * denominator - homogeneous[2] * denominator_v) / square,
        ];
        Ok((point, derivative_u, derivative_v))
    }

    /// The homogeneous value, its two derivatives, and the denominator (with
    /// derivatives) at `(u, v)`.
    fn homogeneous(&self, u: f64, v: f64) -> ([f64; 3], [f64; 3], [f64; 3], f64, f64, f64) {
        if self.degree_u <= STACK_DEGREE && self.degree_v <= STACK_DEGREE {
            // The same basis values the Vec path computes, on the stack: the
            // Newton search evaluated this ~10^9 times per row through the
            // heap allocator, which serialized the solver threads.
            let mut basis_u = [0.0; STACK_DEGREE + 1];
            let mut basis_v = [0.0; STACK_DEGREE + 1];
            let mut derivative_u = [0.0; STACK_DEGREE + 1];
            let mut derivative_v = [0.0; STACK_DEGREE + 1];
            let mut scratch = [0.0; STACK_DEGREE + 1];
            bernstein_fill(self.degree_u, u, &mut basis_u);
            bernstein_fill(self.degree_v, v, &mut basis_v);
            bernstein_derivative_fill(self.degree_u, u, &mut scratch, &mut derivative_u);
            bernstein_derivative_fill(self.degree_v, v, &mut scratch, &mut derivative_v);
            return self.homogeneous_sum(&basis_u, &basis_v, &derivative_u, &derivative_v);
        }
        let basis_u = bernstein(self.degree_u, u);
        let basis_v = bernstein(self.degree_v, v);
        let derivative_u = bernstein_derivative(self.degree_u, u);
        let derivative_v = bernstein_derivative(self.degree_v, v);
        self.homogeneous_sum(&basis_u, &basis_v, &derivative_u, &derivative_v)
    }

    /// The tensor-product sums of `homogeneous` over given basis values.
    fn homogeneous_sum(
        &self,
        basis_u: &[f64],
        basis_v: &[f64],
        derivative_u: &[f64],
        derivative_v: &[f64],
    ) -> ([f64; 3], [f64; 3], [f64; 3], f64, f64, f64) {
        let mut value = [0.0; 3];
        let mut value_u = [0.0; 3];
        let mut value_v = [0.0; 3];
        let mut weight = 0.0;
        let mut weight_u = 0.0;
        let mut weight_v = 0.0;
        for j in 0..=self.degree_v {
            for i in 0..=self.degree_u {
                let index = i + (self.degree_u + 1) * j;
                let point = self.points[index];
                let coefficient = self.weights[index];
                let bu = basis_u[i];
                let bv = basis_v[j];
                let du = derivative_u[i];
                let dv = derivative_v[j];
                weight += coefficient * bu * bv;
                weight_u += coefficient * du * bv;
                weight_v += coefficient * bu * dv;
                for axis in 0..3 {
                    value[axis] += coefficient * point[axis] * bu * bv;
                    value_u[axis] += coefficient * point[axis] * du * bv;
                    value_v[axis] += coefficient * point[axis] * bu * dv;
                }
            }
        }
        (value, value_u, value_v, weight, weight_u, weight_v)
    }

    /// The homogeneous numerator coordinates and denominator of the patch at
    /// one parameter point, when the denominator is certified positive there.
    /// This is the fixed-point half of the TT-1B restricted-root system.
    pub(crate) fn homogeneous_at(&self, u: f64, v: f64) -> Option<([f64; 3], f64)> {
        if !u.is_finite() || !v.is_finite() {
            return None;
        }
        let (value, _, _, weight, _, _) = self.homogeneous(u, v);
        if !weight.is_finite() || weight <= 0.0 || value.iter().any(|entry| !entry.is_finite()) {
            return None;
        }
        Some((value, weight))
    }

    /// The homogeneous numerator coordinates and denominator along one boundary
    /// edge, as Bernstein coefficient sequences in the edge's free parameter.
    /// `axis` is the fixed face parameter (`0` or `1`); `side` selects its lower
    /// (`-1`, value `0`) or upper (`+1`, value `1`) boundary. At a boundary the
    /// fixed parameter's Bernstein basis collapses to one control row, so the
    /// restricted homogeneous system is exactly that row, never a sample.
    pub(crate) fn edge_homogeneous(
        &self,
        axis: usize,
        side: i8,
    ) -> Option<([Vec<f64>; 3], Vec<f64>)> {
        if axis > 1 || (side != -1 && side != 1) {
            return None;
        }
        let stride = self.degree_u + 1;
        let indices: Vec<usize> = if axis == 0 {
            let row = if side < 0 { 0 } else { self.degree_u };
            (0..=self.degree_v)
                .map(|column| row + stride * column)
                .collect()
        } else {
            let column = if side < 0 { 0 } else { self.degree_v };
            (0..=self.degree_u)
                .map(|row| row + stride * column)
                .collect()
        };
        let count = indices.len();
        let mut numerator: [Vec<f64>; 3] = [
            Vec::with_capacity(count),
            Vec::with_capacity(count),
            Vec::with_capacity(count),
        ];
        let mut denominator = Vec::with_capacity(count);
        for index in indices {
            let point = *self.points.get(index)?;
            let weight = *self.weights.get(index)?;
            denominator.push(weight);
            for coordinate in 0..3 {
                numerator[coordinate].push(weight * point[coordinate]);
            }
        }
        Some((numerator, denominator))
    }

    /// A certified outward-rounded world enclosure of the patch over the
    /// parameter box `[u0, u1] x [v0, v1]`, verifying strictly positive
    /// rational weights across the restricted sub-net. When the interval
    /// positive-weight check fails, falls back to the 1-ULP widened hull and
    /// honestly grades the result `P2Grade::FloatDecided` (also recorded into
    /// any active enclosure-grade scope and dlog/witness).
    pub(crate) fn enclose_graded(
        &self,
        u0: f64,
        u1: f64,
        v0: f64,
        v1: f64,
    ) -> Result<GradedEnclosure, Cause> {
        if !u0.is_finite()
            || !u1.is_finite()
            || !v0.is_finite()
            || !v1.is_finite()
            || u0 > u1
            || v0 > v1
        {
            return Err(uncertifiable(
                RefusalKind::NonFinite,
                Backing::Disproven,
                "the enclosure domain is not a finite ordered box",
            ));
        }
        if let Some(net) = self.interval_euclidean_points([u0, u1], [v0, v1]) {
            if !net.is_empty() {
                let mut low = [f64::INFINITY; 3];
                let mut high = [f64::NEG_INFINITY; 3];
                for point in &net {
                    for axis in 0..3 {
                        low[axis] = low[axis].min(point[axis][0]);
                        high[axis] = high[axis].max(point[axis][1]);
                    }
                }
                return Ok(GradedEnclosure {
                    bounds: [low, high],
                    grade: P2Grade::Certified,
                });
            }
        }
        // Build-first fallback when outward-rounded interval restriction
        // cannot certify positive weights: enclose the restricted net hull
        // widened by 1 ULP rather than turning working curved patches into refusals,
        // while honestly downgrading the enclosure grade to FloatDecided.
        let net = self.restrict([u0, u1], [v0, v1]);
        if net.is_empty() {
            return Err(uncertifiable(
                RefusalKind::ChartExhausted,
                Backing::Inconclusive,
                "the restricted Bernstein net is empty",
            ));
        }
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for point in &net {
            for axis in 0..3 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
        for axis in 0..3 {
            low[axis] = low[axis].next_down();
            high[axis] = high[axis].next_up();
        }
        super::witness::event("r2", "enclosure_hull_fallback"); // @witness(r2.enclosure_hull_fallback)
        super::dlog::record("R2", "enclosure_hull_fallback")
            .outcome("float_decided")
            .text(|| {
                format!("interval positive-weight check failed over [{u0}, {u1}] x [{v0}, {v1}]")
            })
            .emit();
        record_enclosure_grade(&P2Grade::FloatDecided);
        Ok(GradedEnclosure {
            bounds: [low, high],
            grade: P2Grade::FloatDecided,
        })
    }

    /// World-space enclosure of the patch over `[u0, u1] x [v0, v1]`, forwarding
    /// any fallback downgrade into the active scoped enclosure-grade tracker.
    pub fn enclose(&self, u0: f64, u1: f64, v0: f64, v1: f64) -> Result<[[f64; 3]; 2], Cause> {
        self.enclose_graded(u0, u1, v0, v1).map(|g| g.bounds)
    }

    /// The restricted homogeneous interval control net over `[u0, u1] x
    /// [v0, v1]`, built with outward-rounded de Casteljau splits. The split
    /// parameters are enclosed by outward-rounded interval arithmetic so a
    /// rounded parameter map still covers the requested box, including its
    /// upper face. This is the interval form of the RZ-73 sub-net hull, not
    /// the natural Bernstein-basis extension.
    fn restricted_homogeneous_interval(&self, u: [f64; 2], v: [f64; 2]) -> Option<Vec<[Iv; 4]>> {
        if !u[0].is_finite()
            || !u[1].is_finite()
            || !v[0].is_finite()
            || !v[1].is_finite()
            || u[0] > u[1]
            || v[0] > v[1]
        {
            return None;
        }
        let mut net: Vec<[Iv; 4]> = self
            .points
            .iter()
            .copied()
            .zip(self.weights.iter().copied())
            .map(|(point, weight)| {
                let homogeneous = |coordinate: f64| {
                    let product = coordinate * weight;
                    [product.next_down(), product.next_up()]
                };
                [
                    homogeneous(point[0]),
                    homogeneous(point[1]),
                    homogeneous(point[2]),
                    [weight, weight],
                ]
            })
            .collect();
        if u[0] > 0.0 {
            let t = [u[0].next_down(), u[0].next_up()];
            let (_, right) = split_u_interval(&net, self.degree_u, self.degree_v, t);
            net = right;
        }
        if u[1] < 1.0 {
            let t = mapped_split(u[0], u[1]);
            let (left, _) = split_u_interval(&net, self.degree_u, self.degree_v, t);
            net = left;
        }
        if v[0] > 0.0 {
            let t = [v[0].next_down(), v[0].next_up()];
            let (_, right) = split_v_interval(&net, self.degree_u, self.degree_v, t);
            net = right;
        }
        if v[1] < 1.0 {
            let t = mapped_split(v[0], v[1]);
            let (left, _) = split_v_interval(&net, self.degree_u, self.degree_v, t);
            net = left;
        }
        Some(net)
    }

    /// The four homogeneous interval coefficient nets `[Nx, Ny, Nz, W]` of the
    /// patch restricted to the parameter box.
    fn interval_restricted_values(&self, u: [f64; 2], v: [f64; 2]) -> Option<Vec<Vec<Vec<Iv>>>> {
        let net = self.restricted_homogeneous_interval(u, v)?;
        let rows = self.degree_u + 1;
        let cols = self.degree_v + 1;
        let mut values: Vec<Vec<Vec<Iv>>> =
            (0..4).map(|_| vec![vec![[0.0, 0.0]; cols]; rows]).collect();
        for j in 0..cols {
            for i in 0..rows {
                if let Some(point) = net.get(i + (self.degree_u + 1) * j) {
                    for component in 0..4 {
                        if let Some(row) = values
                            .get_mut(component)
                            .and_then(|matrix| matrix.get_mut(i))
                        {
                            if let Some(slot) = row.get_mut(j) {
                                *slot = point[component];
                            }
                        }
                    }
                }
            }
        }
        Some(values)
    }

    /// A certified world enclosure of the patch over the parameter box, from
    /// the outward-rounded restricted sub-net. Each control numerator interval
    /// is divided by its (positive) weight interval; the hull of those values
    /// contains the rational image.
    /// The outward-rounded Euclidean control points of the sub-net over
    /// `[u0, u1] x [v0, v1]`, row-major (`i * (degree_v + 1) + j`); `None`
    /// unless every weight is certified positive.
    fn interval_euclidean_points(&self, u: [f64; 2], v: [f64; 2]) -> Option<Vec<[Iv; 3]>> {
        let values = self.interval_restricted_values(u, v)?;
        let rows = self.degree_u + 1;
        let cols = self.degree_v + 1;
        let mut points = Vec::with_capacity(rows * cols);
        for i in 0..rows {
            for j in 0..cols {
                let weight = *values.get(3)?.get(i)?.get(j)?;
                if !(weight[0] > 0.0) || !iv_finite(weight) {
                    return None;
                }
                let mut point = [[0.0, 0.0]; 3];
                for axis in 0..3 {
                    let value = iv_div(*values.get(axis)?.get(i)?.get(j)?, weight)?;
                    if !iv_finite(value) {
                        return None;
                    }
                    point[axis] = value;
                }
                points.push(point);
            }
        }
        Some(points)
    }

    /// The interval-midpoint corners `p00, p10, p01, p11` of a net from
    /// `interval_euclidean_points`.
    fn net_corners(&self, net: &[[Iv; 3]]) -> Option<[[f64; 3]; 4]> {
        let cols = self.degree_v + 1;
        let last_row = self.degree_u * cols;
        let mid = |index: usize| {
            net.get(index).map(|point| {
                [
                    0.5 * (point[0][0] + point[0][1]),
                    0.5 * (point[1][0] + point[1][1]),
                    0.5 * (point[2][0] + point[2][1]),
                ]
            })
        };
        Some([
            mid(0)?,
            mid(last_row)?,
            mid(cols - 1)?,
            mid(last_row + cols - 1)?,
        ])
    }

    /// A sound world box of the patch over `[u0,u1] x [v0,v1]` (either range
    /// may be degenerate): the outward-rounded interval hull of the restricted
    /// rational net, `None` unless every weight is certified positive.
    pub(crate) fn sound_box(&self, u: [f64; 2], v: [f64; 2]) -> Option<[[f64; 3]; 2]> {
        let hull = self.interval_euclidean_hull(u, v)?;
        Some([
            [hull[0][0], hull[1][0], hull[2][0]],
            [hull[0][1], hull[1][1], hull[2][1]],
        ])
    }

    /// The patch of a single-span (Bezier) rational surface over `[0, 1]^2`:
    /// `None` when either knot vector has an interior knot or does not run
    /// from 0 to 1, so the parameterization is exactly the surface's own.
    pub(crate) fn from_bezier_nurbs(
        surface: &truck_geometry::prelude::NurbsSurface<truck_base::cgmath64::Vector4>,
    ) -> Option<Self> {
        let (knots_u, knots_v) = surface.knot_vecs();
        let degree_u = surface.udegree();
        let degree_v = surface.vdegree();
        let bezier = |knots: &truck_geometry::prelude::KnotVec, degree: usize| {
            knots.len() == 2 * (degree + 1)
                && (0..=degree).all(|index| knots[index] == 0.0)
                && (degree + 1..2 * (degree + 1)).all(|index| knots[index] == 1.0)
        };
        if !bezier(knots_u, degree_u) || !bezier(knots_v, degree_v) {
            return None;
        }
        let rows = surface.control_points();
        if rows.len() != degree_u + 1 || rows.iter().any(|row| row.len() != degree_v + 1) {
            return None;
        }
        // The patch's net is u-fastest (`index = i + (degree_u + 1) * j`,
        // see `homogeneous_sum`); truck's rows are `control_points[i][j]`.
        let mut points = Vec::with_capacity((degree_u + 1) * (degree_v + 1));
        let mut weights = Vec::with_capacity((degree_u + 1) * (degree_v + 1));
        for j in 0..=degree_v {
            for row in rows {
                let point = row.get(j)?;
                if !(point.w > 0.0) {
                    return None;
                }
                points.push([point.x / point.w, point.y / point.w, point.z / point.w]);
                weights.push(point.w);
            }
        }
        Self::new(points, weights, degree_u, degree_v).ok()
    }

    fn interval_euclidean_hull(&self, u: [f64; 2], v: [f64; 2]) -> Option<[[f64; 2]; 3]> {
        let values = self.interval_restricted_values(u, v)?;
        let rows = self.degree_u + 1;
        let cols = self.degree_v + 1;
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for i in 0..rows {
            for j in 0..cols {
                let weight = *values.get(3)?.get(i)?.get(j)?;
                if !(weight[0] > 0.0) || !iv_finite(weight) {
                    return None;
                }
                for axis in 0..3 {
                    let coefficient = *values.get(axis)?.get(i)?.get(j)?;
                    let value = iv_div(coefficient, weight)?;
                    if !iv_finite(value) {
                        return None;
                    }
                    low[axis] = low[axis].min(value[0]);
                    high[axis] = high[axis].max(value[1]);
                }
            }
        }
        Some([[low[0], high[0]], [low[1], high[1]], [low[2], high[2]]])
    }

    /// Restricts the patch to a parameter box, returning the Euclidean control
    /// net of the sub-patch. The rational surface over the box lies in this
    /// net's convex hull (the denominator is certified positive).
    #[allow(dead_code)]
    fn restrict(&self, u: [f64; 2], v: [f64; 2]) -> Vec<[f64; 3]> {
        let degree_u = self.degree_u;
        let degree_v = self.degree_v;
        let mut net: Vec<([f64; 3], f64)> = self
            .points
            .iter()
            .copied()
            .zip(self.weights.iter().copied())
            .map(|(point, weight)| {
                (
                    [point[0] * weight, point[1] * weight, point[2] * weight],
                    weight,
                )
            })
            .collect();
        if u[0] > 0.0 {
            let (_, right) = split_u(&net, degree_u, degree_v, u[0]);
            net = right;
        }
        if u[1] < 1.0 {
            let width = 1.0 - u[0];
            let split = if width > 0.0 {
                (u[1] - u[0]) / width
            } else {
                0.0
            };
            let (left, _) = split_u(&net, degree_u, degree_v, split);
            net = left;
        }
        if v[0] > 0.0 {
            let (_, right) = split_v(&net, degree_u, degree_v, v[0]);
            net = right;
        }
        if v[1] < 1.0 {
            let width = 1.0 - v[0];
            let split = if width > 0.0 {
                (v[1] - v[0]) / width
            } else {
                0.0
            };
            let (left, _) = split_v(&net, degree_u, degree_v, split);
            net = left;
        }
        net.into_iter()
            .filter_map(|(point, weight)| {
                if weight.is_finite() && weight > 0.0 {
                    Some([point[0] / weight, point[1] / weight, point[2] / weight])
                } else {
                    None
                }
            })
            .collect()
    }

    /// The interval value of the patch and its two derivatives over a
    /// parameter box, in homogeneous coordinates.
    fn interval_jet(&self, u: Iv, v: Iv) -> Option<IntervalJet> {
        let basis_u = bernstein_interval(self.degree_u, u);
        let basis_v = bernstein_interval(self.degree_v, v);
        let derivative_u = bernstein_interval_derivative(self.degree_u, u);
        let derivative_v = bernstein_interval_derivative(self.degree_v, v);
        let mut value = [[0.0, 0.0]; 3];
        let mut value_u = [[0.0, 0.0]; 3];
        let mut value_v = [[0.0, 0.0]; 3];
        let mut weight = [0.0, 0.0];
        let mut weight_u = [0.0, 0.0];
        let mut weight_v = [0.0, 0.0];
        for j in 0..=self.degree_v {
            for i in 0..=self.degree_u {
                let index = i + (self.degree_u + 1) * j;
                let point = self.points[index];
                let coefficient = [self.weights[index], self.weights[index]];
                let bu = basis_u[i];
                let bv = basis_v[j];
                let du = derivative_u[i];
                let dv = derivative_v[j];
                weight = iv_add(weight, iv_mul(coefficient, iv_mul(bu, bv)));
                weight_u = iv_add(weight_u, iv_mul(coefficient, iv_mul(du, bv)));
                weight_v = iv_add(weight_v, iv_mul(coefficient, iv_mul(bu, dv)));
                for axis in 0..3 {
                    let coordinate = [point[axis], point[axis]];
                    let homogeneous = iv_mul(coefficient, coordinate);
                    value[axis] = iv_add(value[axis], iv_mul(homogeneous, iv_mul(bu, bv)));
                    value_u[axis] = iv_add(value_u[axis], iv_mul(homogeneous, iv_mul(du, bv)));
                    value_v[axis] = iv_add(value_v[axis], iv_mul(homogeneous, iv_mul(bu, dv)));
                }
            }
        }
        if !iv_finite(weight) {
            return None;
        }
        // The Bernstein basis is non-negative, but outward rounding of a zero
        // endpoint produces a tiny negative lower bound (e.g. `-9.4e-323`).
        // The denominator's sign is already certified over the whole patch by
        // `margin`, so clip the computed lower bound up to that certified
        // positive value instead of rejecting the whole box as sign-indefinite.
        let lower = weight[0].max(self.margin);
        if !(lower > 0.0) || lower > weight[1] {
            return None;
        }
        let weight = [lower, weight[1]];
        let square = iv_mul(weight, weight);
        let mut result = IntervalJet {
            value: [[0.0, 0.0]; 3],
            du: [[0.0, 0.0]; 3],
            dv: [[0.0, 0.0]; 3],
        };
        for axis in 0..3 {
            result.value[axis] = iv_div(value[axis], weight)?;
            result.du[axis] = iv_div(
                iv_sub(iv_mul(value_u[axis], weight), iv_mul(value[axis], weight_u)),
                square,
            )?;
            result.dv[axis] = iv_div(
                iv_sub(iv_mul(value_v[axis], weight), iv_mul(value[axis], weight_v)),
                square,
            )?;
        }
        let finite = result
            .value
            .iter()
            .chain(result.du.iter())
            .chain(result.dv.iter())
            .all(|interval| iv_finite(*interval));
        if finite {
            Some(result)
        } else {
            None
        }
    }
}

/// Splits a control net at parameter `t` in the `u` direction.
fn split_u(
    net: &[([f64; 3], f64)],
    degree_u: usize,
    degree_v: usize,
    t: f64,
) -> (Vec<([f64; 3], f64)>, Vec<([f64; 3], f64)>) {
    let mut left = vec![([0.0; 3], 0.0); net.len()];
    let mut right = vec![([0.0; 3], 0.0); net.len()];
    for j in 0..=degree_v {
        let mut column: Vec<([f64; 3], f64)> = (0..=degree_u)
            .filter_map(|i| net.get(i + (degree_u + 1) * j).copied())
            .collect();
        let mut left_column = vec![([0.0; 3], 0.0); degree_u + 1];
        let mut right_column = vec![([0.0; 3], 0.0); degree_u + 1];
        if let Some(first) = column.first().copied() {
            left_column[0] = first;
        }
        if let Some(last) = column.last().copied() {
            right_column[degree_u] = last;
        }
        for level in 1..=degree_u {
            let count = degree_u + 1 - level;
            for i in 0..count {
                let a = column.get(i).copied().unwrap_or(([0.0; 3], 0.0));
                let b = column.get(i + 1).copied().unwrap_or(([0.0; 3], 0.0));
                let blended = blend(a, b, t);
                if let Some(slot) = column.get_mut(i) {
                    *slot = blended;
                }
            }
            if let Some(slot) = left_column.get_mut(level) {
                *slot = column.first().copied().unwrap_or(([0.0; 3], 0.0));
            }
            if let Some(slot) = right_column.get_mut(degree_u - level) {
                let last = count.saturating_sub(1);
                *slot = column.get(last).copied().unwrap_or(([0.0; 3], 0.0));
            }
        }
        for i in 0..=degree_u {
            let index = i + (degree_u + 1) * j;
            if let Some(slot) = left.get_mut(index) {
                *slot = left_column.get(i).copied().unwrap_or(([0.0; 3], 0.0));
            }
            if let Some(slot) = right.get_mut(index) {
                *slot = right_column.get(i).copied().unwrap_or(([0.0; 3], 0.0));
            }
        }
    }
    (left, right)
}

/// Splits a control net at parameter `t` in the `v` direction.
fn split_v(
    net: &[([f64; 3], f64)],
    degree_u: usize,
    degree_v: usize,
    t: f64,
) -> (Vec<([f64; 3], f64)>, Vec<([f64; 3], f64)>) {
    let mut left = vec![([0.0; 3], 0.0); net.len()];
    let mut right = vec![([0.0; 3], 0.0); net.len()];
    for i in 0..=degree_u {
        let mut column: Vec<([f64; 3], f64)> = (0..=degree_v)
            .filter_map(|j| net.get(i + (degree_u + 1) * j).copied())
            .collect();
        let mut left_column = vec![([0.0; 3], 0.0); degree_v + 1];
        let mut right_column = vec![([0.0; 3], 0.0); degree_v + 1];
        if let Some(first) = column.first().copied() {
            left_column[0] = first;
        }
        if let Some(last) = column.last().copied() {
            right_column[degree_v] = last;
        }
        for level in 1..=degree_v {
            let count = degree_v + 1 - level;
            for k in 0..count {
                let a = column.get(k).copied().unwrap_or(([0.0; 3], 0.0));
                let b = column.get(k + 1).copied().unwrap_or(([0.0; 3], 0.0));
                let blended = blend(a, b, t);
                if let Some(slot) = column.get_mut(k) {
                    *slot = blended;
                }
            }
            if let Some(slot) = left_column.get_mut(level) {
                *slot = column.first().copied().unwrap_or(([0.0; 3], 0.0));
            }
            if let Some(slot) = right_column.get_mut(degree_v - level) {
                let last = count.saturating_sub(1);
                *slot = column.get(last).copied().unwrap_or(([0.0; 3], 0.0));
            }
        }
        for j in 0..=degree_v {
            let index = i + (degree_u + 1) * j;
            if let Some(slot) = left.get_mut(index) {
                *slot = left_column.get(j).copied().unwrap_or(([0.0; 3], 0.0));
            }
            if let Some(slot) = right.get_mut(index) {
                *slot = right_column.get(j).copied().unwrap_or(([0.0; 3], 0.0));
            }
        }
    }
    (left, right)
}

/// The de Casteljau blend of two homogeneous control points.
fn blend(a: ([f64; 3], f64), b: ([f64; 3], f64), t: f64) -> ([f64; 3], f64) {
    let complement = 1.0 - t;
    (
        [
            complement * a.0[0] + t * b.0[0],
            complement * a.0[1] + t * b.0[1],
            complement * a.0[2] + t * b.0[2],
        ],
        complement * a.1 + t * b.1,
    )
}

/// The outward-rounded relative parameter of `high` inside the sub-interval
/// `[low, 1]`. The quotient is computed as an interval so a one-ulp widening
/// of a rounded `high - low` / `1 - low` cannot leave the exact mapping (and
/// therefore the cell's upper face) outside the restricted sub-net.
fn mapped_split(low: f64, high: f64) -> Iv {
    let numerator = [(high - low).next_down(), (high - low).next_up()];
    let denominator = [(1.0 - low).next_down(), (1.0 - low).next_up()];
    iv_div(numerator, denominator).unwrap_or([0.0, 1.0])
}

/// The de Casteljau blend of two homogeneous interval control points.
fn blend_interval(a: [Iv; 4], b: [Iv; 4], t: Iv) -> [Iv; 4] {
    let complement = iv_sub([1.0, 1.0], t);
    let mut blended = [[0.0, 0.0]; 4];
    for (slot, (&left, &right)) in blended.iter_mut().zip(a.iter().zip(b.iter())) {
        *slot = iv_add(iv_mul(complement, left), iv_mul(t, right));
    }
    blended
}

/// Splits a homogeneous interval control net at the interval parameter `t` in
/// the `u` direction, with every de Casteljau blend outward-rounded.
fn split_u_interval(
    net: &[[Iv; 4]],
    degree_u: usize,
    degree_v: usize,
    t: Iv,
) -> (Vec<[Iv; 4]>, Vec<[Iv; 4]>) {
    let mut left = vec![[[0.0, 0.0]; 4]; net.len()];
    let mut right = vec![[[0.0, 0.0]; 4]; net.len()];
    for j in 0..=degree_v {
        let mut column: Vec<[Iv; 4]> = (0..=degree_u)
            .filter_map(|i| net.get(i + (degree_u + 1) * j).copied())
            .collect();
        let mut left_column = vec![[[0.0, 0.0]; 4]; degree_u + 1];
        let mut right_column = vec![[[0.0, 0.0]; 4]; degree_u + 1];
        if let Some(first) = column.first().copied() {
            left_column[0] = first;
        }
        if let Some(last) = column.last().copied() {
            right_column[degree_u] = last;
        }
        for level in 1..=degree_u {
            let count = degree_u + 1 - level;
            for i in 0..count {
                let a = column.get(i).copied().unwrap_or([[0.0, 0.0]; 4]);
                let b = column.get(i + 1).copied().unwrap_or([[0.0, 0.0]; 4]);
                let blended = blend_interval(a, b, t);
                if let Some(slot) = column.get_mut(i) {
                    *slot = blended;
                }
            }
            if let Some(slot) = left_column.get_mut(level) {
                *slot = column.first().copied().unwrap_or([[0.0, 0.0]; 4]);
            }
            if let Some(slot) = right_column.get_mut(degree_u - level) {
                let last = count.saturating_sub(1);
                *slot = column.get(last).copied().unwrap_or([[0.0, 0.0]; 4]);
            }
        }
        for i in 0..=degree_u {
            let index = i + (degree_u + 1) * j;
            if let Some(slot) = left.get_mut(index) {
                *slot = left_column.get(i).copied().unwrap_or([[0.0, 0.0]; 4]);
            }
            if let Some(slot) = right.get_mut(index) {
                *slot = right_column.get(i).copied().unwrap_or([[0.0, 0.0]; 4]);
            }
        }
    }
    (left, right)
}

/// Splits a homogeneous interval control net at the interval parameter `t` in
/// the `v` direction, with every de Casteljau blend outward-rounded.
fn split_v_interval(
    net: &[[Iv; 4]],
    degree_u: usize,
    degree_v: usize,
    t: Iv,
) -> (Vec<[Iv; 4]>, Vec<[Iv; 4]>) {
    let mut left = vec![[[0.0, 0.0]; 4]; net.len()];
    let mut right = vec![[[0.0, 0.0]; 4]; net.len()];
    for i in 0..=degree_u {
        let mut column: Vec<[Iv; 4]> = (0..=degree_v)
            .filter_map(|j| net.get(i + (degree_u + 1) * j).copied())
            .collect();
        let mut left_column = vec![[[0.0, 0.0]; 4]; degree_v + 1];
        let mut right_column = vec![[[0.0, 0.0]; 4]; degree_v + 1];
        if let Some(first) = column.first().copied() {
            left_column[0] = first;
        }
        if let Some(last) = column.last().copied() {
            right_column[degree_v] = last;
        }
        for level in 1..=degree_v {
            let count = degree_v + 1 - level;
            for k in 0..count {
                let a = column.get(k).copied().unwrap_or([[0.0, 0.0]; 4]);
                let b = column.get(k + 1).copied().unwrap_or([[0.0, 0.0]; 4]);
                let blended = blend_interval(a, b, t);
                if let Some(slot) = column.get_mut(k) {
                    *slot = blended;
                }
            }
            if let Some(slot) = left_column.get_mut(level) {
                *slot = column.first().copied().unwrap_or([[0.0, 0.0]; 4]);
            }
            if let Some(slot) = right_column.get_mut(degree_v - level) {
                let last = count.saturating_sub(1);
                *slot = column.get(last).copied().unwrap_or([[0.0, 0.0]; 4]);
            }
        }
        for j in 0..=degree_v {
            let index = i + (degree_u + 1) * j;
            if let Some(slot) = left.get_mut(index) {
                *slot = left_column.get(j).copied().unwrap_or([[0.0, 0.0]; 4]);
            }
            if let Some(slot) = right.get_mut(index) {
                *slot = right_column.get(j).copied().unwrap_or([[0.0, 0.0]; 4]);
            }
        }
    }
    (left, right)
}

/// A certified one-signed denominator classification.
fn classify_weights(weights: &[f64]) -> Option<(i8, f64)> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for weight in weights {
        low = low.min(*weight);
        high = high.max(*weight);
    }
    if low > 0.0 {
        return Some((1, low));
    }
    if high < 0.0 {
        return Some((-1, -high));
    }
    None
}

/// Certifies the denominator polynomial is strictly one-signed over `[0,1]^2`.
///
/// Returns the sign and a positive lower bound of `|W|`. A sub-net whose
/// coefficients are all one sign is certified by the Bezier convex-hull
/// property; a net that still straddles zero at the depth ceiling is refused.
fn certify_weight_sign(
    weights: &[f64],
    degree_u: usize,
    degree_v: usize,
    depth: u32,
) -> Result<(i8, f64), Cause> {
    if let Some((sign, margin)) = classify_weights(weights) {
        return Ok((sign, margin));
    }
    if depth == 0 {
        return Err(weight_degenerate(
            "the rational denominator could not be certified free of zeros",
        ));
    }
    let net: Vec<([f64; 3], f64)> = weights.iter().map(|weight| ([0.0; 3], *weight)).collect();
    let mut children: Vec<Vec<f64>> = Vec::with_capacity(4);
    for half_u in 0..2 {
        let (left_u, right_u) = split_u(&net, degree_u, degree_v, 0.5);
        let chosen_u = if half_u == 0 { left_u } else { right_u };
        for half_v in 0..2 {
            let (left_v, right_v) = split_v(&chosen_u, degree_u, degree_v, 0.5);
            let chosen_v = if half_v == 0 { left_v } else { right_v };
            children.push(chosen_v.into_iter().map(|(_, weight)| weight).collect());
        }
    }
    let mut sign = 0i8;
    let mut margin = f64::INFINITY;
    for child in &children {
        let (child_sign, child_margin) = certify_weight_sign(child, degree_u, degree_v, depth - 1)?;
        if sign == 0 {
            sign = child_sign;
        } else if sign != child_sign {
            return Err(weight_degenerate(
                "the rational denominator changes sign on the patch domain",
            ));
        }
        margin = margin.min(child_margin);
    }
    Ok((sign, margin))
}

/// The typed refusal of a carrier operation.
fn uncertifiable(kind: RefusalKind, backing: Backing, predicate: &str) -> Cause {
    Cause::Local {
        backing,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(predicate.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The typed refusal of a rational denominator with a zero in the domain.
fn weight_degenerate(predicate: &str) -> Cause {
    uncertifiable(
        RefusalKind::WeightDegenerate,
        Backing::Inconclusive,
        predicate,
    )
}

/// Builds the seam patch of one authored spline face.
///
/// The authored [`RationalNet`](super::nary::RationalNet) is the authority when
/// the seam carries one: its control points, weights, knots and degree are
/// exactly the patch R1 authored, never re-derived from the loop by sampling
/// (D9). Boundaries minted before the net was carried keep the legacy
/// degree-`(1, 1)` bilinear control net of their four loop corners, which is
/// the exact polynomial those corners determine.
fn seam_patch(leaf: &LeafSolid, face: FaceRef) -> Result<RationalPatch, Cause> {
    let boundary = leaf.boundary();
    let authored = boundary.faces().get(face.face() as usize).ok_or_else(|| {
        uncertifiable(
            RefusalKind::ChartExhausted,
            Backing::Disproven,
            "the face index is outside the leaf boundary",
        )
    })?;
    if !authored
        .carriers()
        .iter()
        .any(|carrier| *carrier == CarrierClass::Spline)
    {
        return Err(not_built(CARRIER_LINK));
    }
    if let Some(net) = authored.net() {
        let (degree_u, degree_v) = net.degrees();
        return RationalPatch::new(
            net.points().to_vec(),
            net.weights().to_vec(),
            degree_u,
            degree_v,
        );
    }
    let loop_ = authored.loop_();
    if loop_.len() != 4 {
        return Err(uncertifiable(
            RefusalKind::NotBuilt {
                link: CARRIER_LINK.to_string(),
            },
            Backing::NotBuilt,
            "the seam carries no control net for a non-quad spline face",
        ));
    }
    let mut corners = Vec::with_capacity(4);
    for index in loop_ {
        let point = boundary.vertices().get(*index).copied().ok_or_else(|| {
            uncertifiable(
                RefusalKind::LeafComplexInvalid,
                Backing::Disproven,
                "the face loop names a vertex outside the boundary",
            )
        })?;
        corners.push(point);
    }
    let points = vec![corners[0], corners[1], corners[3], corners[2]];
    RationalPatch::new(points, vec![1.0; 4], 1, 1)
}

/// Decomposes one authored spline face into Layer-2 per-span [`RationalPatch`]
/// objects with their global `(u_range, v_range)` knot boxes (M2).
///
/// Single-span nets delegate directly to [`seam_patch`]; multi-span clamped
/// nets extract exact Bézier spans via [`super::super::carrier_spline::SpanIndex`].
#[allow(dead_code)]
pub(crate) fn seam_span_patches(
    leaf: &LeafSolid,
    face: FaceRef,
) -> Result<Vec<((f64, f64), (f64, f64), RationalPatch)>, Cause> {
    let boundary = leaf.boundary();
    let authored = boundary.faces().get(face.face() as usize).ok_or_else(|| {
        uncertifiable(
            RefusalKind::ChartExhausted,
            Backing::Disproven,
            "the face index is outside the leaf boundary",
        )
    })?;
    if let Some(net) = authored.net() {
        let (du, dv) = net.degrees();
        let is_single_span =
            net.knots_u().len() == 2 * (du + 1) && net.knots_v().len() == 2 * (dv + 1);
        if !is_single_span {
            let carrier_id = authored
                .carrier_id()
                .unwrap_or(super::CarrierId(face.face()));
            let index = super::super::carrier_spline::SpanIndex::from_net(carrier_id, net)
                .ok_or_else(|| {
                    uncertifiable(
                        RefusalKind::ChartExhausted,
                        Backing::Inconclusive,
                        "multi-span spline carrier Bezier decomposition failed",
                    )
                })?;
            let mut out = Vec::with_capacity(index.spans().len());
            for span in index.spans() {
                let patch = index.span_rational_patch(span.iu, span.iv)?;
                out.push((span.u_range, span.v_range, patch));
            }
            return Ok(out);
        }
    }
    let patch = seam_patch(leaf, face)?;
    let (u_range, v_range) = authored.net().map_or(((0.0, 1.0), (0.0, 1.0)), |net| {
        let u0 = net.knots_u().first().copied().unwrap_or(0.0);
        let u1 = net.knots_u().last().copied().unwrap_or(1.0);
        let v0 = net.knots_v().first().copied().unwrap_or(0.0);
        let v1 = net.knots_v().last().copied().unwrap_or(1.0);
        ((u0, u1), (v0, v1))
    });
    Ok(vec![(u_range, v_range, patch)])
}

/// Inverts a `3 x 3` matrix by Gaussian elimination with partial pivoting.
fn invert3(matrix: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let mut augmented = [[0.0; 6]; 3];
    for row in 0..3 {
        for column in 0..3 {
            augmented[row][column] = matrix[row][column];
        }
        augmented[row][3 + row] = 1.0;
    }
    for column in 0..3 {
        let mut pivot = column;
        let mut best = augmented[column][column].abs();
        for row in (column + 1)..3 {
            let value = augmented[row][column].abs();
            if value > best {
                best = value;
                pivot = row;
            }
        }
        if best == 0.0 || !best.is_finite() {
            return None;
        }
        if pivot != column {
            augmented.swap(pivot, column);
        }
        let scale = augmented[column][column];
        for entry in 0..6 {
            augmented[column][entry] /= scale;
        }
        for row in 0..3 {
            if row == column {
                continue;
            }
            let factor = augmented[row][column];
            for entry in 0..6 {
                augmented[row][entry] -= factor * augmented[column][entry];
            }
        }
    }
    let mut inverse = [[0.0; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            inverse[row][column] = augmented[row][3 + column];
        }
    }
    Some(inverse)
}

/// Solves `matrix * x = rhs` with [`invert3`].
fn solve3(matrix: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let inverse = invert3(matrix)?;
    let mut solution = [0.0; 3];
    for row in 0..3 {
        solution[row] =
            inverse[row][0] * rhs[0] + inverse[row][1] * rhs[1] + inverse[row][2] * rhs[2];
    }
    Some(solution)
}

/// One verified root of the fixed-`t` contact system, together with the
/// accepted four-parameter box `(u, v, s, t)` that certified it (RZ-62: the
/// box is retained as a trace-chain link, never discarded).
struct VerifiedRoot {
    chart: RegularChart,
    enclosure: [[f64; 2]; 4],
    fixed: usize,
    fixed_value: f64,
    variables: [[f64; 2]; 3],
    center: [f64; 3],
}

/// The interval `3 x 4` Jacobian and residual of the pair at one parameter box.
fn interval_jacobian(
    left: &RationalPatch,
    right: &RationalPatch,
    u: Iv,
    v: Iv,
    s: Iv,
    t: Iv,
) -> Option<([[Iv; 4]; 3], [Iv; 3])> {
    let left_jet = left.interval_jet(u, v)?;
    let right_jet = right.interval_jet(s, t)?;
    let mut jacobian = [[[0.0, 0.0]; 4]; 3];
    let mut value = [[0.0, 0.0]; 3];
    for axis in 0..3 {
        jacobian[axis][0] = left_jet.du[axis];
        jacobian[axis][1] = left_jet.dv[axis];
        jacobian[axis][2] = iv_neg(right_jet.du[axis]);
        jacobian[axis][3] = iv_neg(right_jet.dv[axis]);
        value[axis] = iv_sub(left_jet.value[axis], right_jet.value[axis]);
    }
    Some((jacobian, value))
}

/// The `3 x 3` interval determinant.
fn det3_interval(matrix: [[Iv; 3]; 3]) -> Iv {
    let a = iv_mul(
        matrix[0][0],
        iv_sub(
            iv_mul(matrix[1][1], matrix[2][2]),
            iv_mul(matrix[1][2], matrix[2][1]),
        ),
    );
    let b = iv_mul(
        matrix[0][1],
        iv_sub(
            iv_mul(matrix[1][0], matrix[2][2]),
            iv_mul(matrix[1][2], matrix[2][0]),
        ),
    );
    let c = iv_mul(
        matrix[0][2],
        iv_sub(
            iv_mul(matrix[1][0], matrix[2][1]),
            iv_mul(matrix[1][1], matrix[2][0]),
        ),
    );
    iv_add(iv_sub(a, b), c)
}

/// The interval matrix `I - Y * J`.
fn krawczyk_defect(y: [[f64; 3]; 3], jacobian: [[Iv; 3]; 3]) -> [[Iv; 3]; 3] {
    let mut defect = [[[0.0, 0.0]; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            let mut sum = [0.0, 0.0];
            for k in 0..3 {
                let coefficient = [y[row][k], y[row][k]];
                sum = iv_add(sum, iv_mul(coefficient, jacobian[k][column]));
            }
            let identity = if row == column { 1.0 } else { 0.0 };
            defect[row][column] = iv_sub([identity, identity], sum);
        }
    }
    defect
}

/// The largest row sum of the sup norm of a `3 x 3` interval matrix.
fn contraction_norm(matrix: [[Iv; 3]; 3]) -> f64 {
    let mut norm: f64 = 0.0;
    for row in 0..3 {
        let mut sum = 0.0;
        for column in 0..3 {
            sum += iv_sup(matrix[row][column]);
        }
        norm = norm.max(sum);
    }
    norm
}

/// The interval matrix-vector product.
fn mat_vec(matrix: [[Iv; 3]; 3], vector: [Iv; 3]) -> [Iv; 3] {
    let mut product = [[0.0, 0.0]; 3];
    for row in 0..3 {
        let mut sum = [0.0, 0.0];
        for column in 0..3 {
            sum = iv_add(sum, iv_mul(matrix[row][column], vector[column]));
        }
        product[row] = sum;
    }
    product
}

/// The three parameter indices left after fixing `fixed`.
fn variable_indices(fixed: usize) -> [usize; 3] {
    let mut variables = [0usize; 3];
    let mut slot = 0;
    for index in 0..4 {
        if index != fixed {
            variables[slot] = index;
            slot += 1;
        }
    }
    variables
}

/// Scatters three variable intervals around one fixed parameter value.
fn scatter_interval(values: [Iv; 3], fixed: usize, fixed_value: f64) -> [Iv; 4] {
    let mut parameters = [[0.0, 0.0]; 4];
    let variables = variable_indices(fixed);
    for slot in 0..3 {
        parameters[variables[slot]] = values[slot];
    }
    parameters[fixed] = [fixed_value, fixed_value];
    parameters
}

/// Scatters three variable intervals around one fixed parameter interval.
fn scatter_box(values: [Iv; 3], fixed: usize, fixed_interval: Iv) -> [Iv; 4] {
    let mut parameters = [[0.0, 0.0]; 4];
    let variables = variable_indices(fixed);
    for slot in 0..3 {
        parameters[variables[slot]] = values[slot];
    }
    parameters[fixed] = fixed_interval;
    parameters
}

/// Scatters three variable values around one fixed parameter value.
fn scatter_point(values: [f64; 3], fixed: usize, fixed_value: f64) -> [f64; 4] {
    let mut parameters = [0.0; 4];
    let variables = variable_indices(fixed);
    for slot in 0..3 {
        parameters[variables[slot]] = values[slot];
    }
    parameters[fixed] = fixed_value;
    parameters
}

/// The pair residual and its four parameter-derivative columns at a point.
fn pair_point(
    left: &RationalPatch,
    right: &RationalPatch,
    parameters: [f64; 4],
) -> Option<([f64; 3], [[f64; 3]; 4])> {
    // `jet` computes its point from the same `homogeneous` sum and division
    // as `eval`, so the point it returns is bit-identical; one evaluation per
    // patch instead of two (the Newton search runs ~18k of these per pair).
    let (left_point, left_u, left_v) = left.jet(parameters[0], parameters[1]).ok()?;
    let (right_point, right_s, right_t) = right.jet(parameters[2], parameters[3]).ok()?;
    let residual = [
        left_point[0] - right_point[0],
        left_point[1] - right_point[1],
        left_point[2] - right_point[2],
    ];
    let columns = [
        left_u,
        left_v,
        [-right_s[0], -right_s[1], -right_s[2]],
        [-right_t[0], -right_t[1], -right_t[2]],
    ];
    Some((residual, columns))
}

/// The certified Krawczyk step at a candidate with one parameter fixed.
fn verify_root(
    left: &RationalPatch,
    right: &RationalPatch,
    fixed: usize,
    fixed_value: f64,
    candidate: [f64; 3],
) -> Option<VerifiedRoot> {
    let variables = variable_indices(fixed);
    let radius = 1.0e-5;
    let mut boxes = [[0.0, 0.0]; 3];
    for slot in 0..3 {
        let low = (candidate[slot] - radius).max(0.0);
        let high = (candidate[slot] + radius).min(1.0);
        if low > high {
            return None;
        }
        boxes[slot] = [low, high];
    }
    let q = scatter_point(candidate, fixed, fixed_value);
    let interval_parameters = scatter_interval(boxes, fixed, fixed_value);
    // The full `3 x 4` interval Jacobian.
    let (jacobian4, _residual) = interval_jacobian(
        left,
        right,
        interval_parameters[0],
        interval_parameters[1],
        interval_parameters[2],
        interval_parameters[3],
    )?;
    let mut jacobian3 = [[[0.0, 0.0]; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            jacobian3[row][column] = jacobian4[row][variables[column]];
        }
    }
    let midpoint = [
        [
            iv_center(jacobian3[0][0]),
            iv_center(jacobian3[0][1]),
            iv_center(jacobian3[0][2]),
        ],
        [
            iv_center(jacobian3[1][0]),
            iv_center(jacobian3[1][1]),
            iv_center(jacobian3[1][2]),
        ],
        [
            iv_center(jacobian3[2][0]),
            iv_center(jacobian3[2][1]),
            iv_center(jacobian3[2][2]),
        ],
    ];
    let y = invert3(midpoint)?;
    let defect = krawczyk_defect(y, jacobian3);
    let contraction = contraction_norm(defect);
    if !(contraction < 1.0) {
        return None;
    }
    let mut offset = [[0.0, 0.0]; 3];
    for slot in 0..3 {
        offset[slot] = iv_sub(boxes[slot], [candidate[slot], candidate[slot]]);
    }
    let correction = mat_vec(defect, offset);
    let (candidate_residual, _) = pair_point(left, right, q)?;
    let mut image = [[0.0, 0.0]; 3];
    for row in 0..3 {
        let mut applied = [0.0, 0.0];
        for column in 0..3 {
            let coefficient = [y[row][column], y[row][column]];
            applied = iv_add(
                applied,
                iv_mul(
                    coefficient,
                    [candidate_residual[column], candidate_residual[column]],
                ),
            );
        }
        let start = [candidate[row], candidate[row]];
        image[row] = iv_add(iv_sub(start, applied), correction[row]);
    }
    if !(0..3).all(|slot| iv_inside(image[slot], boxes[slot])) {
        return None;
    }
    // The fixed-parameter system's `3 x 3` Jacobian is the transversality
    // minor.
    let determinant = det3_interval(jacobian3);
    if iv_contains_zero(determinant) || !iv_finite(determinant) {
        return None;
    }
    // Choose the world axis the contact curve is steepest in; that axis is a
    // valid transverse projection for the chart.
    let fixed_column = [
        jacobian4[0][fixed],
        jacobian4[1][fixed],
        jacobian4[2][fixed],
    ];
    let parameters = solve3(
        midpoint,
        [
            -iv_center(fixed_column[0]),
            -iv_center(fixed_column[1]),
            -iv_center(fixed_column[2]),
        ],
    )?;
    let mut tangent_parameters = [0.0; 4];
    tangent_parameters[fixed] = 1.0;
    for slot in 0..3 {
        tangent_parameters[variables[slot]] = parameters[slot];
    }
    let (_, left_u_at, left_v_at) = left.jet(q[0], q[1]).ok()?;
    let world_tangent = [
        left_u_at[0] * tangent_parameters[0] + left_v_at[0] * tangent_parameters[1],
        left_u_at[1] * tangent_parameters[0] + left_v_at[1] * tangent_parameters[1],
        left_u_at[2] * tangent_parameters[0] + left_v_at[2] * tangent_parameters[1],
    ];
    let mut projection = 0u8;
    let mut steepest = world_tangent[0].abs();
    for axis in 1..3 {
        if world_tangent[axis].abs() > steepest {
            steepest = world_tangent[axis].abs();
            projection = axis as u8;
        }
    }
    let point = left.eval(q[0], q[1]).ok()?;
    let graded_enclosure = left.enclose_graded(q[0], q[0], q[1], q[1]).ok()?;
    if !matches!(graded_enclosure.grade, P2Grade::Certified) {
        return None;
    }
    let enclosure = graded_enclosure.bounds;
    let mut world_radius: f64 = 0.0;
    for axis in 0..3 {
        world_radius = world_radius.max(0.5 * (enclosure[1][axis] - enclosure[0][axis]));
    }
    world_radius = world_radius.max(radius);
    let witness = UniquenessWitness::certified(point, [world_radius; 3], contraction)?;
    let chart = RegularChart::from_parts(
        projection,
        (determinant[0], determinant[1]),
        witness,
        Vec::new(),
    )?;
    Some(VerifiedRoot {
        chart,
        enclosure: interval_parameters,
        fixed,
        fixed_value,
        variables: boxes,
        center: candidate,
    })
}

/// Runs a deterministic f64 Newton search with one parameter fixed.
fn newton_seed(
    left: &RationalPatch,
    right: &RationalPatch,
    fixed: usize,
    fixed_value: f64,
    seed: [f64; 3],
) -> Option<[f64; 3]> {
    let variables = variable_indices(fixed);
    let mut current = seed;
    for _ in 0..32 {
        let parameters = scatter_point(current, fixed, fixed_value);
        let (residual, columns) = pair_point(left, right, parameters)?;
        if !residual.iter().all(|value| value.is_finite()) {
            return None;
        }
        let jacobian = [
            [
                columns[variables[0]][0],
                columns[variables[1]][0],
                columns[variables[2]][0],
            ],
            [
                columns[variables[0]][1],
                columns[variables[1]][1],
                columns[variables[2]][1],
            ],
            [
                columns[variables[0]][2],
                columns[variables[1]][2],
                columns[variables[2]][2],
            ],
        ];
        let step = solve3(jacobian, [-residual[0], -residual[1], -residual[2]])?;
        current = [
            current[0] + step[0],
            current[1] + step[1],
            current[2] + step[2],
        ];
        if !current.iter().all(|value| value.is_finite()) {
            return None;
        }
        if residual.iter().all(|value| value.abs() < 1.0e-13) {
            return Some(current);
        }
    }
    let parameters = scatter_point(current, fixed, fixed_value);
    let (residual, _) = pair_point(left, right, parameters)?;
    if residual.iter().all(|value| value.abs() < 1.0e-10) {
        Some(current)
    } else {
        None
    }
}

/// The uniform parameterized Krawczyk certificate of one accepted fixed-`tau`
/// root over the continuation interval `tau`.
///
/// This is the landed fixed-parameter test generalized so its acceptance
/// conditions hold over the whole continuation interval: the interval Jacobian
/// is taken over `variables x tau`, the residual is evaluated at the Krawczyk
/// centre over `tau`, and the defect/image containment uses the same landed
/// interval arithmetic. No new arithmetic is introduced.
fn uniform_root(
    left: &RationalPatch,
    right: &RationalPatch,
    verified: &VerifiedRoot,
    tau: [f64; 2],
) -> Option<ParameterizedRootWitness> {
    let fixed = verified.fixed;
    let variables = variable_indices(fixed);
    let full = scatter_box(verified.variables, fixed, tau);
    let (jacobian4, _) = interval_jacobian(left, right, full[0], full[1], full[2], full[3])?;
    let mut jacobian3 = [[[0.0, 0.0]; 3]; 3];
    for row in 0..3 {
        for column in 0..3 {
            jacobian3[row][column] = jacobian4[row][variables[column]];
        }
    }
    let midpoint = [
        [
            iv_center(jacobian3[0][0]),
            iv_center(jacobian3[0][1]),
            iv_center(jacobian3[0][2]),
        ],
        [
            iv_center(jacobian3[1][0]),
            iv_center(jacobian3[1][1]),
            iv_center(jacobian3[1][2]),
        ],
        [
            iv_center(jacobian3[2][0]),
            iv_center(jacobian3[2][1]),
            iv_center(jacobian3[2][2]),
        ],
    ];
    let inverse = invert3(midpoint)?;
    let defect = krawczyk_defect(inverse, jacobian3);
    let contraction = contraction_norm(defect);
    if !(contraction < 1.0) {
        return None;
    }
    // The residual must be at the centre, not over the variable box: the
    // Krawczyk mean-value form already accounts for the variable offset.
    let mut center_parameters = [[0.0, 0.0]; 4];
    for slot in 0..3 {
        center_parameters[variables[slot]] = [verified.center[slot], verified.center[slot]];
    }
    center_parameters[fixed] = tau;
    let (_, residual4) = interval_jacobian(
        left,
        right,
        center_parameters[0],
        center_parameters[1],
        center_parameters[2],
        center_parameters[3],
    )?;
    let residual = residual4;
    let mut offset = [[0.0, 0.0]; 3];
    for slot in 0..3 {
        offset[slot] = iv_sub(
            verified.variables[slot],
            [verified.center[slot], verified.center[slot]],
        );
    }
    let correction = mat_vec(defect, offset);
    let mut image = [[0.0, 0.0]; 3];
    for row in 0..3 {
        let mut applied = [0.0, 0.0];
        for column in 0..3 {
            let coefficient = [inverse[row][column], inverse[row][column]];
            applied = iv_add(applied, iv_mul(coefficient, residual[column]));
        }
        let start = [verified.center[row], verified.center[row]];
        image[row] = iv_add(iv_sub(start, applied), correction[row]);
    }
    if !(0..3).all(|slot| iv_inside(image[slot], verified.variables[slot])) {
        return None;
    }
    let determinant = det3_interval(jacobian3);
    if iv_contains_zero(determinant) || !iv_finite(determinant) {
        return None;
    }
    ParameterizedRootWitness::certified(UniformKrawczykData {
        axis: fixed as u8,
        interval: tau,
        variables: verified.variables,
        center: verified.center,
        inverse,
        jacobian: jacobian3,
        residual,
        defect,
        image,
        contraction,
        determinant: (determinant[0], determinant[1]),
    })
}

/// Attempts the uniform upgrade of one accepted root. The continuation interval
/// shrinks deterministically until the uniform certificate passes; a root that
/// cannot be certified at any stated width stays a typed sample chain.
fn upgrade_cell(
    left: &RationalPatch,
    right: &RationalPatch,
    verified: &VerifiedRoot,
    chart_index: usize,
) -> Option<GraphCell> {
    for radius in [1.0e-5, 1.0e-6, 1.0e-7, 1.0e-8, 1.0e-9, 1.0e-10, 1.0e-12] {
        let interval = [
            (verified.fixed_value - radius).max(0.0),
            (verified.fixed_value + radius).min(1.0),
        ];
        if !(interval[0] < interval[1]) {
            continue;
        }
        if let Some(witness) = uniform_root(left, right, verified, interval) {
            return Some(GraphCell::from_parts(chart_index, witness));
        }
    }
    None
}

/// The most sub-patch pairs `subdivision_separates` examines.
const SEPARATION_BUDGET: usize = 512;

/// Proves two patches share no point closer than `tau_in`.
///
/// Each patch over a parameter box lies inside the convex hull of its
/// restricted rational control net, whose Euclidean points are enclosed by
/// outward-rounded intervals (`interval_euclidean_points`, positive weights
/// checked). Two sub-patches whose nets project, along some direction `d`,
/// onto intervals more than `tau_in * |d|` apart cannot meet. The directions
/// tried are the three axes, each sub-net's corner normal and the line between
/// the two nets' corner centroids; any fixed float direction is sound because
/// the projection itself is interval arithmetic. A pair no direction separates
/// splits its larger side into four and is examined again. `true` only when
/// every leaf pair is separated within the budget, so the answer is a proof;
/// `false` means "not proven", never "touching". The `tau_in` margin keeps
/// tolerance-coincident faces (glued neighbours) on the root search.
fn subdivision_separates(left: &RationalPatch, right: &RationalPatch) -> bool {
    subdivision_separates_within(left, right, SEPARATION_BUDGET)
}

/// The budget of the quick separation attempt made before the root search.
const QUICK_SEPARATION_BUDGET: usize = 64;

/// `subdivision_separates` with an explicit budget of examined sub-pairs.
fn subdivision_separates_within(
    left: &RationalPatch,
    right: &RationalPatch,
    budget: usize,
) -> bool {
    type Cell = ([f64; 2], [f64; 2]);
    let margin = truck_epistemics::Policy::default_construction().tau_in;
    let whole: Cell = ([0.0, 1.0], [0.0, 1.0]);
    let mut stack: Vec<(Cell, Cell)> = vec![(whole, whole)];
    let mut examined = 0usize;
    while let Some((left_cell, right_cell)) = stack.pop() {
        examined += 1;
        if examined > budget {
            return false;
        }
        let Some(left_net) = left.interval_euclidean_points(left_cell.0, left_cell.1) else {
            return false;
        };
        let Some(right_net) = right.interval_euclidean_points(right_cell.0, right_cell.1) else {
            return false;
        };
        let mut directions: Vec<[f64; 3]> = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        // Extra directions are only candidates: a net without corners just
        // tries the axes.
        if let (Some(left_corners), Some(right_corners)) =
            (left.net_corners(&left_net), right.net_corners(&right_net))
        {
            directions.push(corner_normal(left_corners));
            directions.push(corner_normal(right_corners));
            directions.push(sub3(centroid(right_corners), centroid(left_corners)));
        }
        let apart = directions.iter().any(|&direction| {
            let length = dot3(direction, direction).sqrt();
            if !(length > 0.0) || !length.is_finite() {
                return false;
            }
            let (Some(a), Some(b)) = (
                project(&left_net, direction),
                project(&right_net, direction),
            ) else {
                return false;
            };
            let gap = (a[0] - b[1]).max(b[0] - a[1]);
            gap > margin * length * (1.0 + 1.0e-9)
        });
        if apart {
            continue;
        }
        let extent = |net: &[[Iv; 3]]| {
            let mut low = [f64::INFINITY; 3];
            let mut high = [f64::NEG_INFINITY; 3];
            for point in net {
                for axis in 0..3 {
                    low[axis] = low[axis].min(point[axis][0]);
                    high[axis] = high[axis].max(point[axis][1]);
                }
            }
            (0..3)
                .map(|axis| high[axis] - low[axis])
                .fold(0.0_f64, f64::max)
        };
        let split = |cell: Cell| -> [Cell; 4] {
            let mu = 0.5 * (cell.0[0] + cell.0[1]);
            let mv = 0.5 * (cell.1[0] + cell.1[1]);
            [
                ([cell.0[0], mu], [cell.1[0], mv]),
                ([mu, cell.0[1]], [cell.1[0], mv]),
                ([cell.0[0], mu], [mv, cell.1[1]]),
                ([mu, cell.0[1]], [mv, cell.1[1]]),
            ]
        };
        if extent(&left_net) >= extent(&right_net) {
            for child in split(left_cell) {
                stack.push((child, right_cell));
            }
        } else {
            for child in split(right_cell) {
                stack.push((left_cell, child));
            }
        }
    }
    true
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The (float) normal of the corner quad `p00, p10, p01, p11`: the cross
/// product of its diagonals. Only a direction to try; soundness is in `project`.
fn corner_normal(corners: [[f64; 3]; 4]) -> [f64; 3] {
    let a = sub3(corners[3], corners[0]);
    let b = sub3(corners[2], corners[1]);
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn centroid(corners: [[f64; 3]; 4]) -> [f64; 3] {
    let mut sum = [0.0; 3];
    for corner in corners {
        for axis in 0..3 {
            sum[axis] += 0.25 * corner[axis];
        }
    }
    sum
}

/// An outward-rounded enclosure of `{ d . p }` over every point of an interval
/// net, hence over its convex hull.
fn project(net: &[[Iv; 3]], direction: [f64; 3]) -> Option<Iv> {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for point in net {
        let mut sum: Iv = [0.0, 0.0];
        for axis in 0..3 {
            sum = iv_add(sum, iv_mul([direction[axis], direction[axis]], point[axis]));
        }
        if !iv_finite(sum) {
            return None;
        }
        low = low.min(sum[0]);
        high = high.max(sum[1]);
    }
    (low <= high).then_some([low, high])
}

/// Profiling accumulators for `certify_intersection` (nanoseconds / counts),
/// printed by contact.rs under LOOK_STAGE_TIMING.
pub(crate) mod certify_profile {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub static NEWTON_NS: AtomicU64 = AtomicU64::new(0);
    pub static VERIFY_NS: AtomicU64 = AtomicU64::new(0);
    pub static UPGRADE_NS: AtomicU64 = AtomicU64::new(0);
    pub static NEWTON_RUNS: AtomicU64 = AtomicU64::new(0);
    pub static CANDIDATES: AtomicU64 = AtomicU64::new(0);
    pub static VERIFIED: AtomicU64 = AtomicU64::new(0);
    pub static ACCEPTED: AtomicU64 = AtomicU64::new(0);
    pub static SEPARATE_NS: AtomicU64 = AtomicU64::new(0);
    pub static SEPARATE_FAILED_NS: AtomicU64 = AtomicU64::new(0);
    pub static PATCH_NS: AtomicU64 = AtomicU64::new(0);
    pub fn add(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }
    pub fn line() -> String {
        let get = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        format!(
            "separate_s={:.3} (unproven {:.3}) patch_s={:.3} newton_s={:.3} verify_s={:.3} upgrade_s={:.3} newton_runs={} candidates={} verified={} accepted={}",
            get(&SEPARATE_NS) as f64 * 1e-9,
            get(&SEPARATE_FAILED_NS) as f64 * 1e-9,
            get(&PATCH_NS) as f64 * 1e-9,
            get(&NEWTON_NS) as f64 * 1e-9,
            get(&VERIFY_NS) as f64 * 1e-9,
            get(&UPGRADE_NS) as f64 * 1e-9,
            get(&NEWTON_RUNS),
            get(&CANDIDATES),
            get(&VERIFIED),
            get(&ACCEPTED)
        )
    }
}

/// Whether R2 certifies a found spline contact inline (`LOOK_R2_CERTIFY=1`).
/// Build first (owner, 2026-11-14): by default a contact found by the root
/// search is left FloatDecided for R3's float tracer and is not verified or
/// upgraded here; certification is a separate coverage question.
fn certify_inline() -> bool {
    static INLINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *INLINE.get_or_init(|| crate::boolean::diag::on("LOOK_R2_CERTIFY"))
}

/// Certifies the transverse contact between two seam patches, or defers a
/// pair the quick separation leaves open to R3 (build first; see
/// [`certify_intersection_with`]).
fn certify_intersection(
    left: &RationalPatch,
    right: &RationalPatch,
) -> Result<CertifiedTraceChain, Cause> {
    let full = certify_inline() || crate::boolean::diag::on("LOOK_R2_FULL_CONTACT");
    certify_intersection_with(left, right, full, certify_inline())
}

/// [`certify_intersection`] with the mode explicit: `full` runs the root
/// search and the full separation proof for a pair the quick separation
/// leaves open (otherwise that pair is deferred to R3's trace); `verify`
/// verifies and upgrades a found root (otherwise it is FloatDecided).
fn certify_intersection_with(
    left: &RationalPatch,
    right: &RationalPatch,
    full: bool,
    verify: bool,
) -> Result<CertifiedTraceChain, Cause> {
    let left_enclosure = left.enclose_graded(0.0, 1.0, 0.0, 1.0)?;
    let right_enclosure = right.enclose_graded(0.0, 1.0, 0.0, 1.0)?;
    let left_box = left_enclosure.bounds;
    let right_box = right_enclosure.bounds;
    // Pad whole-patch box separation by exact_at so patches inside the exact
    // contact band are never refuted by a zero-pad rounding gap (A6).
    let pad = crate::boolean::incidence::exact_at(&[
        left_box[0],
        left_box[1],
        right_box[0],
        right_box[1],
    ]);
    let disjoint = (0..3).any(|axis| {
        left_box[1][axis] + pad < right_box[0][axis] || right_box[1][axis] + pad < left_box[0][axis]
    });
    if disjoint {
        if !matches!(left_enclosure.grade, P2Grade::Certified)
            || !matches!(right_enclosure.grade, P2Grade::Certified)
        {
            return Err(uncertifiable(
                RefusalKind::WeightDegenerate,
                Backing::Inconclusive,
                "whole-patch hull separation used an uncertified 1-ULP fallback; deferred to R3",
            ));
        }
        return Ok(CertifiedTraceChain::from_charts(Vec::new()));
    }
    // Overlapping whole-patch boxes rarely mean contact: most such pairs on a
    // real assembly are neighbours whose patches never meet. Proving that by
    // subdivision costs a few hundred hull evaluations; the root search below
    // costs 540 Newton runs and, for a non-contacting pair, finds nothing and
    // leaves it Unresolved.
    //
    // Order (same verdict as "full proof, then search", cheaper): a quick
    // proof with a small budget; then the root search; the full-budget proof
    // only when the search found nothing. A verified root is a real contact,
    // so a pair with one can never be proven apart: skipping the full proof
    // for it changes no verdict, and the full proof still decides every pair
    // the search leaves empty.
    let separate_started = std::time::Instant::now();
    let quick = subdivision_separates_within(left, right, QUICK_SEPARATION_BUDGET);
    certify_profile::add(
        &certify_profile::SEPARATE_NS,
        separate_started.elapsed().as_nanos() as u64,
    );
    if quick {
        crate::boolean::witness::event_if("r2", "subdivision_separates", true); // @witness(r2.subdivision_separates)
        return Ok(CertifiedTraceChain::from_charts(Vec::new()));
    }
    // Build first: a pair the quick separation did not settle is traced by R3
    // whatever R2 finds, and a certified chart here is not read by the float
    // path, so the root search and the full separation proof below only
    // spend time on the construction path. They belong to a certify-as-
    // coverage pass (`LOOK_R2_FULL_CONTACT=1` runs them here, as before).
    if !full {
        crate::boolean::witness::event("r2", "contact_deferred_to_trace"); // @witness(r2.contact_deferred_to_trace)
        return Err(uncertifiable(
            RefusalKind::Conditioning,
            Backing::Inconclusive,
            "contact not settled by the quick separation; traced by R3 (certification deferred, build first)",
        ));
    }
    let mut accepted: Vec<VerifiedRoot> = Vec::new();
    for fixed in 0..4 {
        for fixed_value in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for seed_u in [0.2, 0.5, 0.8] {
                for seed_v in [0.2, 0.5, 0.8] {
                    for seed_s in [0.2, 0.5, 0.8] {
                        let seed = [seed_u, seed_v, seed_s];
                        let newton_started = std::time::Instant::now();
                        let candidate = newton_seed(left, right, fixed, fixed_value, seed);
                        certify_profile::add(
                            &certify_profile::NEWTON_NS,
                            newton_started.elapsed().as_nanos() as u64,
                        );
                        certify_profile::add(&certify_profile::NEWTON_RUNS, 1);
                        let Some(candidate) = candidate else {
                            continue;
                        };
                        certify_profile::add(&certify_profile::CANDIDATES, 1);
                        if !verify {
                            // A Newton root is a float contact: the pair is
                            // traced by R3 (FloatDecided), never refused here.
                            crate::boolean::witness::event("r2", "contact_float_decided"); // @witness(r2.contact_float_decided)
                            return Err(uncertifiable(
                                RefusalKind::Conditioning,
                                Backing::Inconclusive,
                                "float-decided contact: a root was found; certification is deferred (build first)",
                            ));
                        }
                        let verify_started = std::time::Instant::now();
                        let verified_root = verify_root(left, right, fixed, fixed_value, candidate);
                        certify_profile::add(
                            &certify_profile::VERIFY_NS,
                            verify_started.elapsed().as_nanos() as u64,
                        );
                        if let Some(verified) = verified_root {
                            certify_profile::add(&certify_profile::VERIFIED, 1);
                            let duplicate = accepted.iter().any(|root| {
                                root.chart.existence().center()
                                    == verified.chart.existence().center()
                            });
                            if !duplicate {
                                certify_profile::add(&certify_profile::ACCEPTED, 1);
                                accepted.push(verified);
                            }
                        }
                    }
                }
            }
        }
        if !accepted.is_empty() {
            break;
        }
    }
    if accepted.is_empty() {
        let separate_started = std::time::Instant::now();
        let separated = subdivision_separates(left, right);
        let separate_ns = separate_started.elapsed().as_nanos() as u64;
        certify_profile::add(&certify_profile::SEPARATE_NS, separate_ns);
        if !separated {
            certify_profile::add(&certify_profile::SEPARATE_FAILED_NS, separate_ns);
        }
        crate::boolean::witness::event_if("r2", "subdivision_separates", separated); // @witness(r2.subdivision_separates)
        if separated {
            return Ok(CertifiedTraceChain::from_charts(Vec::new()));
        }
        return Err(uncertifiable(
            RefusalKind::Conditioning,
            Backing::Inconclusive,
            "no transverse contact could be certified within the search budget",
        ));
    } else {
        crate::boolean::witness::event_if("r2", "subdivision_separates", false);
        // @witness(r2.subdivision_separates)
    }
    let mut charts = Vec::with_capacity(accepted.len());
    let mut enclosures = Vec::with_capacity(accepted.len());
    let mut graphs = Vec::new();
    for (chart_index, verified) in accepted.into_iter().enumerate() {
        let upgrade_started = std::time::Instant::now();
        let upgraded = upgrade_cell(left, right, &verified, chart_index);
        certify_profile::add(
            &certify_profile::UPGRADE_NS,
            upgrade_started.elapsed().as_nanos() as u64,
        );
        if let Some(cell) = upgraded {
            graphs.push(cell);
        }
        charts.push(verified.chart);
        enclosures.push(verified.enclosure);
    }
    Ok(CertifiedTraceChain::from_accepted_upgraded(
        charts, enclosures, graphs,
    ))
}

/// The B-spline / rational carrier over the RZ-29 seam.
#[derive(Clone, Copy, Debug, Default)]
pub struct BSplineCarrier;

impl Carrier for BSplineCarrier {
    fn eval(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<[f64; 3], Cause> {
        let patch = seam_patch(leaf, face)?;
        patch.eval(param[0], param[1])
    }

    fn jet(&self, leaf: &LeafSolid, face: FaceRef, param: FaceParam) -> Result<CarrierJet, Cause> {
        let patch = seam_patch(leaf, face)?;
        let (point, du, dv) = patch.jet(param[0], param[1])?;
        Ok(CarrierJet::new(point, du, dv))
    }

    fn enclose(
        &self,
        leaf: &LeafSolid,
        face: FaceRef,
        domain: [FaceParam; 2],
    ) -> Result<[[f64; 3]; 2], Cause> {
        let patch = seam_patch(leaf, face)?;
        patch.enclose(domain[0][0], domain[1][0], domain[0][1], domain[1][1])
    }

    fn invert(
        &self,
        leaves: &[LeafSolid],
        pair: FaceIncidencePair,
        _cover: &IntersectionCover,
    ) -> ClaimVerdict {
        let Some(left_leaf) = leaves.get(pair.left().leaf()) else {
            return ClaimVerdict::Uncertifiable(uncertifiable(
                RefusalKind::LeafComplexInvalid,
                Backing::Disproven,
                "the left face's leaf is outside the input slice",
            ));
        };
        let Some(right_leaf) = leaves.get(pair.right().leaf()) else {
            return ClaimVerdict::Uncertifiable(uncertifiable(
                RefusalKind::LeafComplexInvalid,
                Backing::Disproven,
                "the right face's leaf is outside the input slice",
            ));
        };
        let patch_started = std::time::Instant::now();
        let left = match seam_patch(left_leaf, pair.left()) {
            Ok(patch) => patch,
            Err(cause) => return ClaimVerdict::Uncertifiable(cause),
        };
        let right = match seam_patch(right_leaf, pair.right()) {
            Ok(patch) => patch,
            Err(cause) => return ClaimVerdict::Uncertifiable(cause),
        };
        certify_profile::add(
            &certify_profile::PATCH_NS,
            patch_started.elapsed().as_nanos() as u64,
        );
        match certify_intersection(&left, &right) {
            Ok(chain) if chain.is_empty() => ClaimVerdict::Refuted(TraceFailure::new(
                CARRIER_LINK,
                "the certified enclosure proves no transverse contact",
            )),
            Ok(chain) => ClaimVerdict::CertifiedChain(chain),
            Err(cause) => ClaimVerdict::Uncertifiable(cause),
        }
    }

    fn class(&self) -> CarrierFamily {
        CarrierFamily::BSpline
    }
}

/// The Stage-A1 exclusion oracle over one certified spline pair.
///
/// The Bernstein predicate restricts both homogeneous nets to the cell with
/// outward-rounded interval de Casteljau splits and evaluates the RZ-73
/// residual `F = (N_l W_r - N_r W_l) / (W_l W_r)`; a residual component
/// strictly off zero with a positive denominator excludes the whole cell. The
/// Krawczyk predicate wraps the four-parameter system: it picks a three-column
/// preconditioner at the cell midpoint and rejects the cell when the wrapped
/// image is disjoint from the cell on any axis.
#[derive(Clone, Debug)]
pub(crate) struct PairExclusionSystem {
    left: RationalPatch,
    right: RationalPatch,
}

impl PairExclusionSystem {
    /// Builds the oracle from the pair's authored seam patches.
    pub(crate) fn from_leaves(
        leaves: &[LeafSolid],
        pair: FaceIncidencePair,
    ) -> Result<Self, Cause> {
        let left_leaf = leaves.get(pair.left().leaf()).ok_or_else(|| {
            uncertifiable(
                RefusalKind::LeafComplexInvalid,
                Backing::Disproven,
                "the left face's leaf is outside the input slice",
            )
        })?;
        let right_leaf = leaves.get(pair.right().leaf()).ok_or_else(|| {
            uncertifiable(
                RefusalKind::LeafComplexInvalid,
                Backing::Disproven,
                "the right face's leaf is outside the input slice",
            )
        })?;
        Ok(Self {
            left: seam_patch(left_leaf, pair.left())?,
            right: seam_patch(right_leaf, pair.right())?,
        })
    }

    /// The componentwise Bernstein exclusion: the outward-rounded difference
    /// of the two patches' restricted sub-net hulls. `F = S_l - S_r` is
    /// separable, so a per-axis disjoint hull proves the residual is one-signed
    /// without forming the product of nets that live in different parameter
    /// spaces.
    fn bernstein_exclusion(&self, cell: [[f64; 2]; 4]) -> Option<ComponentWitness> {
        let left = self
            .left
            .interval_euclidean_hull([cell[0][0], cell[0][1]], [cell[1][0], cell[1][1]])?;
        let right = self
            .right
            .interval_euclidean_hull([cell[2][0], cell[2][1]], [cell[3][0], cell[3][1]])?;
        let mut best: Option<(f64, (f64, f64))> = None;
        for axis in 0..3 {
            let component = iv_sub(
                [left[axis][0], left[axis][1]],
                [right[axis][0], right[axis][1]],
            );
            let margin = if component[0] > 0.0 {
                component[0]
            } else if component[1] < 0.0 {
                -component[1]
            } else {
                continue;
            };
            if best.map_or(true, |(current, _)| margin > current) {
                best = Some((margin, (component[0], component[1])));
            }
        }
        let (_, component) = best?;
        ComponentWitness::bernstein(vec![component], 1.0)
    }
    /// The Krawczyk wrap: a 4x3 preconditioner at the midpoint and the wrapped
    /// image `m - A F(m) + (I - A J(Q))(Q - m)`. A disjoint image axis proves
    /// the cell contains no zero, and the difference interval is the recorded
    /// nonzero range witness.
    fn krawczyk_exclusion(&self, cell: [[f64; 2]; 4]) -> Option<ComponentWitness> {
        for interval in cell {
            if !interval[0].is_finite() || !interval[1].is_finite() || !(interval[0] < interval[1])
            {
                return None;
            }
        }
        let (jacobian, _) =
            interval_jacobian(&self.left, &self.right, cell[0], cell[1], cell[2], cell[3])?;
        let midpoint = [
            0.5 * cell[0][0] + 0.5 * cell[0][1],
            0.5 * cell[1][0] + 0.5 * cell[1][1],
            0.5 * cell[2][0] + 0.5 * cell[2][1],
            0.5 * cell[3][0] + 0.5 * cell[3][1],
        ];
        let (residual, columns) = pair_point(&self.left, &self.right, midpoint)?;
        let mut point_jacobian = [[0.0; 4]; 3];
        for row in 0..3 {
            for column in 0..4 {
                point_jacobian[row][column] = columns[column][row];
            }
        }
        // The minimum-norm right inverse `A = J^T (J J^T)^-1` at the midpoint.
        // It uses every parameter column, so the wrap is tighter than a
        // three-column inverse that discards one parameter.
        let mut gram = [[0.0; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                let mut sum = 0.0;
                for parameter in 0..4 {
                    sum += point_jacobian[row][parameter] * point_jacobian[column][parameter];
                }
                gram[row][column] = sum;
            }
        }
        let Some(gram_inverse) = invert3(gram) else {
            return None;
        };
        let mut preconditioner = [[0.0; 3]; 4];
        for parameter in 0..4 {
            for row in 0..3 {
                let mut sum = 0.0;
                for column in 0..3 {
                    sum += point_jacobian[column][parameter] * gram_inverse[column][row];
                }
                preconditioner[parameter][row] = sum;
            }
        }
        {
            let mut defect = [[[0.0, 0.0]; 4]; 4];
            for row in 0..4 {
                for column in 0..4 {
                    let mut sum = [0.0, 0.0];
                    for k in 0..3 {
                        sum = iv_add(
                            sum,
                            iv_mul(
                                [preconditioner[row][k], preconditioner[row][k]],
                                jacobian[k][column],
                            ),
                        );
                    }
                    let identity = if row == column { 1.0 } else { 0.0 };
                    defect[row][column] = iv_sub([identity, identity], sum);
                }
            }
            let mut image = [[0.0, 0.0]; 4];
            for row in 0..4 {
                let mut applied = [0.0, 0.0];
                for k in 0..3 {
                    applied = iv_add(
                        applied,
                        iv_mul(
                            [preconditioner[row][k], preconditioner[row][k]],
                            [residual[k], residual[k]],
                        ),
                    );
                }
                let mut correction = [0.0, 0.0];
                for column in 0..4 {
                    let offset = iv_sub(cell[column], [midpoint[column], midpoint[column]]);
                    correction = iv_add(correction, iv_mul(defect[row][column], offset));
                }
                image[row] = iv_add(iv_sub([midpoint[row], midpoint[row]], applied), correction);
            }
            for axis in 0..4 {
                let disjoint = image[axis][1] < cell[axis][0] || image[axis][0] > cell[axis][1];
                if disjoint {
                    let difference = iv_sub(image[axis], cell[axis]);
                    if let Some(witness) =
                        ComponentWitness::interval(vec![(difference[0], difference[1])])
                    {
                        return Some(witness);
                    }
                }
            }
        }
        None
    }

    /// Whether the first-order system is rank-deficient on the cell (the
    /// near-tangency class).
    fn near_tangency(&self, cell: [[f64; 2]; 4]) -> bool {
        let Some((jacobian, _)) =
            interval_jacobian(&self.left, &self.right, cell[0], cell[1], cell[2], cell[3])
        else {
            return false;
        };
        for excluded in 0..4 {
            let variables: Vec<usize> = (0..4).filter(|&index| index != excluded).collect();
            let (Some(&first), Some(&second), Some(&third)) =
                (variables.first(), variables.get(1), variables.get(2))
            else {
                continue;
            };
            let minor = [
                [jacobian[0][first], jacobian[0][second], jacobian[0][third]],
                [jacobian[1][first], jacobian[1][second], jacobian[1][third]],
                [jacobian[2][first], jacobian[2][second], jacobian[2][third]],
            ];
            if !iv_contains_zero(det3_interval(minor)) {
                return false;
            }
        }
        true
    }
}

impl ExclusionOracle for PairExclusionSystem {
    fn bernstein(&self, cell: [[f64; 2]; 4]) -> Option<ComponentWitness> {
        self.bernstein_exclusion(cell)
    }

    fn krawczyk(&self, cell: [[f64; 2]; 4]) -> Option<ComponentWitness> {
        self.krawczyk_exclusion(cell)
    }

    fn residue_cause(&self, cell: [[f64; 2]; 4]) -> ResidueCause {
        if self.near_tangency(cell) {
            ResidueCause::NearTangency
        } else {
            ResidueCause::Undecomposed
        }
    }
}

#[cfg(test)]
mod tests {
    use truck_epistemics::realize::CauseInfo;

    use super::*;
    use crate::boolean::nary::{FaceIncidencePair, FaceRef, LeafBoundary, LeafSolid, RationalNet};

    fn quad_boundary(spline: bool) -> LeafBoundary {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let carrier = if spline {
            CarrierClass::Spline
        } else {
            CarrierClass::Line
        };
        LeafBoundary::from_parts(
            vertices,
            vec![
                (
                    vec![0, 3, 2, 1],
                    vec![
                        carrier,
                        CarrierClass::Line,
                        CarrierClass::Line,
                        CarrierClass::Line,
                    ],
                ),
                (vec![4, 5, 6, 7], vec![CarrierClass::Line; 4]),
                (vec![0, 1, 5, 4], vec![CarrierClass::Line; 4]),
                (vec![1, 2, 6, 5], vec![CarrierClass::Line; 4]),
                (vec![2, 3, 7, 6], vec![CarrierClass::Line; 4]),
                (vec![3, 0, 4, 7], vec![CarrierClass::Line; 4]),
            ],
        )
        .expect("the cube is closed and oriented")
    }

    fn quad_leaf(spline: bool) -> LeafSolid {
        LeafSolid::from_boundary(1, quad_boundary(spline))
    }

    /// The spline quad with a carried degree-`(2, 2)` rational net whose centre
    /// control point is raised to `z = 1`. The corner controls are the authored
    /// loop corners, so the net is the patch R1 authored, not a loop resample.
    fn quad_leaf_with_net() -> LeafSolid {
        let plain = quad_boundary(true);
        let vertices = plain.vertices().to_vec();
        let face = plain.faces().first().expect("face 0");
        let corner = |index: usize| vertices[face.loop_()[index]];
        let mid = |a: [f64; 3], b: [f64; 3]| {
            [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ]
        };
        let (c0, c1, c2, c3) = (corner(0), corner(1), corner(2), corner(3));
        let net = RationalNet::from_parts(
            2,
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![
                c0,
                mid(c0, c1),
                c1,
                mid(c0, c3),
                [0.5, 0.5, 1.0],
                mid(c1, c2),
                c3,
                mid(c3, c2),
                c2,
            ],
            vec![1.0; 9],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .expect("a raised unit-weight net admits");
        let faces = plain
            .faces()
            .iter()
            .enumerate()
            .map(|(index, face)| {
                (
                    face.loop_().to_vec(),
                    face.carriers().to_vec(),
                    if index == 0 { Some(net.clone()) } else { None },
                )
            })
            .collect();
        let boundary = LeafBoundary::from_parts_with_nets(vertices, faces)
            .expect("the authored net rides the closed boundary");
        LeafSolid::from_boundary(1, boundary)
    }

    #[test]
    fn the_seam_patch_is_the_bilinear_control_net() {
        let leaf = quad_leaf(true);
        let carrier = BSplineCarrier;
        let face = FaceRef::new(0, 0);
        assert_eq!(
            carrier.eval(&leaf, face, [0.0, 0.0]).expect("corner"),
            [0.0, 0.0, 0.0]
        );
        assert_eq!(
            carrier.eval(&leaf, face, [1.0, 0.0]).expect("corner"),
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            carrier.eval(&leaf, face, [0.0, 1.0]).expect("corner"),
            [1.0, 0.0, 0.0]
        );
        assert_eq!(
            carrier.eval(&leaf, face, [1.0, 1.0]).expect("corner"),
            [1.0, 1.0, 0.0]
        );
    }

    #[test]
    fn the_carrier_evaluates_the_authored_net_not_the_loop_bilinear() {
        let leaf = quad_leaf_with_net();
        let carrier = BSplineCarrier;
        let face = FaceRef::new(0, 0);
        // The legacy loop bilinear is flat at z = 0; the carried net raises its
        // centre control point, so the two agree at the corners and differ at
        // the patch centre.
        assert_eq!(
            carrier.eval(&leaf, face, [0.0, 0.0]).expect("corner"),
            [0.0, 0.0, 0.0]
        );
        let centre = carrier.eval(&leaf, face, [0.5, 0.5]).expect("centre");
        assert!(
            (centre[2] - 0.25).abs() < 1.0e-12,
            "the carried quadratic net is the evaluated geometry: {centre:?}"
        );
        let legacy = quad_leaf(true);
        let flat = carrier
            .eval(&legacy, face, [0.5, 0.5])
            .expect("legacy centre");
        assert_eq!(flat[2], 0.0, "the loop bilinear stays flat");
    }

    #[test]
    fn the_jet_is_the_bilinear_derivative() {
        let leaf = quad_leaf(true);
        let carrier = BSplineCarrier;
        let jet = carrier
            .jet(&leaf, FaceRef::new(0, 0), [0.25, 0.75])
            .expect("jet");
        assert_eq!(jet.du(), [0.0, 1.0, 0.0]);
        assert_eq!(jet.dv(), [1.0, 0.0, 0.0]);
    }

    #[test]
    fn the_enclosure_contains_the_evaluated_image() {
        let leaf = quad_leaf(true);
        let carrier = BSplineCarrier;
        let face = FaceRef::new(0, 0);
        let box_ = carrier
            .enclose(&leaf, face, [[0.25, 0.25], [0.75, 0.75]])
            .expect("enclosure");
        for u in [0.25, 0.5, 0.75] {
            for v in [0.25, 0.5, 0.75] {
                let point = carrier.eval(&leaf, face, [u, v]).expect("sample");
                for axis in 0..3 {
                    assert!(point[axis] >= box_[0][axis]);
                    assert!(point[axis] <= box_[1][axis]);
                }
            }
        }
    }

    #[test]
    fn the_interval_restriction_contains_values_on_the_cell_edges() {
        let patch = RationalPatch::new(
            vec![
                [-500.0, 50.0, 650.0],
                [-450.0, 60.0, 640.0],
                [-520.0, 40.0, 660.0],
                [-510.0, 55.0, 655.0],
                [-498.0, 49.0, 653.0],
                [-451.0, 61.0, 641.0],
                [-519.0, 41.0, 659.0],
                [-509.0, 54.0, 656.0],
            ],
            vec![1.0, 1.1, 0.9, 1.05, 1.0, 1.08, 0.92, 1.02],
            3,
            1,
        )
        .expect("the patch admits");
        let cells = [
            ([0.749999925, 0.9999999], [0.375, 0.5]),
            ([0.0, 0.9999999], [0.0, 1.0]),
            ([0.25, 0.75], [0.2, 0.8]),
        ];
        for (u, v) in cells {
            let values = patch
                .interval_restricted_values(u, v)
                .expect("the interval restriction evaluates");
            let mut low = [f64::INFINITY; 3];
            let mut high = [f64::NEG_INFINITY; 3];
            for (i, row) in values[0].iter().enumerate() {
                for (j, _) in row.iter().enumerate() {
                    let weight = values[3][i][j];
                    assert!(weight[0] > 0.0);
                    for axis in 0..3 {
                        let value =
                            iv_div(values[axis][i][j], weight).expect("the weight is positive");
                        low[axis] = low[axis].min(value[0]);
                        high[axis] = high[axis].max(value[1]);
                    }
                }
            }
            for uu in [u[0], 0.5 * (u[0] + u[1]), u[1]] {
                for vv in [v[0], 0.5 * (v[0] + v[1]), v[1]] {
                    let point = patch.eval(uu, vv).expect("the patch evaluates");
                    for axis in 0..3 {
                        assert!(
                            low[axis] <= point[axis] && point[axis] <= high[axis],
                            "axis {axis} value {point:?} escapes the hull [{low:?}, {high:?}] \
                             at (u, v)=({uu}, {vv}) for cell {u:?} x {v:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_restricted_net_hull_excludes_where_the_natural_extension_cannot() {
        // A cubic in `u` whose control ordinates are [-1000, 3000, 3000, -1000]
        // and a constant right patch at x = 0. Over u in [0.25, 0.75] the left
        // curve is strictly positive, but the natural Bernstein-basis extension
        // still straddles zero because it keeps the original coefficients and
        // takes each basis range independently.
        let left = RationalPatch::new(
            vec![
                [-1000.0, 0.0, 0.0],
                [3000.0, 0.0, 0.0],
                [3000.0, 0.0, 0.0],
                [-1000.0, 0.0, 0.0],
                [-1000.0, 1.0, 0.0],
                [3000.0, 1.0, 0.0],
                [3000.0, 1.0, 0.0],
                [-1000.0, 1.0, 0.0],
            ],
            vec![1.0; 8],
            3,
            1,
        )
        .expect("the left patch admits");
        let right = RationalPatch::new(
            vec![
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            vec![1.0; 8],
            3,
            1,
        )
        .expect("the right patch admits");
        let system = PairExclusionSystem { left, right };
        let cell = [[0.25, 0.75], [0.0, 1.0], [0.25, 0.75], [0.0, 1.0]];
        let (_, natural) = interval_jacobian(
            &system.left,
            &system.right,
            cell[0],
            cell[1],
            cell[2],
            cell[3],
        )
        .expect("the natural extension evaluates");
        assert!(
            natural.iter().all(|component| iv_contains_zero(*component)),
            "the natural-basis extension cannot exclude this cell: {natural:?}"
        );
        let witness = system
            .bernstein(cell)
            .expect("the restricted-net hull excludes the cell");
        assert!(witness.lower_bound() > 0.0);
        assert!(witness.sign() != 0);
    }

    #[test]
    fn a_non_spline_face_still_carries_the_not_built_link() {
        let leaf = quad_leaf(false);
        let cause = BSplineCarrier
            .eval(&leaf, FaceRef::new(0, 0), [0.5, 0.5])
            .expect_err("a line face is not this carrier's input");
        assert_eq!(cause.evidence().residual.as_deref(), Some(CARRIER_LINK));
        assert_eq!(cause.backing(), Backing::NotBuilt);
    }

    #[test]
    fn a_disjoint_pair_is_certified_refuted() {
        let left = quad_leaf(true);
        let mut shifted = quad_boundary(true);
        let mut vertices = shifted.vertices().to_vec();
        for vertex in &mut vertices {
            vertex[0] += 10.0;
        }
        shifted = LeafBoundary::from_parts(
            vertices,
            shifted
                .faces()
                .iter()
                .map(|face| (face.loop_().to_vec(), face.carriers().to_vec()))
                .collect(),
        )
        .expect("the shifted cube is closed");
        let right = LeafSolid::from_boundary(2, shifted);
        let pair = FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(1, 0));
        let verdict = BSplineCarrier.invert(&[left, right], pair, &IntersectionCover::default());
        assert!(matches!(verdict, ClaimVerdict::Refuted(_)));
    }

    #[test]
    fn a_transverse_crossing_certifies_a_chart() {
        let left = RationalPatch::new(
            vec![
                [0.0, 0.0, 0.5],
                [1.0, 0.0, 0.5],
                [0.0, 1.0, 0.5],
                [1.0, 1.0, 0.5],
            ],
            vec![1.0; 4],
            1,
            1,
        )
        .expect("the horizontal patch admits");
        let right = RationalPatch::new(
            vec![
                [0.5, 0.0, 0.0],
                [0.5, 1.0, 0.0],
                [0.5, 0.0, 1.0],
                [0.5, 1.0, 1.0],
            ],
            vec![1.0; 4],
            1,
            1,
        )
        .expect("the vertical patch admits");
        let charts =
            certify_intersection_with(&left, &right, true, true).expect("the crossing certifies");
        assert!(!charts.is_empty());
        let upgraded = charts.graph_cell_count();
        eprintln!(
            "TT-3 synthetic crossing: graph_cells={upgraded}/{}",
            charts.len()
        );
        assert!(
            upgraded > 0,
            "at least one accepted root upgrades to a uniform GraphCell"
        );
        for cell in charts.cells() {
            crate::boolean::cert_check::check_graph_cell(cell)
                .expect("the carrier's graph cell satisfies check_graph");
        }
        let again = certify_intersection_with(&left, &right, true, true)
            .expect("the crossing certifies again");
        assert_eq!(charts, again, "two runs carry identical GraphCells (G11)");
    }

    #[test]
    fn rational_admission_normalizes_negative_weights() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let positive = RationalPatch::new(points.clone(), vec![1.0; 4], 1, 1).expect("admitted");
        let negative = RationalPatch::new(points, vec![-1.0; 4], 1, 1).expect("normalized");
        assert_eq!(
            positive.eval(0.25, 0.6).expect("point"),
            negative.eval(0.25, 0.6).expect("point")
        );
        assert!(negative.denominator_margin() > 0.0);
    }

    #[test]
    fn rational_admission_refuses_a_denominator_zero() {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let cause = RationalPatch::new(points.clone(), vec![1.0, -1.0, 1.0, -1.0], 1, 1)
            .expect_err("a sign change is a denominator zero");
        assert_eq!(cause.kind(), RefusalKind::WeightDegenerate);
        let cause = RationalPatch::new(points, vec![0.0; 4], 1, 1)
            .expect_err("the zero denominator is the obstruction");
        assert_eq!(cause.kind(), RefusalKind::WeightDegenerate);
    }
    /// The stack Bernstein bases equal the Vec bases bit for bit at every
    /// degree the stack path covers.
    #[test]
    fn stack_bernstein_bases_match_the_vec_bases_exactly() {
        for degree in 0..=STACK_DEGREE {
            for step in 0..=40 {
                let t = -0.1 + 1.2 * step as f64 / 40.0;
                let mut basis = [0.0; STACK_DEGREE + 1];
                let mut derivative = [0.0; STACK_DEGREE + 1];
                let mut scratch = [0.0; STACK_DEGREE + 1];
                bernstein_fill(degree, t, &mut basis);
                bernstein_derivative_fill(degree, t, &mut scratch, &mut derivative);
                let want = bernstein(degree, t);
                let want_derivative = bernstein_derivative(degree, t);
                for i in 0..=degree {
                    assert_eq!(
                        basis[i].to_bits(),
                        want[i].to_bits(),
                        "basis {degree} {t} {i}"
                    );
                    assert_eq!(
                        derivative[i].to_bits(),
                        want_derivative[i].to_bits(),
                        "derivative {degree} {t} {i}"
                    );
                }
            }
        }
    }

    /// A bilinear patch over the unit square in x, y with the given corner
    /// heights (corners in (0,0), (1,0), (0,1), (1,1) order).
    fn sheet(heights: [f64; 4]) -> RationalPatch {
        RationalPatch::new(
            vec![
                [0.0, 0.0, heights[0]],
                [0.0, 1.0, heights[2]],
                [1.0, 0.0, heights[1]],
                [1.0, 1.0, heights[3]],
            ],
            vec![1.0; 4],
            1,
            1,
        )
        .expect("bilinear sheet")
    }

    /// Two parallel tilted sheets 0.5 apart in z have overlapping whole
    /// boxes (the old disjoint test cannot decide them) and are proven apart
    /// by subdivision; crossing sheets and tolerance-coincident sheets are
    /// never proven apart.
    #[test]
    fn subdivision_separates_only_pairs_that_do_not_meet() {
        let low = sheet([0.0, 1.0, 1.0, 2.0]);
        let high = sheet([0.5, 1.5, 1.5, 2.5]);
        let low_box = low.enclose(0.0, 1.0, 0.0, 1.0).expect("box");
        let high_box = high.enclose(0.0, 1.0, 0.0, 1.0).expect("box");
        assert!((0..3)
            .all(|axis| low_box[0][axis] <= high_box[1][axis]
                && high_box[0][axis] <= low_box[1][axis]));
        assert!(subdivision_separates(&low, &high));
        assert!(subdivision_separates(&high, &low));

        let flat = sheet([0.5, 0.5, 0.5, 0.5]);
        let ramp = sheet([0.0, 1.0, 0.0, 1.0]);
        assert!(!subdivision_separates(&flat, &ramp));

        let glued = sheet([1.0e-9, 1.0 + 1.0e-9, 1.0 + 1.0e-9, 2.0 + 1.0e-9]);
        assert!(!subdivision_separates(&low, &glued));

        let verdict = certify_intersection(&low, &high).expect("separated pair is decided");
        assert!(verdict.is_empty());
    }

    #[test]
    fn rational_patch_enclose_hull_fallback_downgrades_grade_honestly() {
        // Quadratic-in-u patch whose positive denominator is certified via
        // Bernstein subdivision (minimum 0.255 > 0) despite a negative middle
        // control weight (-0.49). Over [0, 1]^2 without restriction splits,
        // `interval_euclidean_points` sees weight[0] <= 0 and triggers the
        // 1-ULP hull fallback, which must downgrade to FloatDecided.
        let patch = RationalPatch::new(
            vec![
                [0.0, 0.0, 0.0],
                [0.5, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.5, 1.0, 0.0],
                [1.0, 1.0, 0.0],
            ],
            vec![1.0, -0.49, 1.0, 1.0, -0.49, 1.0],
            2,
            1,
        )
        .expect("positive rational denominator admits");

        let (direct_bounds, scoped_grade) = super::with_enclosure_grade_scope(|| {
            patch.enclose(0.0, 1.0, 0.0, 1.0).expect("bounds")
        });
        let graded = patch
            .enclose_graded(0.0, 1.0, 0.0, 1.0)
            .expect("graded fallback");
        assert_eq!(graded.bounds, direct_bounds);
        assert_eq!(graded.grade, P2Grade::FloatDecided);
        assert_eq!(scoped_grade.worst(), &P2Grade::FloatDecided);

        // Positive-weight patch over [0, 1]^2 stays Certified.
        let positive = sheet([0.0, 0.0, 0.0, 0.0]);
        let (pos_bounds, pos_scope) = super::with_enclosure_grade_scope(|| {
            positive.enclose(0.0, 1.0, 0.0, 1.0).expect("pos")
        });
        let pos_graded = positive
            .enclose_graded(0.0, 1.0, 0.0, 1.0)
            .expect("pos graded");
        assert_eq!(pos_graded.bounds, pos_bounds);
        assert_eq!(pos_graded.grade, P2Grade::Certified);
        assert_eq!(pos_scope.worst(), &P2Grade::Certified);
    }
}
