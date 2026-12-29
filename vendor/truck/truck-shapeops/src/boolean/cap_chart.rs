#![deny(clippy::unwrap_used)]

//! HEADREST-1 / CAP-1: the exact planar chart of a loft end-cap triangle.
//!
//! The loft cap is an ear-clipped planar triangle with loop `[a, b, c]`. The
//! old tensor chart `[a, b, c, c]` collapsed its whole `v = 1` row onto `c`,
//! so the chart had a zero-length parameter edge and a zero Jacobian there.
//! It also mapped only the authored `b -> c` ring edge to its recorded spline.
//!
//! This module builds the exact planar chart. Each of the three loop edges is a
//! rational Bezier span (a degree-one chord when the edge is a line or an
//! interior diagonal). The chart is
//!
//! ```text
//! S(u, v) = A(u) + u (C(v) - b) + v (1 - u) Q(u),
//! ```
//!
//! where `A(u)` is the `a -> b` edge, `C(v)` the `b -> c` edge and the diagonal
//! `u = v` is the `a -> c` edge. `Q` is chosen so that
//!
//! ```text
//! A(t) + t (C(t) - b) + t (1 - t) Q(t) = E(t),
//! ```
//!
//! with `E(t)` the `a -> c` edge. Writing `N(t) = E(t) - A(t) - t C(t) + t b`,
//! `Q = N / (t (1 - t))`: `N(0) = N(1) = 0` because the three edge curves share
//! their corners, so the division is exact. The construction is done in
//! homogeneous coordinates, so a rational edge curve is reproduced exactly; the
//! three parameter edges of the chart's UV triangle `[(0,0), (1,0), (1,1)]` are
//! exactly `a -> b` (`v = 0`), `b -> c` (`u = 1`) and `c -> a` (the diagonal
//! `u = v`, traversed backwards).
//!
//! When only the `b -> c` edge is authored (the common one-rim-edge cap) the
//! reduction below keeps the original ruled chart, whose `u = 0` row is chosen
//! so the diagonal is the straight chord.

use super::nary::RationalNet;

/// The clamped degree-one knot vector of a straight span.
fn line_knots() -> Vec<f64> {
    vec![0.0, 0.0, 1.0, 1.0] // H-3: unit parameter interval
}

/// The clamped single-span knot vector of a degree-`degree` Bezier.
fn bezier_knots(degree: usize) -> Vec<f64> {
    let mut knots = vec![0.0; degree + 1]; // H-3: unit parameter interval
    knots.extend(std::iter::repeat_n(1.0, degree + 1)); // H-3: unit parameter interval
    knots
}

/// One validated loop edge: Euclidean control points and positive weights, in
/// the traversal direction the face loop walks it.
struct EdgeCurve {
    points: Vec<[f64; 3]>,
    weights: Vec<f64>,
}

impl EdgeCurve {
    fn degree(&self) -> usize {
        self.points.len().saturating_sub(1)
    }

    fn reversed(&self) -> Self {
        let mut points = self.points.clone();
        points.reverse();
        let mut weights = self.weights.clone();
        weights.reverse();
        Self { points, weights }
    }

    fn homogeneous(&self) -> Vec<[f64; 4]> {
        self.points
            .iter()
            .zip(self.weights.iter())
            .map(|(point, weight)| {
                [
                    point[0] * weight,
                    point[1] * weight,
                    point[2] * weight,
                    *weight,
                ]
            })
            .collect()
    }
}

/// Validates one loop-edge row. An empty row is the straight chord `start ->
/// end`; a non-empty row must be a well-formed rational span with positive
/// weights and must start and end at `start` and `end` in traversal order.
fn validated_edge(
    controls: &[[f64; 3]],
    weights: &[f64],
    start: [f64; 3],
    end: [f64; 3],
    scale: f64,
) -> Option<EdgeCurve> {
    if controls.is_empty() && weights.is_empty() {
        return Some(EdgeCurve {
            points: vec![start, end], // H-3: unit weights of the straight chord
            weights: vec![1.0, 1.0],  // H-3: unit weights of the straight chord
        });
    }
    if controls.len() < 2 || controls.len() != weights.len() {
        return None;
    }
    if !same_point(controls.first().copied(), start, scale)
        || !same_point(controls.last().copied(), end, scale)
    {
        return None;
    }
    if controls
        .iter()
        .flat_map(|point| point.iter())
        .any(|coordinate| !coordinate.is_finite())
        || weights
            .iter()
            .any(|weight| !weight.is_finite() || *weight <= 0.0)
    {
        return None;
    }
    Some(EdgeCurve {
        points: controls.to_vec(),
        weights: weights.to_vec(),
    })
}

