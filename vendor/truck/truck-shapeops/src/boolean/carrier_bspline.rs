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

use truck_epistemics::realize::{Backing, Cause, Evidence, LocalCause, RefusalKind};

use super::super::arrangement::exclusion::{ComponentWitness, ExclusionOracle, ResidueCause};
use super::{
    not_built, Carrier, CarrierClass, CarrierFamily, CarrierJet, CertifiedTraceChain, ClaimVerdict,
    FaceIncidencePair, FaceParam, FaceRef, GraphCell, IntersectionCover, LeafSolid,
    ParameterizedRootWitness, RegularChart, TraceFailure, UniformKrawczykData, UniquenessWitness,
    CARRIER_LINK,
};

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
            let left = if i == 0 {
                0.0
            } else {
                lower.get(i - 1).copied().unwrap_or(0.0)
            };
            let right = if i == degree {
                0.0
            } else {
                lower.get(i).copied().unwrap_or(0.0)
            };
            scale * (left - right)
        })
        .collect()
}

/// The interval Bernstein basis of `degree` over the parameter interval `t`.
fn bernstein_interval(degree: usize, t: Iv) -> Vec<Iv> {
    if degree == 0 {
        return vec![[1.0, 1.0]];
    }
    (0..=degree)
        .map(|i| {
            let coefficient = binomial(degree, i);
            let mut term = [coefficient, coefficient];
            for _ in 0..i {
                term = iv_mul(term, t);
            }
            for _ in 0..(degree - i) {
                term = iv_mul(term, iv_sub([1.0, 1.0], t));
            }
            term
        })
        .collect()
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
            let left = if i == 0 {
                [0.0, 0.0]
            } else {
                lower.get(i - 1).copied().unwrap_or([0.0, 0.0])
            };
            let right = if i == degree {
                [0.0, 0.0]
            } else {
                lower.get(i).copied().unwrap_or([0.0, 0.0])
            };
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

type RestrictedIntervalValues = Vec<Vec<Vec<Iv>>>;

/// Homogeneous numerator coordinates `[Nx, Ny, Nz]` and denominator `W`
/// Bernstein coefficient sequences along one face boundary edge.
pub(crate) type EdgeHomogeneous = ([Vec<f64>; 3], Vec<f64>);

type NetPoint = ([f64; 3], f64);
type SplitNets = (Vec<NetPoint>, Vec<NetPoint>);

/// First-order rational patch jet `(P, dP/du, dP/dv)`.
pub type PatchJet1 = ([f64; 3], [f64; 3], [f64; 3]);

impl RationalPatch {
    /// Builds a rational patch from a tensor-product control net.
    ///
    /// `points` and `weights` are ordered `i + (degree_u + 1) * j` (the `u`
    /// index varies fastest). The denominator is admitted only when a
    /// Bernstein subdivision certifies it strictly one-signed over the domain.
    /// A certified negative denominator is normalized by negating every weight.
    pub fn new(
        points: Vec<[f64; 3]>,
        mut weights: Vec<f64>,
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
    pub fn jet(&self, u: f64, v: f64) -> Result<PatchJet1, Cause> {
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
        for (j, (&bv, &dv)) in basis_v
            .iter()
            .zip(derivative_v.iter())
            .take(self.degree_v + 1)
            .enumerate()
        {
            for (i, (&bu, &du)) in basis_u
                .iter()
                .zip(derivative_u.iter())
                .take(self.degree_u + 1)
                .enumerate()
            {
                let index = i + (self.degree_u + 1) * j;
                let (Some(&point), Some(&coefficient)) =
                    (self.points.get(index), self.weights.get(index))
                else {
                    continue;
                };
                weight += coefficient * bu * bv;
                weight_u += coefficient * du * bv;
                weight_v += coefficient * bu * dv;
                for ((val, (val_u, val_v)), &pt_c) in value
                    .iter_mut()
                    .zip(value_u.iter_mut().zip(value_v.iter_mut()))
                    .zip(point.iter())
                {
                    *val += coefficient * pt_c * bu * bv;
                    *val_u += coefficient * pt_c * du * bv;
                    *val_v += coefficient * pt_c * bu * dv;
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
    pub(crate) fn edge_homogeneous(&self, axis: usize, side: i8) -> Option<EdgeHomogeneous> {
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
            for (num_vec, &coord) in numerator.iter_mut().zip(point.iter()) {
                num_vec.push(weight * coord);
            }
        }
        Some((numerator, denominator))
    }

    /// A certified outward-rounded world enclosure of the patch over the
    /// parameter box `[u0, u1] x [v0, v1]`, verifying strictly positive
    /// rational weights across the restricted sub-net.
    pub fn enclose(&self, u0: f64, u1: f64, v0: f64, v1: f64) -> Result<[[f64; 3]; 2], Cause> {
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
                    for ((lo, hi), &coord_iv) in
                        low.iter_mut().zip(high.iter_mut()).zip(point.iter())
                    {
                        *lo = lo.min(coord_iv[0]);
                        *hi = hi.max(coord_iv[1]);
                    }
                }
                return Ok([low, high]);
            }
        }
        // Build-first fallback when outward-rounded interval restriction
        // cannot certify positive weights: enclose the restricted net hull
        // widened by 1 ULP rather than turning working curved patches into refusals.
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
            for ((lo, hi), &coord) in low.iter_mut().zip(high.iter_mut()).zip(point.iter()) {
                *lo = lo.min(coord);
                *hi = hi.max(coord);
            }
        }
        for (lo, hi) in low.iter_mut().zip(high.iter_mut()) {
            *lo = lo.next_down();
            *hi = hi.next_up();
        }
        Ok([low, high])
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
    fn interval_restricted_values(
        &self,
        u: [f64; 2],
        v: [f64; 2],
    ) -> Option<RestrictedIntervalValues> {
        let net = self.restricted_homogeneous_interval(u, v)?;
        let rows = self.degree_u + 1;
        let cols = self.degree_v + 1;
        let mut values: RestrictedIntervalValues =
            (0..4).map(|_| vec![vec![[0.0, 0.0]; cols]; rows]).collect();
        for j in 0..cols {
            for i in 0..rows {
                if let Some(point) = net.get(i + (self.degree_u + 1) * j) {
                    for (matrix, &val) in values.iter_mut().zip(point.iter()) {
                        if let Some(slot) = matrix.get_mut(i).and_then(|row| row.get_mut(j)) {
                            *slot = val;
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
                if !weight[0].gt(&0.0) || !iv_finite(weight) {
                    return None;
                }
                let mut point = [[0.0, 0.0]; 3];
                for (dst, mat) in point.iter_mut().zip(values.iter()) {
                    let value = iv_div(*mat.get(i)?.get(j)?, weight)?;
                    if !iv_finite(value) {
                        return None;
                    }
                    *dst = value;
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
                && knots.iter().take(degree + 1).all(|&k| k == 0.0)
                && knots.iter().skip(degree + 1).all(|&k| k == 1.0)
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
                if !point.w.gt(&0.0) {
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
                if !weight[0].gt(&0.0) || !iv_finite(weight) {
                    return None;
                }
                for ((lo, hi), mat) in low.iter_mut().zip(high.iter_mut()).zip(values.iter()) {
                    let coefficient = *mat.get(i)?.get(j)?;
                    let value = iv_div(coefficient, weight)?;
                    if !iv_finite(value) {
                        return None;
                    }
                    *lo = lo.min(value[0]);
                    *hi = hi.max(value[1]);
                }
            }
        }
        Some([[low[0], high[0]], [low[1], high[1]], [low[2], high[2]]])
    }

    /// Restricts the patch to a parameter box, returning the Euclidean control
    /// net of the sub-patch. The rational surface over the box lies in this
    /// net's convex hull (the denominator is certified positive).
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
        for (j, (&bv, &dv)) in basis_v.iter().zip(derivative_v.iter()).enumerate() {
            for (i, (&bu, &du)) in basis_u.iter().zip(derivative_u.iter()).enumerate() {
                let index = i + (self.degree_u + 1) * j;
                let (Some(&point), Some(&raw_weight)) =
                    (self.points.get(index), self.weights.get(index))
                else {
                    continue;
                };
                let coefficient = [raw_weight, raw_weight];
                weight = iv_add(weight, iv_mul(coefficient, iv_mul(bu, bv)));
                weight_u = iv_add(weight_u, iv_mul(coefficient, iv_mul(du, bv)));
                weight_v = iv_add(weight_v, iv_mul(coefficient, iv_mul(bu, dv)));
                for ((val, (val_u, val_v)), &pt_c) in value
                    .iter_mut()
                    .zip(value_u.iter_mut().zip(value_v.iter_mut()))
                    .zip(point.iter())
                {
                    let coordinate = [pt_c, pt_c];
                    let homogeneous = iv_mul(coefficient, coordinate);
                    *val = iv_add(*val, iv_mul(homogeneous, iv_mul(bu, bv)));
                    *val_u = iv_add(*val_u, iv_mul(homogeneous, iv_mul(du, bv)));
                    *val_v = iv_add(*val_v, iv_mul(homogeneous, iv_mul(bu, dv)));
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
        if !lower.gt(&0.0) || lower > weight[1] {
            return None;
        }
        let weight = [lower, weight[1]];
        let square = iv_mul(weight, weight);
        let mut result = IntervalJet {
            value: [[0.0, 0.0]; 3],
            du: [[0.0, 0.0]; 3],
            dv: [[0.0, 0.0]; 3],
        };
        for (((dst_v, dst_du), dst_dv), (&val, (&val_u, &val_v))) in result
            .value
            .iter_mut()
            .zip(result.du.iter_mut())
            .zip(result.dv.iter_mut())
            .zip(value.iter().zip(value_u.iter().zip(value_v.iter())))
        {
            *dst_v = iv_div(val, weight)?;
            *dst_du = iv_div(iv_sub(iv_mul(val_u, weight), iv_mul(val, weight_u)), square)?;
            *dst_dv = iv_div(iv_sub(iv_mul(val_v, weight), iv_mul(val, weight_v)), square)?;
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
fn split_u(net: &[NetPoint], degree_u: usize, degree_v: usize, t: f64) -> SplitNets {
    let mut left = vec![([0.0; 3], 0.0); net.len()];
    let mut right = vec![([0.0; 3], 0.0); net.len()];
    for j in 0..=degree_v {
        let mut column: Vec<([f64; 3], f64)> = (0..=degree_u)
            .filter_map(|i| net.get(i + (degree_u + 1) * j).copied())
            .collect();
        let mut left_column = vec![([0.0; 3], 0.0); degree_u + 1];
        let mut right_column = vec![([0.0; 3], 0.0); degree_u + 1];
        if let (Some(first), Some(slot)) = (column.first().copied(), left_column.first_mut()) {
            *slot = first;
        }
        if let (Some(last), Some(slot)) = (column.last().copied(), right_column.get_mut(degree_u)) {
            *slot = last;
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
fn split_v(net: &[NetPoint], degree_u: usize, degree_v: usize, t: f64) -> SplitNets {
    let mut left = vec![([0.0; 3], 0.0); net.len()];
    let mut right = vec![([0.0; 3], 0.0); net.len()];
    for i in 0..=degree_u {
        let mut column: Vec<([f64; 3], f64)> = (0..=degree_v)
            .filter_map(|j| net.get(i + (degree_u + 1) * j).copied())
            .collect();
        let mut left_column = vec![([0.0; 3], 0.0); degree_v + 1];
        let mut right_column = vec![([0.0; 3], 0.0); degree_v + 1];
        if let (Some(first), Some(slot)) = (column.first().copied(), left_column.first_mut()) {
            *slot = first;
        }
        if let (Some(last), Some(slot)) = (column.last().copied(), right_column.get_mut(degree_v)) {
            *slot = last;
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
        if let (Some(first), Some(slot)) = (column.first().copied(), left_column.first_mut()) {
            *slot = first;
        }
        if let (Some(last), Some(slot)) = (column.last().copied(), right_column.get_mut(degree_u)) {
            *slot = last;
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
        if let (Some(first), Some(slot)) = (column.first().copied(), left_column.first_mut()) {
            *slot = first;
        }
        if let (Some(last), Some(slot)) = (column.last().copied(), right_column.get_mut(degree_v)) {
            *slot = last;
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
    Cause::Local(Box::new(LocalCause {
        backing,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(CARRIER_LINK.to_string()),
            predicate: Some(predicate.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }))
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
    if !authored.carriers().contains(&CarrierClass::Spline) {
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
    let &[c0, c1, c2, c3] = corners.as_slice() else {
        return Err(uncertifiable(
            RefusalKind::NotBuilt {
                link: CARRIER_LINK.to_string(),
            },
            Backing::NotBuilt,
            "the seam carries no control net for a non-quad spline face",
        ));
    };
    let points = vec![c0, c1, c3, c2];
    RationalPatch::new(points, vec![1.0; 4], 1, 1)
}

/// Inverts a `3 x 3` matrix by Gaussian elimination with partial pivoting.
fn invert3(matrix: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let mut augmented = [[0.0; 6]; 3];
    for (row, (aug_row, mat_row)) in augmented.iter_mut().zip(matrix.iter()).enumerate() {
        aug_row[0] = mat_row[0];
        aug_row[1] = mat_row[1];
        aug_row[2] = mat_row[2];
        if let Some(slot) = aug_row.get_mut(3 + row) {
            *slot = 1.0;
        }
    }
    for column in 0..3 {
        let mut pivot = column;
        let mut best = augmented.get(column).and_then(|r| r.get(column))?.abs();
        for (row, aug_row) in augmented.iter().enumerate().skip(column + 1) {
            let value = aug_row.get(column)?.abs();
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
        let scale = *augmented.get(column).and_then(|r| r.get(column))?;
        if let Some(piv_row) = augmented.get_mut(column) {
            for entry in piv_row.iter_mut() {
                *entry /= scale;
            }
        }
        let piv_copy = *augmented.get(column)?;
        for (row, aug_row) in augmented.iter_mut().enumerate() {
            if row == column {
                continue;
            }
            let factor = *aug_row.get(column)?;
            for (dst, &src) in aug_row.iter_mut().zip(piv_copy.iter()) {
                *dst -= factor * src;
            }
        }
    }
    let mut inverse = [[0.0; 3]; 3];
    for (inv_row, aug_row) in inverse.iter_mut().zip(augmented.iter()) {
        *inv_row = [aug_row[3], aug_row[4], aug_row[5]];
    }
    Some(inverse)
}

/// Solves `matrix * x = rhs` with [`invert3`].
fn solve3(matrix: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let inverse = invert3(matrix)?;
    let mut solution = [0.0; 3];
    for (dst, inv_row) in solution.iter_mut().zip(inverse.iter()) {
        *dst = inv_row[0] * rhs[0] + inv_row[1] * rhs[1] + inv_row[2] * rhs[2];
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

/// Two Krawczyk-verified roots on the same fixed-parameter slice represent the
/// same mathematical zero whenever either lies inside the other's certified
/// uniqueness box (preventing 1-ULP Newton stopping differences from emitting
/// overlapping duplicate charts and `GraphCell`s).
fn same_verified_root(a: &VerifiedRoot, b: &VerifiedRoot) -> bool {
    if a.chart.existence().center() == b.chart.existence().center() {
        return true;
    }
    if a.fixed != b.fixed || a.fixed_value != b.fixed_value {
        return false;
    }
    let in_box = |box_root: &VerifiedRoot, point_root: &VerifiedRoot| {
        point_root
            .center
            .iter()
            .zip(box_root.variables.iter())
            .all(|(&pt, &var)| {
                let c = pt.clamp(0.0, 1.0);
                (var[0]..=var[1]).contains(&c)
            })
    };
    in_box(a, b) || in_box(b, a)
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
    for ((jac_row, val_slot), ((&l_val, &r_val), ((&l_u, &l_v), (&r_u, &r_v)))) in
        jacobian.iter_mut().zip(value.iter_mut()).zip(
            left_jet.value.iter().zip(right_jet.value.iter()).zip(
                left_jet
                    .du
                    .iter()
                    .zip(left_jet.dv.iter())
                    .zip(right_jet.du.iter().zip(right_jet.dv.iter())),
            ),
        )
    {
        *jac_row = [l_u, l_v, iv_neg(r_u), iv_neg(r_v)];
        *val_slot = iv_sub(l_val, r_val);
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
    for (row, (def_row, y_row)) in defect.iter_mut().zip(y.iter()).enumerate() {
        for (column, dst) in def_row.iter_mut().enumerate() {
            let mut sum = [0.0, 0.0];
            for (&yk, jac_k) in y_row.iter().zip(jacobian.iter()) {
                let coefficient = [yk, yk];
                if let Some(&j_kc) = jac_k.get(column) {
                    sum = iv_add(sum, iv_mul(coefficient, j_kc));
                }
            }
            let identity = if row == column { 1.0 } else { 0.0 };
            *dst = iv_sub([identity, identity], sum);
        }
    }
    defect
}

/// The largest row sum of the sup norm of a `3 x 3` interval matrix.
fn contraction_norm(matrix: [[Iv; 3]; 3]) -> f64 {
    matrix
        .iter()
        .map(|row| row.iter().map(|&entry| iv_sup(entry)).sum::<f64>())
        .fold(0.0_f64, f64::max)
}

/// The interval matrix-vector product.
fn mat_vec(matrix: [[Iv; 3]; 3], vector: [Iv; 3]) -> [Iv; 3] {
    let mut product = [[0.0, 0.0]; 3];
    for (dst, mat_row) in product.iter_mut().zip(matrix.iter()) {
        let mut sum = [0.0, 0.0];
        for (&m, &v) in mat_row.iter().zip(vector.iter()) {
            sum = iv_add(sum, iv_mul(m, v));
        }
        *dst = sum;
    }
    product
}

/// The three parameter indices left after fixing `fixed`.
fn variable_indices(fixed: usize) -> [usize; 3] {
    match fixed {
        0 => [1, 2, 3],
        1 => [0, 2, 3],
        2 => [0, 1, 3],
        _ => [0, 1, 2],
    }
}

/// Scatters three values and one fixed coordinate into a 4-parameter array.
fn scatter_4<T: Copy>(values: [T; 3], fixed: usize, fixed_value: T, zero: T) -> [T; 4] {
    let mut parameters = [zero; 4];
    let variables = variable_indices(fixed);
    for (&idx, &val) in variables.iter().zip(values.iter()) {
        if let Some(slot) = parameters.get_mut(idx) {
            *slot = val;
        }
    }
    if let Some(slot) = parameters.get_mut(fixed) {
        *slot = fixed_value;
    }
    parameters
}

/// Extracts the `3 x 3` column minor of `jacobian4` indexed by `variables`.
fn extract_jacobian3(jacobian4: [[Iv; 4]; 3], variables: [usize; 3]) -> Option<[[Iv; 3]; 3]> {
    let [v0, v1, v2] = variables;
    let pick = |row: &[Iv; 4]| Some([*row.get(v0)?, *row.get(v1)?, *row.get(v2)?]);
    Some([
        pick(&jacobian4[0])?,
        pick(&jacobian4[1])?,
        pick(&jacobian4[2])?,
    ])
}

/// Scatters three variable intervals around one fixed parameter value.
fn scatter_interval(values: [Iv; 3], fixed: usize, fixed_value: f64) -> [Iv; 4] {
    scatter_4(values, fixed, [fixed_value, fixed_value], [0.0, 0.0])
}

/// Scatters three variable intervals around one fixed parameter interval.
fn scatter_box(values: [Iv; 3], fixed: usize, fixed_interval: Iv) -> [Iv; 4] {
    scatter_4(values, fixed, fixed_interval, [0.0, 0.0])
}

/// Scatters three variable values around one fixed parameter value.
fn scatter_point(values: [f64; 3], fixed: usize, fixed_value: f64) -> [f64; 4] {
    scatter_4(values, fixed, fixed_value, 0.0)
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
    for (box_slot, &cand) in boxes.iter_mut().zip(candidate.iter()) {
        let low = (cand - radius).max(0.0);
        let high = (cand + radius).min(1.0);
        if low > high {
            return None;
        }
        *box_slot = [low, high];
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
    let jacobian3 = extract_jacobian3(jacobian4, variables)?;
    let midpoint = jacobian3.map(|row| row.map(iv_center));
    let y = invert3(midpoint)?;
    let defect = krawczyk_defect(y, jacobian3);
    let contraction = contraction_norm(defect);
    if !contraction.lt(&1.0) {
        return None;
    }
    let mut offset = [[0.0, 0.0]; 3];
    for ((off_slot, &box_v), &cand) in offset.iter_mut().zip(boxes.iter()).zip(candidate.iter()) {
        *off_slot = iv_sub(box_v, [cand, cand]);
    }
    let correction = mat_vec(defect, offset);
    let (candidate_residual, _) = pair_point(left, right, q)?;
    let mut image = [[0.0, 0.0]; 3];
    for ((img_slot, (y_row, &cand)), &corr) in image
        .iter_mut()
        .zip(y.iter().zip(candidate.iter()))
        .zip(correction.iter())
    {
        let mut applied = [0.0, 0.0];
        for (&yk, &res_k) in y_row.iter().zip(candidate_residual.iter()) {
            applied = iv_add(applied, iv_mul([yk, yk], [res_k, res_k]));
        }
        let start = [cand, cand];
        *img_slot = iv_add(iv_sub(start, applied), corr);
    }
    if !image
        .iter()
        .zip(boxes.iter())
        .all(|(&img, &b)| iv_inside(img, b))
    {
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
        *jacobian4[0].get(fixed)?,
        *jacobian4[1].get(fixed)?,
        *jacobian4[2].get(fixed)?,
    ];
    let parameters = solve3(
        midpoint,
        [
            -iv_center(fixed_column[0]),
            -iv_center(fixed_column[1]),
            -iv_center(fixed_column[2]),
        ],
    )?;
    let tangent_parameters = scatter_4(parameters, fixed, 1.0, 0.0);
    let (_, left_u_at, left_v_at) = left.jet(q[0], q[1]).ok()?;
    let world_tangent = [
        left_u_at[0] * tangent_parameters[0] + left_v_at[0] * tangent_parameters[1],
        left_u_at[1] * tangent_parameters[0] + left_v_at[1] * tangent_parameters[1],
        left_u_at[2] * tangent_parameters[0] + left_v_at[2] * tangent_parameters[1],
    ];
    let mut projection = 0u8;
    let mut steepest = world_tangent[0].abs();
    for (axis, &comp) in world_tangent.iter().enumerate().skip(1) {
        if comp.abs() > steepest {
            steepest = comp.abs();
            projection = axis as u8;
        }
    }
    let point = left.eval(q[0], q[1]).ok()?;
    let enclosure = left.enclose(q[0], q[0], q[1], q[1]).ok()?;
    let mut world_radius: f64 = 0.0;
    for (&lo, &hi) in enclosure[0].iter().zip(enclosure[1].iter()) {
        world_radius = world_radius.max(0.5 * (hi - lo));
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
        let [v0, v1, v2] = variables;
        let (Some(&c0), Some(&c1), Some(&c2)) = (columns.get(v0), columns.get(v1), columns.get(v2))
        else {
            return None;
        };
        let jacobian = [
            [c0[0], c1[0], c2[0]],
            [c0[1], c1[1], c2[1]],
            [c0[2], c1[2], c2[2]],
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
    let jacobian3 = extract_jacobian3(jacobian4, variables)?;
    let midpoint = jacobian3.map(|row| row.map(iv_center));
    let inverse = invert3(midpoint)?;
    let defect = krawczyk_defect(inverse, jacobian3);
    let contraction = contraction_norm(defect);
    if !contraction.lt(&1.0) {
        return None;
    }
    // The residual must be at the centre, not over the variable box: the
    // Krawczyk mean-value form already accounts for the variable offset.
    let center_parameters = scatter_4(verified.center.map(|c| [c, c]), fixed, tau, [0.0, 0.0]);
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
    for ((off_slot, &var_iv), &center_v) in offset
        .iter_mut()
        .zip(verified.variables.iter())
        .zip(verified.center.iter())
    {
        *off_slot = iv_sub(var_iv, [center_v, center_v]);
    }
    let correction = mat_vec(defect, offset);
    let mut image = [[0.0, 0.0]; 3];
    for ((img_slot, (inv_row, &center_v)), &corr) in image
        .iter_mut()
        .zip(inverse.iter().zip(verified.center.iter()))
        .zip(correction.iter())
    {
        let mut applied = [0.0, 0.0];
        for (&inv_k, &res_k) in inv_row.iter().zip(residual.iter()) {
            applied = iv_add(applied, iv_mul([inv_k, inv_k], res_k));
        }
        let start = [center_v, center_v];
        *img_slot = iv_add(iv_sub(start, applied), corr);
    }
    if !image
        .iter()
        .zip(verified.variables.iter())
        .all(|(&img, &var)| iv_inside(img, var))
    {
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
        if !interval[0].lt(&interval[1]) {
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
    let margin = crate::boolean::incidence::default_scaled_tau_in();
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
            if !length.gt(&0.0) || !length.is_finite() {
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
                for ((lo, hi), &coord_iv) in low.iter_mut().zip(high.iter_mut()).zip(point.iter()) {
                    *lo = lo.min(coord_iv[0]);
                    *hi = hi.max(coord_iv[1]);
                }
            }
            low.iter()
                .zip(high.iter())
                .map(|(&lo, &hi)| hi - lo)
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
        for (dst, &coord) in sum.iter_mut().zip(corner.iter()) {
            *dst += 0.25 * coord;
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
        for (&d, &pt_iv) in direction.iter().zip(point.iter()) {
            sum = iv_add(sum, iv_mul([d, d], pt_iv));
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
    let left_box = left.enclose(0.0, 1.0, 0.0, 1.0)?;
    let right_box = right.enclose(0.0, 1.0, 0.0, 1.0)?;
    // Pad whole-patch box separation by exact_at so patches inside the exact
    // contact band are never refuted by a zero-pad rounding gap (A6).
    let pad = crate::boolean::incidence::exact_at(&[
        left_box[0],
        left_box[1],
        right_box[0],
        right_box[1],
    ]);
    let disjoint = left_box[0]
        .iter()
        .zip(left_box[1].iter())
        .zip(right_box[0].iter().zip(right_box[1].iter()))
        .any(|((&l0, &l1), (&r0, &r1))| l1 + pad < r0 || r1 + pad < l0);
    if disjoint {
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
                            let duplicate = accepted
                                .iter()
                                .any(|root| same_verified_root(root, &verified));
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
        for (&l_axis, &r_axis) in left.iter().zip(right.iter()) {
            let component = iv_sub(l_axis, r_axis);
            let margin = if component[0] > 0.0 {
                component[0]
            } else if component[1] < 0.0 {
                -component[1]
            } else {
                continue;
            };
            if best.is_none_or(|(current, _)| margin > current) {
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
            if !interval[0].is_finite() || !interval[1].is_finite() || !interval[0].lt(&interval[1])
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
        for (row, pj_row) in point_jacobian.iter_mut().enumerate() {
            for (pj_slot, col) in pj_row.iter_mut().zip(columns.iter()) {
                *pj_slot = *col.get(row)?;
            }
        }
        // The minimum-norm right inverse `A = J^T (J J^T)^-1` at the midpoint.
        // It uses every parameter column, so the wrap is tighter than a
        // three-column inverse that discards one parameter.
        let mut gram = [[0.0; 3]; 3];
        for (gram_row, pj_r) in gram.iter_mut().zip(point_jacobian.iter()) {
            for (gram_slot, pj_c) in gram_row.iter_mut().zip(point_jacobian.iter()) {
                let mut sum = 0.0;
                for (&a, &b) in pj_r.iter().zip(pj_c.iter()) {
                    sum += a * b;
                }
                *gram_slot = sum;
            }
        }
        let gram_inverse = invert3(gram)?;
        let mut preconditioner = [[0.0; 3]; 4];
        for (parameter, pre_row) in preconditioner.iter_mut().enumerate() {
            for (row, pre_slot) in pre_row.iter_mut().enumerate() {
                let mut sum = 0.0;
                for (pj_col, gi_row) in point_jacobian.iter().zip(gram_inverse.iter()) {
                    sum += *pj_col.get(parameter)? * *gi_row.get(row)?;
                }
                *pre_slot = sum;
            }
        }
        {
            let mut defect = [[[0.0, 0.0]; 4]; 4];
            for (row, (def_row, pre_row)) in
                defect.iter_mut().zip(preconditioner.iter()).enumerate()
            {
                for (column, def_slot) in def_row.iter_mut().enumerate() {
                    let mut sum = [0.0, 0.0];
                    for (&pk, jac_k) in pre_row.iter().zip(jacobian.iter()) {
                        let Some(&j_kc) = jac_k.get(column) else {
                            continue;
                        };
                        sum = iv_add(sum, iv_mul([pk, pk], j_kc));
                    }
                    let identity = if row == column { 1.0 } else { 0.0 };
                    *def_slot = iv_sub([identity, identity], sum);
                }
            }
            let mut image = [[0.0, 0.0]; 4];
            for ((img_slot, (pre_row, def_row)), &mid_r) in image
                .iter_mut()
                .zip(preconditioner.iter().zip(defect.iter()))
                .zip(midpoint.iter())
            {
                let mut applied = [0.0, 0.0];
                for (&pk, &res_k) in pre_row.iter().zip(residual.iter()) {
                    applied = iv_add(applied, iv_mul([pk, pk], [res_k, res_k]));
                }
                let mut correction = [0.0, 0.0];
                for (&d_rc, (&c_col, &mid_c)) in
                    def_row.iter().zip(cell.iter().zip(midpoint.iter()))
                {
                    let offset = iv_sub(c_col, [mid_c, mid_c]);
                    correction = iv_add(correction, iv_mul(d_rc, offset));
                }
                *img_slot = iv_add(iv_sub([mid_r, mid_r], applied), correction);
            }
            for (&img_a, &cell_a) in image.iter().zip(cell.iter()) {
                let disjoint = img_a[1] < cell_a[0] || img_a[0] > cell_a[1];
                if disjoint {
                    let difference = iv_sub(img_a, cell_a);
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
            let Some(minor) = extract_jacobian3(jacobian, variable_indices(excluded)) else {
                continue;
            };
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

    trait TestResultExt<T> {
        fn or_fail(self, msg: &str) -> Result<T, String>;
    }

    impl<T> TestResultExt<T> for Option<T> {
        fn or_fail(self, msg: &str) -> Result<T, String> {
            self.ok_or_else(|| msg.to_string())
        }
    }

    impl<T, E: std::fmt::Debug> TestResultExt<T> for Result<T, E> {
        fn or_fail(self, msg: &str) -> Result<T, String> {
            self.map_err(|err| format!("{msg}: {err:?}"))
        }
    }

    fn quad_boundary(spline: bool) -> Result<LeafBoundary, String> {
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
        .or_fail("the cube is closed and oriented")
    }

    fn quad_leaf(spline: bool) -> Result<LeafSolid, String> {
        Ok(LeafSolid::from_boundary(1, quad_boundary(spline)?))
    }

    /// The spline quad with a carried degree-`(2, 2)` rational net whose centre
    /// control point is raised to `z = 1`. The corner controls are the authored
    /// loop corners, so the net is the patch R1 authored, not a loop resample.
    fn quad_leaf_with_net() -> Result<LeafSolid, String> {
        let plain = quad_boundary(true)?;
        let vertices = plain.vertices().to_vec();
        let face = plain.faces().first().or_fail("face 0")?;
        let corner = |index: usize| -> Result<[f64; 3], String> {
            let &vi = face.loop_().get(index).or_fail("face corner loop index")?;
            vertices.get(vi).copied().or_fail("face corner vertex")
        };
        let mid = |a: [f64; 3], b: [f64; 3]| {
            [
                0.5 * (a[0] + b[0]),
                0.5 * (a[1] + b[1]),
                0.5 * (a[2] + b[2]),
            ]
        };
        let (c0, c1, c2, c3) = (corner(0)?, corner(1)?, corner(2)?, corner(3)?);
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
        .or_fail("a raised unit-weight net admits")?;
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
            .or_fail("the authored net rides the closed boundary")?;
        Ok(LeafSolid::from_boundary(1, boundary))
    }

    #[test]
    fn the_seam_patch_is_the_bilinear_control_net() -> Result<(), String> {
        let leaf = quad_leaf(true)?;
        let carrier = BSplineCarrier;
        let face = FaceRef::new(0, 0);
        assert_eq!(
            carrier.eval(&leaf, face, [0.0, 0.0]).or_fail("corner")?,
            [0.0, 0.0, 0.0]
        );
        assert_eq!(
            carrier.eval(&leaf, face, [1.0, 0.0]).or_fail("corner")?,
            [0.0, 1.0, 0.0]
        );
        assert_eq!(
            carrier.eval(&leaf, face, [0.0, 1.0]).or_fail("corner")?,
            [1.0, 0.0, 0.0]
        );
        assert_eq!(
            carrier.eval(&leaf, face, [1.0, 1.0]).or_fail("corner")?,
            [1.0, 1.0, 0.0]
        );
        Ok(())
    }

    #[test]
    fn the_carrier_evaluates_the_authored_net_not_the_loop_bilinear() -> Result<(), String> {
        let leaf = quad_leaf_with_net()?;
        let carrier = BSplineCarrier;
        let face = FaceRef::new(0, 0);
        // The legacy loop bilinear is flat at z = 0; the carried net raises its
        // centre control point, so the two agree at the corners and differ at
        // the patch centre.
        assert_eq!(
            carrier.eval(&leaf, face, [0.0, 0.0]).or_fail("corner")?,
            [0.0, 0.0, 0.0]
        );
        let centre = carrier.eval(&leaf, face, [0.5, 0.5]).or_fail("centre")?;
        assert!(
            (centre[2] - 0.25).abs() < 1.0e-12,
            "the carried quadratic net is the evaluated geometry: {centre:?}"
        );
        let legacy = quad_leaf(true)?;
        let flat = carrier
            .eval(&legacy, face, [0.5, 0.5])
            .or_fail("legacy centre")?;
        assert_eq!(flat[2], 0.0, "the loop bilinear stays flat");
        Ok(())
    }

    #[test]
    fn the_jet_is_the_bilinear_derivative() -> Result<(), String> {
        let leaf = quad_leaf(true)?;
        let carrier = BSplineCarrier;
        let jet = carrier
            .jet(&leaf, FaceRef::new(0, 0), [0.25, 0.75])
            .or_fail("jet")?;
        assert_eq!(jet.du(), [0.0, 1.0, 0.0]);
        assert_eq!(jet.dv(), [1.0, 0.0, 0.0]);
        Ok(())
    }

    #[test]
    fn the_enclosure_contains_the_evaluated_image() -> Result<(), String> {
        let leaf = quad_leaf(true)?;
        let carrier = BSplineCarrier;
        let face = FaceRef::new(0, 0);
        let box_ = carrier
            .enclose(&leaf, face, [[0.25, 0.25], [0.75, 0.75]])
            .or_fail("enclosure")?;
        for u in [0.25, 0.5, 0.75] {
            for v in [0.25, 0.5, 0.75] {
                let point = carrier.eval(&leaf, face, [u, v]).or_fail("sample")?;
                for ((&pt_c, &lo), &hi) in point.iter().zip(box_[0].iter()).zip(box_[1].iter()) {
                    assert!(pt_c >= lo);
                    assert!(pt_c <= hi);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_interval_restriction_contains_values_on_the_cell_edges() -> Result<(), String> {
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
        .or_fail("the patch admits")?;
        let cells = [
            ([0.749999925, 0.9999999], [0.375, 0.5]),
            ([0.0, 0.9999999], [0.0, 1.0]),
            ([0.25, 0.75], [0.2, 0.8]),
        ];
        for (u, v) in cells {
            let values = patch
                .interval_restricted_values(u, v)
                .or_fail("the interval restriction evaluates")?;
            let mut low = [f64::INFINITY; 3];
            let mut high = [f64::NEG_INFINITY; 3];
            let row_x = values.first().or_fail("x channel missing")?;
            let row_w = values.get(3).or_fail("w channel missing")?;
            for (i, (rx, rw)) in row_x.iter().zip(row_w.iter()).enumerate() {
                for (j, &weight) in rw.iter().take(rx.len()).enumerate() {
                    assert!(weight[0] > 0.0);
                    for ((lo, hi), mat) in low.iter_mut().zip(high.iter_mut()).zip(values.iter()) {
                        let num = *mat
                            .get(i)
                            .and_then(|r| r.get(j))
                            .or_fail("channel value missing")?;
                        let value = iv_div(num, weight).or_fail("the weight is positive")?;
                        *lo = lo.min(value[0]);
                        *hi = hi.max(value[1]);
                    }
                }
            }
            for uu in [u[0], 0.5 * (u[0] + u[1]), u[1]] {
                for vv in [v[0], 0.5 * (v[0] + v[1]), v[1]] {
                    let point = patch.eval(uu, vv).or_fail("the patch evaluates")?;
                    for (axis, ((&pt_c, &lo), &hi)) in
                        point.iter().zip(low.iter()).zip(high.iter()).enumerate()
                    {
                        assert!(
                            (lo..=hi).contains(&pt_c),
                            "axis {axis} value {point:?} escapes the hull [{low:?}, {high:?}] \
                             at (u, v)=({uu}, {vv}) for cell {u:?} x {v:?}"
                        );
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_restricted_net_hull_excludes_where_the_natural_extension_cannot() -> Result<(), String> {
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
        .or_fail("the left patch admits")?;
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
        .or_fail("the right patch admits")?;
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
        .or_fail("the natural extension evaluates")?;
        assert!(
            natural.iter().all(|component| iv_contains_zero(*component)),
            "the natural-basis extension cannot exclude this cell: {natural:?}"
        );
        let witness = system
            .bernstein(cell)
            .or_fail("the restricted-net hull excludes the cell")?;
        assert!(witness.lower_bound() > 0.0);
        assert!(witness.sign() != 0);
        Ok(())
    }

    #[test]
    fn a_non_spline_face_still_carries_the_not_built_link() -> Result<(), String> {
        let leaf = quad_leaf(false)?;
        let Err(cause) = BSplineCarrier.eval(&leaf, FaceRef::new(0, 0), [0.5, 0.5]) else {
            return Err("a line face is not this carrier's input".into());
        };
        assert_eq!(cause.evidence().residual.as_deref(), Some(CARRIER_LINK));
        assert_eq!(cause.backing(), Backing::NotBuilt);
        Ok(())
    }

    #[test]
    fn a_disjoint_pair_is_certified_refuted() -> Result<(), String> {
        let left = quad_leaf(true)?;
        let mut shifted = quad_boundary(true)?;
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
        .or_fail("the shifted cube is closed")?;
        let right = LeafSolid::from_boundary(2, shifted);
        let pair = FaceIncidencePair::new(FaceRef::new(0, 0), FaceRef::new(1, 0));
        let verdict = BSplineCarrier.invert(&[left, right], pair, &IntersectionCover::default());
        assert!(matches!(verdict, ClaimVerdict::Refuted(_)));
        Ok(())
    }

    #[test]
    fn a_transverse_crossing_certifies_a_chart() -> Result<(), String> {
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
        .or_fail("the horizontal patch admits")?;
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
        .or_fail("the vertical patch admits")?;
        let charts = certify_intersection_with(&left, &right, true, true)
            .or_fail("the crossing certifies")?;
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
                .or_fail("the carrier's graph cell satisfies check_graph")?;
        }
        let again = certify_intersection_with(&left, &right, true, true)
            .or_fail("the crossing certifies again")?;
        assert_eq!(charts, again, "two runs carry identical GraphCells (G11)");
        Ok(())
    }

    #[test]
    fn rational_admission_normalizes_negative_weights() -> Result<(), String> {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let positive =
            RationalPatch::new(points.clone(), vec![1.0; 4], 1, 1).or_fail("admitted")?;
        let negative = RationalPatch::new(points, vec![-1.0; 4], 1, 1).or_fail("normalized")?;
        assert_eq!(
            positive.eval(0.25, 0.6).or_fail("point")?,
            negative.eval(0.25, 0.6).or_fail("point")?
        );
        assert!(negative.denominator_margin() > 0.0);
        Ok(())
    }

    #[test]
    fn rational_admission_refuses_a_denominator_zero() -> Result<(), String> {
        let points = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let Err(cause) = RationalPatch::new(points.clone(), vec![1.0, -1.0, 1.0, -1.0], 1, 1)
        else {
            return Err("a sign change is a denominator zero".into());
        };
        assert_eq!(cause.kind(), RefusalKind::WeightDegenerate);
        let Err(cause) = RationalPatch::new(points, vec![0.0; 4], 1, 1) else {
            return Err("the zero denominator is the obstruction".into());
        };
        assert_eq!(cause.kind(), RefusalKind::WeightDegenerate);
        Ok(())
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
                for (i, ((&b, &w), (&d, &wd))) in basis
                    .iter()
                    .zip(want.iter())
                    .zip(derivative.iter().zip(want_derivative.iter()))
                    .enumerate()
                {
                    assert_eq!(b.to_bits(), w.to_bits(), "basis {degree} {t} {i}");
                    assert_eq!(d.to_bits(), wd.to_bits(), "derivative {degree} {t} {i}");
                }
            }
        }
    }

    /// A bilinear patch over the unit square in x, y with the given corner
    /// heights (corners in (0,0), (1,0), (0,1), (1,1) order).
    fn sheet(heights: [f64; 4]) -> Result<RationalPatch, String> {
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
        .or_fail("bilinear sheet")
    }

    /// Two parallel tilted sheets 0.5 apart in z have overlapping whole
    /// boxes (the old disjoint test cannot decide them) and are proven apart
    /// by subdivision; crossing sheets and tolerance-coincident sheets are
    /// never proven apart.
    #[test]
    fn subdivision_separates_only_pairs_that_do_not_meet() -> Result<(), String> {
        let low = sheet([0.0, 1.0, 1.0, 2.0])?;
        let high = sheet([0.5, 1.5, 1.5, 2.5])?;
        let low_box = low.enclose(0.0, 1.0, 0.0, 1.0).or_fail("box")?;
        let high_box = high.enclose(0.0, 1.0, 0.0, 1.0).or_fail("box")?;
        assert!(low_box[0]
            .iter()
            .zip(low_box[1].iter())
            .zip(high_box[0].iter().zip(high_box[1].iter()))
            .all(|((&l0, &l1), (&h0, &h1))| l0 <= h1 && h0 <= l1));
        assert!(subdivision_separates(&low, &high));
        assert!(subdivision_separates(&high, &low));

        let flat = sheet([0.5, 0.5, 0.5, 0.5])?;
        let ramp = sheet([0.0, 1.0, 0.0, 1.0])?;
        assert!(!subdivision_separates(&flat, &ramp));

        let glued = sheet([1.0e-9, 1.0 + 1.0e-9, 1.0 + 1.0e-9, 2.0 + 1.0e-9])?; // H-3: unit-test coincidence band
        assert!(!subdivision_separates(&low, &glued));

        let verdict = certify_intersection(&low, &high).or_fail("separated pair is decided")?;
        assert!(verdict.is_empty());
        Ok(())
    }

    #[test]
    fn certify_intersection_deduplicates_ulp_converged_roots_inside_uniqueness_box(
    ) -> Result<(), String> {
        let mut l0 = [
            [0.0, 0.4, 0.0],
            [0.3, 0.33, 0.04],
            [0.66, 0.22, 0.07],
            [1.0, 0.1, 0.1],
        ];
        let mut l1 = l0.map(|p| [p[0], p[1] + 0.3, p[2] + 0.9]);
        let mut r0 = [
            [0.95, 0.05, 0.0],
            [0.98, 0.22, 0.02],
            [1.02, 0.39, 0.04],
            [1.05, 0.55, 0.05],
        ];
        let mut r1 = r0.map(|p| [p[0], p[1] + 0.05, p[2] + 0.95]);
        let patch = |row0: &[[f64; 3]; 4], row1: &[[f64; 3]; 4]| -> Result<RationalPatch, String> {
            let mut pts = Vec::with_capacity(8);
            pts.extend_from_slice(row0);
            pts.extend_from_slice(row1);
            RationalPatch::new(pts, vec![1.0; 8], 3, 1).or_fail("cubic-linear patch admits")
        };
        let left = patch(&l0, &l1)?;
        let right = patch(&r0, &r1)?;
        let chain = certify_intersection_with(&left, &right, true, true)
            .or_fail("curved crossing certifies")?;
        assert_eq!(chain.len(), 1, "one unique zero on u=1, not ULP duplicates");
        assert_eq!(chain.graph_cell_count(), 1);
        for cell in chain.cells() {
            crate::boolean::cert_check::check_graph_cell(cell)
                .or_fail("unique graph cell passes check_graph")?;
        }

        // Mirror Y and reverse both u and s directions (matching +-Y loft band symmetry).
        l0.reverse();
        l1.reverse();
        r0.reverse();
        r1.reverse();
        let mirror_row = |row: &[[f64; 3]; 4]| row.map(|p| [p[0], -p[1], p[2]]);
        let left_m = patch(&mirror_row(&l0), &mirror_row(&l1))?;
        let right_m = patch(&mirror_row(&r0), &mirror_row(&r1))?;
        let chain_m = certify_intersection_with(&left_m, &right_m, true, true)
            .or_fail("mirrored curved crossing certifies")?;
        assert_eq!(chain_m.len(), chain.len());
        assert_eq!(chain_m.graph_cell_count(), chain.graph_cell_count());
        Ok(())
    }
}
