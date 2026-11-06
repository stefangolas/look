#![deny(clippy::unwrap_used)]

//! HEADREST-1: the exact planar chart of a loft end-cap triangle.
//!
//! The loft cap is an ear-clipped planar triangle with loop `[a, b, c]`. The
//! old tensor chart `[a, b, c, c]` collapsed its whole `v = 1` row onto `c`,
//! so the chart had a zero-length parameter edge and a zero Jacobian there.
//! It also mapped the authored `b -> c` ring edge to the straight chord even
//! when that edge is a recorded spline.
//!
//! This module builds the exact planar chart instead. Take the ring edge
//! `b -> c` as the rational Bezier span `C(v)` of degree `p` (a degree-one
//! chord when the ring edge is a line). The chart is the ruled plane patch
//!
//! ```text
//! S(u, v) = (1 - u) L(v) + u C(v),
//! ```
//!
//! where the `u = 0` row is chosen so that the UV diagonal `u = v` is the
//! straight authored edge `a -> c`:
//!
//! ```text
//! (1 - t) L(t) + t C(t) = (1 - t) a + t c.
//! ```
//!
//! With `C(t) = sum_j B_j(t) w_j c_j / W(t)` and `L(t)` carrying the same
//! weights, the homogeneous `L` control numerators are
//!
//! ```text
//! N_L,k = a w_k + (k / (p + 1 - k)) w_{k-1} (c - c_{k-1}).
//! ```
//!
//! The three authored loop edges are then exactly the three parameter edges of
//! the chart's UV triangle `[(0,0), (1,0), (1,1)]`: `v = 0` is the chord
//! `a -> b`, `u = 1` is the recorded span `b -> c`, and the diagonal `u = v` is
//! the chord `c -> a`. No parameter edge collapses, and the image over the
//! authored loop is the authored triangle (including its spline boundary).

use super::nary::RationalNet;

/// The clamped degree-one knot vector of a straight span.
fn line_knots() -> Vec<f64> {
    vec![0.0, 0.0, 1.0, 1.0] // H-3: unit parameter interval
}

/// The clamped single-span knot vector of a degree-`degree` Bezier.
fn bezier_knots(degree: usize) -> Vec<f64> {
    let mut knots = vec![0.0; degree + 1]; // H-3: unit parameter interval
    knots.extend(std::iter::repeat(1.0).take(degree + 1)); // H-3: unit parameter interval
    knots
}

/// The exact planar chart of the cap triangle `[a, b, c]`.
///
/// `edge_controls` and `edge_weights` are the rational Bezier span of the
/// authored ring edge `b -> c`, in traversal order. An empty row means the edge
/// is the straight chord `b -> c`. The function returns `None` when the row is
/// malformed, a weight is not finite and positive, the row does not start and
/// end at `b` and `c`, or the triangle is geometrically singular; a singular
/// cap therefore stays a typed refusal rather than a fabricated chart.
pub fn triangle_chart(
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
    edge_controls: &[[f64; 3]],
    edge_weights: &[f64],
) -> Option<RationalNet> {
    if !finite_point(a) || !finite_point(b) || !finite_point(c) {
        return None;
    }
    let scale = scale3(a).max(scale3(b)).max(scale3(c)).max(1.0); // H-3: relative floor scale
    let area = cross3(sub3(b, a), sub3(c, a));
    let area = dot3(area, area).sqrt();
    if !(area.is_finite() && area > 0.0) {
        return None;
    }
    let (controls, weights) =
        if edge_controls.len() >= 2 && edge_controls.len() == edge_weights.len() {
            if !same_point(edge_controls.first().copied(), b, scale)
                || !same_point(edge_controls.last().copied(), c, scale)
            {
                return None;
            }
            (edge_controls.to_vec(), edge_weights.to_vec())
        } else if !edge_controls.is_empty() || !edge_weights.is_empty() {
            return None;
        } else {
            (vec![b, c], vec![1.0, 1.0]) // H-3: unit weights of the straight chord
        };
    if weights
        .iter()
        .any(|weight| !weight.is_finite() || *weight <= 0.0)
    {
        return None;
    }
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