/// The exact planar chart of the cap triangle `[a, b, c]`.
///
/// `ab_controls`/`ab_weights` are the authored `a -> b` edge, `bc_*` the
/// `b -> c` edge and `ca_*` the `c -> a` edge, each in traversal order. An empty
/// row means the edge is the straight chord. The function returns `None` when a
/// row is malformed, a weight is not finite and positive, a row does not start
/// and end at its edge's vertices in traversal order, or the triangle is
/// geometrically singular; a singular cap therefore stays a typed refusal
/// rather than a fabricated chart.
pub fn triangle_chart(
    corners: [[f64; 3]; 3],
    edges: [(&[[f64; 3]], &[f64]); 3],
) -> Option<RationalNet> {
    let [a, b, c] = corners;
    let [(ab_controls, ab_weights), (bc_controls, bc_weights), (ca_controls, ca_weights)] = edges;
    if !finite_point(a) || !finite_point(b) || !finite_point(c) {
        return None;
    }
    let scale = scale3(a).max(scale3(b)).max(scale3(c)).max(1.0); // H-3: relative floor scale
    let area = cross3(sub3(b, a), sub3(c, a));
    let area = dot3(area, area).sqrt();
    if !(area.is_finite() && area > 0.0) {
        return None;
    }
    let ab = validated_edge(ab_controls, ab_weights, a, b, scale)?;
    let bc = validated_edge(bc_controls, bc_weights, b, c, scale)?;
    let ca = validated_edge(ca_controls, ca_weights, c, a, scale)?;

    // The common one-rim-edge cap: only `b -> c` carries a curve and both other
    // loop edges are straight chords. Keep the original ruled chart exactly.
    if ab_controls.is_empty() && ca_controls.is_empty() {
        return ruled_chart(a, b, c, &bc.points, &bc.weights);
    }
    balanced_chart(a, b, c, &ab, &bc, &ca)
}

/// The original ruled chart for the one-curve case: `S(u, v) = (1 - u) L(v) +
/// u C(v)`, with the `u = 0` row chosen so the diagonal `u = v` is the straight
/// chord `a -> c`.
fn ruled_chart(
    a: [f64; 3],
    _b: [f64; 3],
    c: [f64; 3],
    edge_controls: &[[f64; 3]],
    edge_weights: &[f64],
) -> Option<RationalNet> {
    let controls = edge_controls.to_vec();
    let weights = edge_weights.to_vec();
    let degree = controls.len().checked_sub(1)?;
    let count = degree.checked_add(1)?;
    let mut points = Vec::with_capacity(count.checked_mul(2)?);
    let mut net_weights = Vec::with_capacity(points.capacity());
    let [ax, ay, az] = a;
    let [cx, cy, cz] = c;
    for k in 0..count {
        let weight = *weights.get(k)?;
        let point_c = *controls.get(k)?;
        let mut numerator = [ax * weight, ay * weight, az * weight];
        if k > 0 {
            let previous_weight = *weights.get(k - 1)?;
            let [px, py, pz] = *controls.get(k - 1)?;
            let denominator = (degree + 1 - k) as f64;
            if denominator <= 0.0 {
                return None;
            }
            let factor = (k as f64) / denominator; // H-3: dimensionless Bernstein ratio
            let offsets = [cx - px, cy - py, cz - pz];
            for (value, offset) in numerator.iter_mut().zip(offsets.iter()) {
                *value += factor * previous_weight * offset;
            }
        }
        let [nx, ny, nz] = numerator;
        let point_l = [nx / weight, ny / weight, nz / weight];
        if !finite_point(point_l) || !finite_point(point_c) {
            return None;
        }
        points.push(point_l);
        net_weights.push(weight);
        points.push(point_c);
        net_weights.push(weight);
    }
    RationalNet::from_parts(
        1,
        degree,
        line_knots(),
        bezier_knots(degree),
        points,
        net_weights,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], // H-3: the authored loop chart
    )
}

/// The three-edge chart: every loop edge is carried by the patch, so every cap
/// rim edge follows the same authored curve as the band on its other side.
fn balanced_chart(
    _a: [f64; 3],
    _b: [f64; 3],
    _c: [f64; 3],
    ab: &EdgeCurve,
    bc: &EdgeCurve,
    ca: &EdgeCurve,
) -> Option<RationalNet> {
    let degree = ab.degree().max(bc.degree()).max(ca.degree()).max(1);
    let ha = elevate_homogeneous(&ab.homogeneous(), degree)?;
    let hc = elevate_homogeneous(&bc.homogeneous(), degree)?;
    let he = elevate_homogeneous(&ca.reversed().homogeneous(), degree)?;

    // Match the shared corners projectively by multiplying each edge's
    // homogeneous curve by a positive linear scalar polynomial. Dehomogenizing
    // is invariant under that multiplication, so the Euclidean edge curves are
    // unchanged while the three corners become one vector each.
    let corner_a = *ha.first()?;
    let corner_b = *ha.last()?;
    let corner_c = *hc.last()?;
    let c_start = *hc.first()?;
    let e_start = *he.first()?;
    let e_end = *he.last()?;
    if !positive_ratio(corner_b, c_start)
        || !positive_ratio(corner_a, e_start)
        || !positive_ratio(corner_c, e_end)
    {
        return None;
    }
    let scale_c = corner_b[3] / c_start[3];
    let scale_e0 = corner_a[3] / e_start[3];
    let scale_e1 = corner_c[3] / e_end[3];
    let h_a = scale_homogeneous(&ha, 1.0, 1.0)?;
    let h_c = scale_homogeneous(&hc, scale_c, 1.0)?;
    let h_e = scale_homogeneous(&he, scale_e0, scale_e1)?;

    // N = E - A - t C + t b at degree D + 1; Q = N / (t (1 - t)) at D - 1.
    let chart_degree = degree + 1;
    let numerator_degree = chart_degree + 1;
    let e_up = elevate_homogeneous(&h_e, numerator_degree)?;
    let a_up = elevate_homogeneous(&h_a, numerator_degree)?;
    let t_times_c = multiply_linear(&h_c, 0.0, 1.0)?;
    let n_count = numerator_degree + 1;
    let mut numerator: Vec<[f64; 4]> = Vec::with_capacity(n_count);
    for index in 0..n_count {
        let (e_pt, a_pt, tc_pt) = (e_up.get(index)?, a_up.get(index)?, t_times_c.get(index)?);
        let mut value = [0.0; 4];
        for (slot, ((&ev, &av), (&tcv, &cb))) in value.iter_mut().zip(
            e_pt.iter()
                .zip(a_pt.iter())
                .zip(tc_pt.iter().zip(corner_b.iter())),
        ) {
            let t_b = (index as f64) / (numerator_degree as f64) * cb;
            *slot = ev - av - tcv + t_b;
        }
        numerator.push(value);
    }
    let q_count = chart_degree;
    if numerator.len() < q_count + 1 {
        return None;
    }
    let mut q: Vec<[f64; 4]> = Vec::with_capacity(q_count);
    for (k, num_pt) in numerator.iter().skip(1).take(q_count).enumerate() {
        let index = k + 1;
        let factor = binomial(numerator_degree, index) / binomial(chart_degree - 1, k);
        let mut value = [0.0; 4];
        for (slot, &nv) in value.iter_mut().zip(num_pt.iter()) {
            *slot = nv * factor;
        }
        q.push(value);
    }
    // W = (1 - u) Q at degree D.
    let w_count = chart_degree + 1;
    let mut w: Vec<[f64; 4]> = vec![[0.0; 4]; w_count];
    for ((k, q_pt), w_slot) in q.iter().enumerate().zip(w.iter_mut()) {
        let factor = binomial(chart_degree - 1, k) / binomial(chart_degree, k);
        for (slot, &qv) in w_slot.iter_mut().zip(q_pt.iter()) {
            *slot = qv * factor;
        }
    }

    // Tensor-product control net of S(u, v), degree (D, D), `u` fastest.
    let count = chart_degree + 1;
    if h_a.len() < count || h_c.len() < count || w.len() < count {
        return None;
    }
    let mut points = Vec::with_capacity(count.checked_mul(count)?);
    let mut weights = Vec::with_capacity(points.capacity());
    for (j, hc_j) in h_c.iter().take(count).enumerate() {
        let v_factor = (j as f64) / (chart_degree as f64);
        for ((ha_i, w_i), u_factor_idx) in h_a.iter().zip(w.iter()).zip(0..count) {
            let u_factor = (u_factor_idx as f64) / (chart_degree as f64);
            let mut value = [0.0; 4];
            for (slot, (((&av, &cv), &bv), &wv)) in value.iter_mut().zip(
                ha_i.iter()
                    .zip(hc_j.iter())
                    .zip(corner_b.iter())
                    .zip(w_i.iter()),
            ) {
                *slot = av + u_factor * cv - u_factor * bv + wv * v_factor;
            }
            let weight = value[3];
            if !weight.is_finite() || weight == 0.0 {
                return None;
            }
            points.push([value[0] / weight, value[1] / weight, value[2] / weight]);
            weights.push(weight);
        }
    }
    if points
        .iter()
        .flat_map(|point| point.iter())
        .any(|coordinate| !coordinate.is_finite())
    {
        return None;
    }
    RationalNet::from_parts(
        chart_degree,
        chart_degree,
        bezier_knots(chart_degree),
        bezier_knots(chart_degree),
        points,
        weights,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], // H-3: the authored loop chart
    )
}

/// The exact homogeneous degree elevation of a Bezier span.
fn elevate_homogeneous(curve: &[[f64; 4]], target: usize) -> Option<Vec<[f64; 4]>> {
    let mut current = curve.to_vec();
    while current.len().saturating_sub(1) < target {
        let degree = current.len().checked_sub(1)?;
        let mut next: Vec<[f64; 4]> = Vec::with_capacity(degree + 2);
        next.push(*current.first()?);
        for (i, pair) in current.windows(2).enumerate() {
            let [prev, curr] = *pair else {
                continue;
            };
            let alpha = (i + 1) as f64 / (degree + 1) as f64;
            let mut value = [0.0; 4];
            for ((slot, &p_axis), &c_axis) in value.iter_mut().zip(prev.iter()).zip(curr.iter()) {
                *slot = alpha * p_axis + (1.0 - alpha) * c_axis;
            }
            next.push(value);
        }
        next.push(*current.last()?);
        current = next;
    }
    (current.len() == target + 1).then_some(current)
}

/// Multiplies a degree-`d` homogeneous Bezier by the linear polynomial with
/// Bernstein coefficients `(left, right)`, returning the degree-`d + 1` span.
fn scale_homogeneous(curve: &[[f64; 4]], left: f64, right: f64) -> Option<Vec<[f64; 4]>> {
    if !left.is_finite() || !right.is_finite() || left <= 0.0 || right <= 0.0 {
        return None;
    }
    multiply_linear(curve, left, right)
}

fn multiply_linear(curve: &[[f64; 4]], left: f64, right: f64) -> Option<Vec<[f64; 4]>> {
    let degree = curve.len().checked_sub(1)?;
    let mut out = Vec::with_capacity(degree + 2);
    for k in 0..=degree + 1 {
        let mut value = [0.0; 4];
        if let Some(c_k) = curve.get(k) {
            let factor = binomial(degree, k) / binomial(degree + 1, k);
            for (slot, &cv) in value.iter_mut().zip(c_k.iter()) {
                *slot += left * cv * factor;
            }
        }
        if k > 0 {
            if let Some(c_prev) = curve.get(k - 1) {
                let factor = binomial(degree, k - 1) / binomial(degree + 1, k);
                for (slot, &cv) in value.iter_mut().zip(c_prev.iter()) {
                    *slot += right * cv * factor;
                }
            }
        }
        out.push(value);
    }
    Some(out)
}

fn positive_ratio(reference: [f64; 4], scaled: [f64; 4]) -> bool {
    reference[3] > 0.0 && scaled[3] > 0.0
}

/// The binomial coefficient `n choose k` as an `f64`.
fn binomial(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut value = 1.0;
    for index in 0..k {
        value *= (n - index) as f64 / (index + 1) as f64;
    }
    value
}

fn finite_point(point: [f64; 3]) -> bool {
    point.iter().all(|value| value.is_finite())
}

fn scale3(point: [f64; 3]) -> f64 {
    point
        .iter()
        .fold(0.0_f64, |scale, value| scale.max(value.abs())) // H-3: relative scale origin
}

fn same_point(point: Option<[f64; 3]>, target: [f64; 3], scale: f64) -> bool {
    let Some(point) = point else {
        return false;
    };
    let bound = 1.0e-12 * scale; // H-3: relative endpoint agreement bound
    point
        .iter()
        .zip(target.iter())
        .all(|(value, expected)| (value - expected).abs() <= bound)
}

fn sub3([lx, ly, lz]: [f64; 3], [rx, ry, rz]: [f64; 3]) -> [f64; 3] {
    [lx - rx, ly - ry, lz - rz]
}

fn cross3([lx, ly, lz]: [f64; 3], [rx, ry, rz]: [f64; 3]) -> [f64; 3] {
    [ly * rz - lz * ry, lz * rx - lx * rz, lx * ry - ly * rx]
}

fn dot3([lx, ly, lz]: [f64; 3], [rx, ry, rz]: [f64; 3]) -> f64 {
    lx * rx + ly * ry + lz * rz
}
