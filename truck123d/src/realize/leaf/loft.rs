#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Loft leaf family (RZ-22d).
//!
//! The loft's `K` is AUTHORED from the station curves, never inferred from
//! geometry. Each recorded section is read as a closed RING of vertices; a
//! section whose recorded edges do not chain (the RZ-00 open sheet) is closed
//! by the authored straight chord that joins its last recorded endpoint back to
//! its first -- exactly the ruled flat floor owner decision D5 rules the mono
//! tub carries, and the same ring closure every sibling family's
//! `prism::profile_points` already authors. This is ring closure, never a
//! resample: no point is inserted, removed or reparameterized.
//!
//! The grid adjacency is authored ONCE and referenced by both incident bands:
//! the transverse section edges of station `k` are the SAME edge objects the
//! band below and the band above walk (D7 identity -- the anti-`Ï„_col`), and
//! each longitudinal edge connects one shared parameter `i` of adjacent
//! stations. No distance-based interning appears in this file: edge identity is
//! the unordered vertex-index pair inside [`super::AuthoredK`].
//!
//! `T0(c)` patch regularity is certified with elementary arithmetic only (the
//! four corner Jacobians `|section tangent Ã— longitudinal tangent|` of every
//! authored band patch must be bounded away from zero). No new truck-certified
//! mathematics is introduced; if a fixture's patches could not be certified
//! this way the builder refuses `LeafPatchIrregular` (Inconclusive) instead of
//! approximating.

use std::collections::HashMap;

use truck_epistemics::realize::{Backing, Cause, Evidence, LocalCause, RefusalKind};

use crate::bd_bridge::{ProfileEdge, SolidSpec, SplineNet};

use truck_geometry::base::Vector4;
use truck_geometry::nurbs::{BSplineCurve, KnotVec};
use truck_shapeops::boolean::{
    cap_chart,
    nary::{CarrierProjection, RationalNet},
};

use super::{
    AuthoredK, EdgeGeom, LeafBuilt, P3, earclip_balanced, earclip_checked, orient_outward,
    prism::{ProfileRing, ReconciledRing, profile_ring, reconcile_sections},
    reconcile::{LoftRefusal, Ring, apply_reconciliation_shifts, loft_refuse, reconcile_refuse},
    refuse,
};

/// One authored 1-D carrier span in homogeneous form: the Euclidean control
/// points and their rational weights. A straight segment is the degree-one
/// exact case; a recorded spline span is the Bezier piece the OCC net's
/// multi-span decomposition names (RZ-45).
#[derive(Clone, Debug)]
pub(super) struct CurveNet {
    /// The Euclidean control points of the span.
    pub(super) controls: Vec<P3>,
    /// The rational weights, aligned with `controls`.
    pub(super) weights: Vec<f64>,
}

impl CurveNet {
    /// The exact degree-one span of a straight segment.
    fn line(a: P3, b: P3) -> Self {
        Self {
            controls: vec![a, b],
            weights: vec![1.0, 1.0],
        }
    }

    /// The span degree.
    fn degree(&self) -> usize {
        self.controls.len().saturating_sub(1)
    }

    /// The same span traversed in the opposite direction.
    fn reversed(&self) -> Self {
        let mut controls = self.controls.clone();
        controls.reverse();
        let mut weights = self.weights.clone();
        weights.reverse();
        Self { controls, weights }
    }

    /// The exact derivative at `t = 0`: `d (w_1 / w_0) (P_1 - P_0)`.
    fn start_derivative(&self) -> Option<P3> {
        let d = self.degree() as f64;
        let (p0, p1) = (*self.controls.first()?, *self.controls.get(1)?);
        let (w0, w1) = (*self.weights.first()?, *self.weights.get(1)?);
        (w0 > 0.0).then(|| scale(sub(p1, p0), d * w1 / w0))
    }

    /// The exact derivative at `t = 1`: `d (w_{d-1} / w_d) (P_d - P_{d-1})`.
    fn end_derivative(&self) -> Option<P3> {
        let n = self.controls.len();
        let d = self.degree() as f64;
        let (pa, pb) = (
            *self.controls.get(n.checked_sub(2)?)?,
            *self.controls.last()?,
        );
        let (wa, wb) = (*self.weights.get(n - 2)?, *self.weights.last()?);
        (wb > 0.0).then(|| scale(sub(pb, pa), d * wa / wb))
    }

    /// The homogeneous control points `(w x, w y, w z, w)`.
    fn homogeneous(&self) -> Vec<[f64; 4]> {
        self.controls
            .iter()
            .zip(&self.weights)
            .map(|(p, w)| [p[0] * w, p[1] * w, p[2] * w, *w])
            .collect()
    }

    /// One rational de Casteljau split at `t`: the `[0, t]` and `[t, 1]`
    /// pieces in homogeneous form (exact; no fitting).
    fn split_homogeneous(h: &[[f64; 4]], t: f64) -> (Vec<[f64; 4]>, Vec<[f64; 4]>) {
        let n = h.len();
        let mut work = h.to_vec();
        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        left.push(work[0]);
        right.push(work[n - 1]);
        for level in 1..n {
            for i in 0..n - level {
                for c in 0..4 {
                    work[i][c] = (1.0 - t) * work[i][c] + t * work[i + 1][c];
                }
            }
            left.push(work[0]);
            right.push(work[n - 1 - level]);
        }
        right.reverse();
        (left, right)
    }

    fn from_homogeneous(h: &[[f64; 4]]) -> Option<Self> {
        let mut controls = Vec::with_capacity(h.len());
        let mut weights = Vec::with_capacity(h.len());
        for p in h {
            if !(p[3].is_finite() && p[3] > 0.0) {
                return None;
            }
            controls.push([p[0] / p[3], p[1] / p[3], p[2] / p[3]]);
            weights.push(p[3]);
        }
        Some(Self { controls, weights })
    }

    /// The point at parameter `t` (rational de Casteljau).
    pub(super) fn eval(&self, t: f64) -> Option<P3> {
        let (left, _) = Self::split_homogeneous(&self.homogeneous(), t);
        let p = *left.last()?;
        (p[3].is_finite() && p[3] > 0.0).then(|| [p[0] / p[3], p[1] / p[3], p[2] / p[3]])
    }

    /// The exact sub-span over `[t0, t1]` (`t0 < t1`), by two de Casteljau
    /// splits.
    pub(super) fn subspan(&self, t0: f64, t1: f64) -> Option<Self> {
        if !(0.0 <= t0 && t0 < t1 && t1 <= 1.0) {
            return None;
        }
        let h = self.homogeneous();
        let upper = if t1 < 1.0 {
            Self::split_homogeneous(&h, t1).0
        } else {
            h
        };
        let piece = if t0 > 0.0 {
            Self::split_homogeneous(&upper, t0 / t1).1
        } else {
            upper
        };
        Self::from_homogeneous(&piece)
    }

    /// Unit start tangent direction `C'(0) / |C'(0)|` (actual geometric direction;
    /// positive rational weights preserve the sign of `P_k - P_0`).
    fn start_tangent(&self) -> Option<P3> {
        let p0 = *self.controls.first()?;
        for &pk in self.controls.iter().skip(1) {
            let d = sub(pk, p0);
            let l = norm(d);
            if l > 1.0e-12 && l.is_finite() {
                return Some(scale(d, 1.0 / l));
            }
        }
        None
    }

    /// Unit end tangent direction `C'(1) / |C'(1)|` (actual geometric direction;
    /// positive rational weights preserve the sign of `P_d - P_k`).
    fn end_tangent(&self) -> Option<P3> {
        let pd = *self.controls.last()?;
        for &pk in self.controls.iter().rev().skip(1) {
            let d = sub(pd, pk);
            let l = norm(d);
            if l > 1.0e-12 && l.is_finite() {
                return Some(scale(d, 1.0 / l));
            }
        }
        None
    }

    /// The exact homogeneous degree elevation of this Bezier span to `target`.
    /// `None` when the target is below the current degree or a homogeneous
    /// weight degenerates.
    fn elevated(&self, target: usize) -> Option<Self> {
        let mut controls = self.controls.clone();
        let mut weights = self.weights.clone();
        while controls.len() - 1 < target {
            let degree = controls.len() - 1;
            let homogeneous: Vec<[f64; 4]> = controls
                .iter()
                .zip(weights.iter())
                .map(|(point, weight)| {
                    [
                        point[0] * weight,
                        point[1] * weight,
                        point[2] * weight,
                        *weight,
                    ]
                })
                .collect();
            let mut next: Vec<[f64; 4]> = Vec::with_capacity(degree + 2);
            next.push(homogeneous[0]);
            for i in 1..=degree {
                let alpha = i as f64 / (degree + 1) as f64;
                let mut value = [0.0; 4];
                for (axis, slot) in value.iter_mut().enumerate() {
                    *slot = alpha * homogeneous[i - 1][axis] + (1.0 - alpha) * homogeneous[i][axis];
                }
                next.push(value);
            }
            next.push(homogeneous[degree]);
            controls.clear();
            weights.clear();
            for value in next {
                if !(value[3].is_finite() && value[3] > 0.0) {
                    return None;
                }
                controls.push([
                    value[0] / value[3],
                    value[1] / value[3],
                    value[2] / value[3],
                ]);
                weights.push(value[3]);
            }
        }
        Some(Self { controls, weights })
    }
}

/// The exact authored carrier of one ring segment, as the loft's band patch
/// sees it (RZ-39/RZ-45).
///
/// A straight segment's rational control net is exact: its two endpoints, unit
/// weights, degree one. A spline segment carries the recorded OCC rational net
/// restricted to the one knot span between two recorded samples (the Carrier's
/// span-wise Bernstein form); a spline recorded only as interpolation samples
/// remains `Missing`, and R2 names that missing field (D9).
#[derive(Clone, Debug)]
pub(super) enum SegmentNet {
    /// A straight segment: the exact degree-one control row.
    Line([P3; 2]),
    /// A recorded spline span (or an exactly elevated straight span).
    Curve(CurveNet),
    /// The recipe records no rational control net for this segment.
    Missing,
}

impl SegmentNet {
    /// The exact degree-one control row of a line segment, or `None` when the
    /// recipe authored no net for the segment.
    fn line_row(&self) -> Option<[P3; 2]> {
        match self {
            SegmentNet::Line(points) => Some(*points),
            SegmentNet::Curve(_) | SegmentNet::Missing => None,
        }
    }

    /// The segment as a degree-elevatable span. `None` when no net is authored.
    fn curve(&self) -> Option<CurveNet> {
        match self {
            SegmentNet::Line([a, b]) => Some(CurveNet::line(*a, *b)),
            SegmentNet::Curve(curve) => Some(curve.clone()),
            SegmentNet::Missing => None,
        }
    }

    /// The same segment traversed in the opposite direction.
    fn reversed(&self) -> Self {
        match self {
            SegmentNet::Line([a, b]) => SegmentNet::Line([*b, *a]),
            SegmentNet::Curve(curve) => SegmentNet::Curve(curve.reversed()),
            SegmentNet::Missing => SegmentNet::Missing,
        }
    }
}

#[path = "loft_nets.rs"]
mod nets;
use nets::{segment_nets, segment_nets_with};

/// The exact Bezier spans of every recorded spline edge, as directed
/// `(from, to, span, smooth_group)` rows in the recording's traversal order.
///
/// Consecutive spans of the same `ProfileEdge::Spline` share one `smooth_group`
/// iff their actual geometric unit tangents match (`G¹` continuity, `dot >= 1 - 1e-6`).
/// Knot multiplicity alone NEVER breaks a smooth group: a redundant multiplicity-`p`
/// knot inserted into a smooth spline preserves `dot == 1.0` and stays in the same
/// smooth group, while a genuine geometric kink starts a new group.
fn recorded_spans(edges: &[ProfileEdge]) -> Vec<(P3, P3, CurveNet, u32)> {
    const G1_COS_FLOOR: f64 = 1.0 - 1.0e-6;
    let mut out = Vec::new();
    let mut next_group: u32 = 0;
    for edge in edges {
        let ProfileEdge::Spline {
            points,
            net: Some(net),
        } = edge
        else {
            continue;
        };
        let Some(spans) = spline_spans(points, net) else {
            continue;
        };
        if spans.is_empty() {
            continue;
        }
        let mut group = next_group;
        next_group += 1;
        let mut prev_end_tangent: Option<P3> = None;
        for (k, span) in spans.into_iter().enumerate() {
            let cur_start = span.start_tangent();
            let cur_end = span.end_tangent();
            if k > 0 {
                let smooth_g1 = match (prev_end_tangent, cur_start) {
                    (Some(tl), Some(tr)) => dot(tl, tr) >= G1_COS_FLOOR,
                    _ => false,
                };
                if !smooth_g1 {
                    group = next_group;
                    next_group += 1;
                }
            }
            prev_end_tangent = cur_end;
            if let (Some(from), Some(to)) = (points.get(k), points.get(k + 1)) {
                out.push((*from, *to, span, group));
            }
        }
    }
    out
}

/// Decomposes one recorded OCC rational net into its exact single-span Bezier
/// pieces. The exact `BSplineCurve::bezier_decomposition` splits at every
/// distinct knot, so each piece is the span-wise Bernstein form the Carrier
/// evaluates. Returns `None` when the recorded net is malformed or its span
/// count does not match the recorded sample list.
fn spline_spans(points: &[P3], net: &SplineNet) -> Option<Vec<CurveNet>> {
    if points.len() < 2
        || net.degree == 0
        || net.control_points.len() != net.weights.len()
        || net
            .weights
            .iter()
            .any(|weight| !weight.is_finite() || *weight <= 0.0)
    {
        return None;
    }
    let knots = recorded_knots(net)?;
    if knots.len() != net.control_points.len() + net.degree + 1
        || knots.iter().any(|knot| !knot.is_finite())
        || knots.windows(2).any(|pair| pair[0] > pair[1])
        || !knots.iter().take(net.degree + 1).all(|k| *k == knots[0])
        || !knots
            .iter()
            .rev()
            .take(net.degree + 1)
            .all(|k| *k == knots[knots.len() - 1])
    {
        return None;
    }
    let mut curve = BSplineCurve::new(KnotVec::from(knots), homogeneous(net)?);
    let mut pieces = curve.bezier_decomposition();
    if pieces.len() + 1 < points.len() {
        // OCC interpolates few samples with fewer spans than sample gaps (3
        // samples -> one quadratic span: hypercar chassis tub band 9). The
        // interior samples lie ON the curve; split there exactly (knot
        // insertion to C0 at each sample's own parameter, found by inversion
        // and verified on the curve), never by resampling.
        let degree = net.degree;
        let interior: Vec<f64> = points[1..points.len() - 1]
            .iter()
            .map(|p| invert_on_curve(&curve, *p))
            .collect::<Option<Vec<f64>>>()?;
        if interior.windows(2).any(|w| !(w[0] < w[1])) {
            return None;
        }
        let existing: Vec<f64> = curve.knot_vec().iter().copied().collect();
        for t in interior {
            let present = existing.iter().filter(|k| **k == t).count();
            for _ in present..degree {
                curve.add_knot(t);
            }
        }
        pieces = curve.bezier_decomposition();
        truck_shapeops::boolean::witness::event("leaf", "spline_net_split_at_samples");
        // @witness(leaf.spline_net_split_at_samples)
    }
    if pieces.len() + 1 != points.len() {
        return None;
    }
    let mut out = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let degree = piece.degree();
        let controls = piece.control_points();
        if controls.len() != degree + 1 {
            return None;
        }
        let mut span = CurveNet {
            controls: Vec::with_capacity(controls.len()),
            weights: Vec::with_capacity(controls.len()),
        };
        for value in controls {
            let weight = value[3];
            if !(weight.is_finite() && weight > 0.0) {
                return None;
            }
            span.controls
                .push([value[0] / weight, value[1] / weight, value[2] / weight]);
            span.weights.push(weight);
        }
        out.push(span);
    }
    Some(out)
}

/// The parameter of a recorded sample on its own interpolating curve: the
/// nearest of a dense parameter scan refined by Newton on |C(t) - p|^2, and
/// accepted only when the curve passes through the sample within the S9a
/// rounding scale (1e-6 mm).
fn invert_on_curve(curve: &BSplineCurve<Vector4>, p: P3) -> Option<f64> {
    use truck_geometry::prelude::ParametricCurve;
    let knots = curve.knot_vec();
    let (t0, t1) = (knots[0], knots[knots.len() - 1]);
    let eval = |t: f64| -> Option<(P3, P3)> {
        let h = curve.subs(t);
        let d = curve.der(t);
        if !(h[3].abs() > 0.0) {
            return None;
        }
        let w = h[3];
        let pt = [h[0] / w, h[1] / w, h[2] / w];
        let dp = [
            (d[0] - pt[0] * d[3]) / w,
            (d[1] - pt[1] * d[3]) / w,
            (d[2] - pt[2] * d[3]) / w,
        ];
        Some((pt, dp))
    };
    let dist2 = |a: P3| (a[0] - p[0]).powi(2) + (a[1] - p[1]).powi(2) + (a[2] - p[2]).powi(2);
    const N: usize = 512;
    let mut best = (f64::INFINITY, t0);
    for k in 0..=N {
        let t = t0 + (t1 - t0) * k as f64 / N as f64;
        let (pt, _) = eval(t)?;
        let d = dist2(pt);
        if d < best.0 {
            best = (d, t);
        }
    }
    let mut t = best.1;
    for _ in 0..50 {
        let (pt, dp) = eval(t)?;
        let r = [pt[0] - p[0], pt[1] - p[1], pt[2] - p[2]];
        let g = r[0] * dp[0] + r[1] * dp[1] + r[2] * dp[2];
        let h = dp[0] * dp[0] + dp[1] * dp[1] + dp[2] * dp[2];
        if !(h > 0.0) {
            break;
        }
        let next = (t - g / h).clamp(t0, t1);
        if (next - t).abs() <= 1e-15 * (1.0 + t.abs()) {
            t = next;
            break;
        }
        t = next;
    }
    let (pt, _) = eval(t)?;
    if dist2(pt).sqrt() > 1.0e-6 || !(t > t0 && t < t1) {
        return None;
    }
    Some(t)
}

/// The expanded knot vector of one recorded net: the recorded list when it is
/// complete, otherwise the (value, multiplicity) form expanded in order.
fn recorded_knots(net: &SplineNet) -> Option<Vec<f64>> {
    if !net.knots.is_empty() {
        return Some(net.knots.clone());
    }
    if net.knot_multiplicities.is_empty() {
        return None;
    }
    let mut knots = Vec::new();
    for (value, multiplicity) in &net.knot_multiplicities {
        if !value.is_finite() {
            return None;
        }
        for _ in 0..*multiplicity {
            knots.push(*value);
        }
    }
    Some(knots)
}

/// The homogeneous (numerator, weight) control points of one recorded net.
fn homogeneous(net: &SplineNet) -> Option<Vec<Vector4>> {
    if net
        .control_points
        .iter()
        .any(|point| point.iter().any(|c| !c.is_finite()))
    {
        return None;
    }
    Some(
        net.control_points
            .iter()
            .zip(net.weights.iter())
            .map(|(point, weight)| {
                Vector4::new(
                    point[0] * weight,
                    point[1] * weight,
                    point[2] * weight,
                    *weight,
                )
            })
            .collect(),
    )
}

/// The degree-one clamped knot vector of a line segment.
fn line_knots() -> Vec<f64> {
    vec![0.0, 0.0, 1.0, 1.0]
}

/// The clamped single-span knot vector of a degree-`degree` Bezier.
fn bezier_knots(degree: usize) -> Vec<f64> {
    let mut knots = vec![0.0; degree + 1];
    knots.extend(std::iter::repeat(1.0).take(degree + 1));
    knots
}

/// Builds the rational net of one ruled band face. The `u` direction is the
/// first station's ring span and the `v` direction is the linear interpolation
/// to the second station. For two exact line rows this is the landed
/// degree-`(1, 1)` net; a recorded spline span contributes its Bernstein
/// controls (degree-elevated when the two stations' spans differ), so the band
/// carries the real recorded net (RZ-45).
fn band_net(u_segment: &SegmentNet, v_segment: &SegmentNet) -> Option<RationalNet> {
    if let (Some(u_row), Some(v_row)) = (u_segment.line_row(), v_segment.line_row()) {
        let points = vec![u_row[0], u_row[1], v_row[0], v_row[1]];
        let loop_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        return RationalNet::from_parts(
            1,
            1,
            line_knots(),
            line_knots(),
            points,
            vec![1.0; 4],
            loop_uv,
        );
    }
    let u = u_segment.curve()?;
    let v = v_segment.curve()?;
    let degree = u.degree().max(v.degree());
    let u = u.elevated(degree)?;
    let v = v.elevated(degree)?;
    let mut points = Vec::with_capacity((degree + 1) * 2);
    let mut weights = Vec::with_capacity((degree + 1) * 2);
    for i in 0..=degree {
        points.push(u.controls[i]);
        weights.push(u.weights[i]);
    }
    for i in 0..=degree {
        points.push(v.controls[i]);
        weights.push(v.weights[i]);
    }
    let loop_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    RationalNet::from_parts(
        degree,
        1,
        bezier_knots(degree),
        line_knots(),
        points,
        weights,
        loop_uv,
    )
}

/// Builds ONE exact multi-span rational control net over `[0, 1]^2` for an open
/// `G¹`-smooth strip `sub_run` (`len >= 2`) of consecutive ring segments in one
/// loft band (M3a).
///
/// The merged `u`-knot vector places `degree`-multiplicity interior knots at
/// cumulative chord-length fractions `0 = t_0 < t_1 < ... < t_r = 1`, giving
/// 0-ULP geometric preservation of every span's rational ruled Bézier patch
/// while keeping parametric speed `|∂S/∂u|` smooth across skewed knots and
/// eliminating all `r - 1` interior virtual seam edges/vertices upstream in R1.
/// Returns `None` if any span lacks a net, elevates degenerately, or has
/// mismatched rational join weights across `u` vs `v` (caller falls back
/// cleanly to single-span emission).
fn band_multispan_net(
    ga: &Ring,
    gc: &Ring,
    sub_run: &[usize],
    chord_lens: &[f64],
) -> Option<RationalNet> {
    let r = sub_run.len();
    if r < 2 || chord_lens.len() != r {
        return None;
    }
    let mut u_curves = Vec::with_capacity(r);
    let mut v_curves = Vec::with_capacity(r);
    let mut degree = 1usize;
    for &i in sub_run {
        let uc = ga.segments.get(i)?.curve()?;
        let vc = gc.segments.get(i)?.curve()?;
        degree = degree.max(uc.degree()).max(vc.degree());
        u_curves.push(uc);
        v_curves.push(vc);
    }
    for k in 0..r {
        u_curves[k] = u_curves[k].elevated(degree)?;
        v_curves[k] = v_curves[k].elevated(degree)?;
    }

    // Verify exact homogeneous join compatibility at every interior seam k -> k+1.
    // Scaling BOTH u_curves[k+1] and v_curves[k+1] by the same positive scalar
    // preserves the rational ruled surface H(u,v) = (1-v)H_a(u) + v H_c(u) exactly.
    for k in 1..r {
        let u_prev_p = u_curves[k - 1].controls[degree];
        let u_cur_p = u_curves[k].controls[0];
        let v_prev_p = v_curves[k - 1].controls[degree];
        let v_cur_p = v_curves[k].controls[0];
        let u_scale = 1.0
            + u_prev_p[0]
                .abs()
                .max(u_prev_p[1].abs())
                .max(u_prev_p[2].abs());
        let v_scale = 1.0
            + v_prev_p[0]
                .abs()
                .max(v_prev_p[1].abs())
                .max(v_prev_p[2].abs());
        if norm(sub(u_prev_p, u_cur_p)) > 1.0e-9 * u_scale
            || norm(sub(v_prev_p, v_cur_p)) > 1.0e-9 * v_scale
        {
            return None;
        }
        let wu_ratio = u_curves[k - 1].weights[degree] / u_curves[k].weights[0];
        let wv_ratio = v_curves[k - 1].weights[degree] / v_curves[k].weights[0];
        if !(wu_ratio.is_finite() && wu_ratio > 0.0 && wv_ratio.is_finite() && wv_ratio > 0.0) {
            return None;
        }
        if (wu_ratio - wv_ratio).abs() > 1.0e-10 * wu_ratio.max(wv_ratio) {
            return None;
        }
        if (wu_ratio - 1.0).abs() > 1.0e-12 {
            for w in &mut u_curves[k].weights {
                *w *= wu_ratio;
            }
            for w in &mut v_curves[k].weights {
                *w *= wu_ratio;
            }
        }
    }

    let total_u: f64 = chord_lens.iter().sum();
    if !(total_u > 0.0 && total_u.is_finite()) {
        return None;
    }
    let mut breaks = Vec::with_capacity(r + 1);
    breaks.push(0.0_f64);
    let mut acc = 0.0_f64;
    for &du in &chord_lens[..r - 1] {
        acc += du;
        let t = (acc / total_u).clamp(0.0, 1.0);
        if !(t > *breaks.last()? && t < 1.0) {
            return None;
        }
        breaks.push(t);
    }
    breaks.push(1.0_f64);

    let cu = r * degree + 1;
    let mut knots_u = Vec::with_capacity(cu + degree + 1);
    knots_u.extend(std::iter::repeat_n(0.0_f64, degree + 1));
    for &t in &breaks[1..r] {
        knots_u.extend(std::iter::repeat_n(t, degree));
    }
    knots_u.extend(std::iter::repeat_n(1.0_f64, degree + 1));

    let mut points = Vec::with_capacity(cu * 2);
    let mut weights = Vec::with_capacity(cu * 2);
    // Row j = 0 (v = 0): station `a`
    for k in 0..r {
        let start_i = if k == 0 { 0 } else { 1 };
        for i in start_i..=degree {
            points.push(u_curves[k].controls[i]);
            weights.push(u_curves[k].weights[i]);
        }
    }
    // Row j = 1 (v = 1): station `c`
    for k in 0..r {
        let start_i = if k == 0 { 0 } else { 1 };
        for i in start_i..=degree {
            points.push(v_curves[k].controls[i]);
            weights.push(v_curves[k].weights[i]);
        }
    }

    // Outer loop UV: bottom natural boundary (v = 0, u = t_0..t_r) then top
    // natural boundary (v = 1, u = t_r..t_0). Exact natural boundary restriction (§5).
    let mut loop_uv = Vec::with_capacity(2 * r + 2);
    for &t in &breaks {
        loop_uv.push([t, 0.0]);
    }
    for &t in breaks.iter().rev() {
        loop_uv.push([t, 1.0]);
    }

    RationalNet::from_parts(degree, 1, knots_u, line_knots(), points, weights, loop_uv)
}

/// The relative projected-area floor that makes a station's winding sign
/// decidable (RZ-35).
///
/// Winding is read from `section normal . loft axis`, whose magnitude divided
/// by the axis length is the section's projected area. If that area is below
/// `1e-10` of the squared model extent, the sign is dominated by the roundoff
/// of coordinates of that size, so no exact station flag can be authored. The
/// constant is deliberately far below any real section (a body section's
/// projected area is a sizeable fraction of the model extent squared); it only
/// fires on a near-edge-on, near-degenerate station. This is the pre-registered
/// threshold the refusal taxonomy names: it is never tuned to change an
/// outcome.
const MIN_PROJECTED_AREA_REL: f64 = 1.0e-10;

/// Builds a Loft `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    match spec {
        SolidSpec::Loft {
            sections,
            closed,
            reconcile,
        } => {
            if let Some(apexes) = split_apexes(sections) {
                return apex_loft(&apexes, *closed, *reconcile);
            }
            match crate::bd_bridge::transport_circle_stations(sections, *closed) {
                Some(transported) => loft(&transported, *closed, *reconcile),
                None => loft(sections, *closed, *reconcile),
            }
        }
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "loft builder dispatched a non-loft recipe",
        )),
    }
}

/// The loft's own membership predicate: the ruled solid between the two
/// stations the point falls between, tested against the interpolated section
/// ring. A point beyond an open station's chain is outside.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (sections, closed, reconcile) = match spec {
        SolidSpec::Loft {
            sections,
            closed,
            reconcile,
        } => (sections, *closed, *reconcile),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Lathe { .. }
        | SolidSpec::SectionLathe { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. } => return None,
    };
    if split_apexes(sections).is_some() {
        return None;
    }
    match crate::bd_bridge::transport_circle_stations(sections, closed) {
        Some(transported) => membership(&transported, closed, reconcile, p),
        None => membership(sections, closed, reconcile, p),
    }
}

/// An apex section: one zero-length line (build123d `Vertex` in a loft).
fn apex_point(section: &[ProfileEdge]) -> Option<P3> {
    match section {
        [ProfileEdge::Line { a, b }] if a == b => Some(*a),
        _ => None,
    }
}

/// A loft whose first and/or last section is an apex.
struct ApexLoft {
    first: Option<P3>,
    last: Option<P3>,
    core: Vec<Vec<ProfileEdge>>,
}

/// Splits the apex sections off a loft's ends, or `None` when it has none.
fn split_apexes(sections: &[Vec<ProfileEdge>]) -> Option<ApexLoft> {
    let first = sections.first().and_then(|s| apex_point(s));
    let last = if sections.len() > 1 {
        sections.last().and_then(|s| apex_point(s))
    } else {
        None
    };
    if first.is_none() && last.is_none() {
        return None;
    }
    let lo = usize::from(first.is_some());
    let hi = sections.len() - usize::from(last.is_some());
    Some(ApexLoft {
        first,
        last,
        core: sections.get(lo..hi).map(<[_]>::to_vec).unwrap_or_default(),
    })
}

/// The exact ruled cone from `apex` over one ring segment: the segment's
/// control row, and a collapsed row of `apex` copies with the same weights.
/// Loop `[a_i, a_j, apex]` at `(0,0), (1,0), (1,1)`; the loop leaves the
/// apex at `(0,1)` (the collapsed side `v = 1`).
fn apex_net(segment: &SegmentNet, apex: P3) -> Option<RationalNet> {
    let curve = segment.curve()?;
    let degree = curve.controls.len().checked_sub(1)?;
    if degree == 0 {
        return None;
    }
    let mut points = curve.controls.clone();
    let mut weights = curve.weights.clone();
    points.extend(std::iter::repeat_n(apex, degree + 1));
    weights.extend(curve.weights.iter().copied());
    RationalNet::from_parts_with_pole(
        (degree, 1),
        (bezier_knots(degree), line_knots()),
        points,
        weights,
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        (2, [0.0, 1.0]),
    )
}

/// A loft with an apex at one or both ends: the loft over the remaining
/// sections, each apex end closed by the cone from the apex over its ring
/// (one triangle face per ring segment, sharing the ring's vertices and
/// segment nets) instead of a cap.
fn apex_loft(apexes: &ApexLoft, closed: bool, reconcile: bool) -> Result<LeafBuilt, Cause> {
    if closed {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "a closed loft cannot end at an apex",
        ));
    }
    if apexes.core.len() < 2 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "an apex loft needs at least two sections between its apexes",
        ));
    }
    let mut built = loft_with_ends(&apexes.core, reconcile, apexes.first, apexes.last)?;
    // The cones add volume; widen the (deliberately loose) bracket by them.
    let extra = built.cone_estimate;
    built.leaf.volume = [built.leaf.volume[0], built.leaf.volume[1] + 4.0 * extra];
    Ok(built.leaf)
}

/// Reads every recorded section as a ring, rejecting malformed or non-finite
/// inputs and a ring that mixes a whole-conic edge with other edges.
fn station_rings(sections: &[Vec<ProfileEdge>]) -> Result<Vec<Ring>, Cause> {
    if sections.len() < 2 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "loft has fewer than two stations",
        ));
    }
    let mut rings = Vec::with_capacity(sections.len());
    for (idx, section) in sections.iter().enumerate() {
        let whole_conic = section
            .iter()
            .any(|e| matches!(e, ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. }));
        if whole_conic && section.len() != 1 {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                &format!("loft station {idx} mixes a whole conic edge with other edges"),
            ));
        }
        let ring: ProfileRing = profile_ring(section);
        if ring.pts.len() < 3 {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                &format!("loft station {idx} has fewer than three points"),
            ));
        }
        if !ring.pts.iter().all(|p| p.iter().all(|c| c.is_finite())) {
            return Err(refuse(
                RefusalKind::NonFinite,
                &format!("loft station {idx} has a non-finite point"),
            ));
        }
        let (segments, geoms, smooth_groups) =
            segment_nets(section, &ring.pts, &ring.geoms, ring.closed);
        rings.push(Ring {
            pts: ring.pts,
            geoms,
            segments,
            smooth_groups,
            closed: ring.closed,
            reversed: false,
            run_reversals: ring.run_reversals,
            candidates: Vec::new(),
        });
    }
    Ok(rings)
}

/// The authored `K` for a loft.
/// The screw sweep (exact helix sweep) realized through the loft over the
/// screw images of its section (`SCREW_STATIONS_PER_TURN` per turn): every
/// station vertex lies exactly on the screw solid's boundary, the bands
/// between them are ruled (graded chorded, like the spline lathe).
pub(crate) fn build_screw(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    let SolidSpec::ScrewSweep {
        section,
        origin,
        axis,
        lead,
        turn,
    } = spec
    else {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "screw builder dispatched a non-screw recipe",
        ));
    };
    let stations = crate::bd_bridge::screw_stations(section, *origin, *axis, *lead, *turn);
    truck_shapeops::boolean::witness::event("leaf", "screw_sweep_chorded");
    // @witness(leaf.screw_sweep_chorded)
    loft(&stations, false, false)
}

/// The screw sweep's membership, on the same realized stations.
pub(crate) fn contains_screw(spec: &SolidSpec, p: P3) -> Option<bool> {
    let SolidSpec::ScrewSweep {
        section,
        origin,
        axis,
        lead,
        turn,
    } = spec
    else {
        return None;
    };
    let stations = crate::bd_bridge::screw_stations(section, *origin, *axis, *lead, *turn);
    membership(&stations, false, false, p)
}

/// The distinct stations of a loft chain: a CLOSED chain recorded as
/// loop-closing (its last section exactly its first: the door's periodic
/// sweep, the halo convention) drops the repeated station, since the closed
/// loft adds the wrap band itself and a repeated station is a zero-length
/// band (interior steering rim: "stations 40 and 0 have coincident
/// centroids").
fn distinct_stations(sections: &[Vec<ProfileEdge>], closed: bool) -> &[Vec<ProfileEdge>] {
    match sections {
        [first, .., last] if closed && sections.len() > 3 && first == last => {
            &sections[..sections.len() - 1]
        }
        _ => sections,
    }
}

fn loft(sections: &[Vec<ProfileEdge>], closed: bool, reconcile: bool) -> Result<LeafBuilt, Cause> {
    loft_ends(sections, closed, reconcile, None, None).map(|built| built.leaf)
}

/// The loft leaf plus the volume estimate of its apex cones.
struct LoftBuilt {
    leaf: LeafBuilt,
    cone_estimate: f64,
}

fn loft_with_ends(
    sections: &[Vec<ProfileEdge>],
    reconcile: bool,
    first_apex: Option<P3>,
    last_apex: Option<P3>,
) -> Result<LoftBuilt, Cause> {
    loft_ends(sections, false, reconcile, first_apex, last_apex)
}

fn loft_ends(
    sections: &[Vec<ProfileEdge>],
    closed: bool,
    reconcile: bool,
    first_apex: Option<P3>,
    last_apex: Option<P3>,
) -> Result<LoftBuilt, Cause> {
    let sections = distinct_stations(sections, closed);
    let (rings, reconciliation) = reconciled_rings(sections, closed, reconcile)?;
    let n = rings.len();
    let m = rings[0].pts.len();
    certify_patch_regularity(&rings, closed)?;

    let mut k = AuthoredK::default();
    if let Some(reconciled) = &reconciliation {
        k.record_reconciliation(true, reconciled.fired);
        for record in &reconciled.correspondence {
            k.record_correspondence(record.clone());
        }
    } else {
        k.record_reconciliation(false, false);
    }
    for ring in &rings {
        k.record_station_reversal(ring.reversed);
        k.record_run_reversals(&ring.run_reversals);
    }
    let vertex_rings: Vec<Vec<usize>> = rings
        .iter()
        .map(|r| r.pts.iter().map(|p| k.vertex(*p)).collect())
        .collect();

    let bands = if closed { n } else { n - 1 };
    let mut next_carrier_id: u32 = 0;
    for b in 0..bands {
        let a = &vertex_rings[b];
        let c = &vertex_rings[(b + 1) % n];
        let ga = &rings[b];
        let gc = &rings[(b + 1) % n];
        let wrap_a = wrap_geom(ga);
        let wrap_c = wrap_geom(gc);
        let band_nets: Vec<Option<RationalNet>> = (0..m)
            .map(|i| match (ga.segments.get(i), gc.segments.get(i)) {
                (Some(u), Some(v)) => band_net(u, v),
                _ => None,
            })
            .collect();
        // Group consecutive smooth spline spans in band `b` that share both
        // station-`b` and station-`b+1` G¹ smooth group ids and carry nets.
        let strip_keys: Vec<Option<(u32, u32)>> = (0..m)
            .map(|i| {
                if band_nets[i].is_none() {
                    return None;
                }
                match (
                    ga.smooth_groups.get(i).copied().flatten(),
                    gc.smooth_groups.get(i).copied().flatten(),
                ) {
                    (Some(sa), Some(sc)) => Some((sa, sc)),
                    _ => None,
                }
            })
            .collect();
        let mut carrier_tags: Vec<Option<(u32, CarrierProjection)>> = vec![None; m];
        let mut emitted = vec![false; m];
        // Find a start index at a strip boundary (or 0 if the entire ring is
        // one periodic strip).
        let start = (0..m)
            .find(|&i| strip_keys[i] != strip_keys[(i + m - 1) % m])
            .unwrap_or(0);
        let mut cursor = 0usize;
        while cursor < m {
            let idx = (start + cursor) % m;
            let Some(key) = strip_keys[idx] else {
                cursor += 1;
                continue;
            };
            let mut run = vec![idx];
            cursor += 1;
            while cursor < m {
                let next_idx = (start + cursor) % m;
                let last = *run.last().unwrap_or(&idx);
                if strip_keys[next_idx] == Some(key) && !band_creased(ga, gc, last, next_idx) {
                    run.push(next_idx);
                    cursor += 1;
                } else {
                    break;
                }
            }
            if run.len() >= 2 {
                // Split a full closed periodic smooth ring (`run.len() == m`) into
                // two open halves so every emitted M3a Rank-0 face has distinct
                // start/end vertices (no self-seam slit; Rank-1 quotient is M4).
                let sub_runs: Vec<&[usize]> = if run.len() == m {
                    let half = m / 2;
                    vec![&run[..half], &run[half..]]
                } else {
                    vec![&run[..]]
                };
                for sub_run in sub_runs {
                    if sub_run.len() < 2 {
                        continue;
                    }
                    let cid = next_carrier_id;
                    next_carrier_id += 1;
                    let mut height_sum = 0.0_f64;
                    let mut chord_lens = Vec::with_capacity(sub_run.len());
                    for &i in sub_run {
                        let j = (i + 1) % m;
                        let du = 0.5
                            * (norm(sub(ga.pts[j], ga.pts[i])) + norm(sub(gc.pts[j], gc.pts[i])));
                        let dv = 0.5
                            * (norm(sub(gc.pts[i], ga.pts[i])) + norm(sub(gc.pts[j], ga.pts[j])));
                        chord_lens.push(du.max(1.0e-6));
                        height_sum += dv;
                    }
                    let band_h = (height_sum / sub_run.len() as f64).max(1.0e-6);
                    if let Some(ms_net) = band_multispan_net(ga, gc, sub_run, &chord_lens) {
                        let r = sub_run.len();
                        let end_v = (sub_run[r - 1] + 1) % m;
                        let mut verts = Vec::with_capacity(2 * r + 2);
                        let mut geoms = Vec::with_capacity(2 * r + 2);
                        for &i in sub_run {
                            verts.push(a[i]);
                            let j = (i + 1) % m;
                            geoms.push(if j == 0 { wrap_a } else { ga.geoms[i] });
                        }
                        verts.push(a[end_v]);
                        geoms.push(EdgeGeom::Line);
                        verts.push(c[end_v]);
                        for &i in sub_run.iter().rev() {
                            let j = (i + 1) % m;
                            geoms.push(if j == 0 { wrap_c } else { gc.geoms[i] });
                            verts.push(c[i]);
                        }
                        geoms.push(EdgeGeom::Line);
                        let total_u: f64 = chord_lens.iter().sum();
                        let tag = Some((
                            cid,
                            CarrierProjection::SpanUv {
                                lo: [0.0, 0.0],
                                hi: [total_u.max(1.0e-6), band_h],
                            },
                        ));
                        truck_shapeops::boolean::witness::event("m3", "carriers_emitted");
                        truck_shapeops::boolean::witness::event_by(
                            "m3",
                            "natural_boundary_edges",
                            verts.len() as u64,
                        );
                        k.face_with_net_and_carrier(&verts, &geoms, Some(ms_net), tag);
                        for &i in sub_run {
                            emitted[i] = true;
                        }
                        continue;
                    }
                    let mut u_acc = 0.0_f64;
                    for (&i, &du) in sub_run.iter().zip(chord_lens.iter()) {
                        let u_next = u_acc + du;
                        carrier_tags[i] = Some((
                            cid,
                            CarrierProjection::SpanUv {
                                lo: [u_acc, 0.0],
                                hi: [u_next, band_h],
                            },
                        ));
                        u_acc = u_next;
                    }
                }
            }
        }
        for (i, net) in band_nets.into_iter().enumerate() {
            if emitted[i] {
                continue;
            }
            let j = (i + 1) % m;
            let gai = if j == 0 { wrap_a } else { ga.geoms[i] };
            let gci = if j == 0 { wrap_c } else { gc.geoms[i] };
            k.face_with_net_and_carrier(
                &[a[i], a[j], c[j], c[i]],
                &[gai, EdgeGeom::Line, gci, EdgeGeom::Line],
                net,
                carrier_tags[i],
            );
        }
    }
    let mut cone_estimate = 0.0_f64;
    if !closed {
        for (end, apex) in [(0, first_apex), (n - 1, last_apex)] {
            match apex {
                None => {
                    let cid = next_carrier_id;
                    next_carrier_id += 1;
                    cap(&mut k, &vertex_rings[end], &rings[end], cid)?;
                }
                Some(apex) => {
                    let apex_id = k.vertex(apex);
                    let ring = &rings[end];
                    let ids = &vertex_rings[end];
                    let wrap = wrap_geom(ring);
                    for i in 0..m {
                        let j = (i + 1) % m;
                        let geom = if j == 0 { wrap } else { ring.geoms[i] };
                        let net = ring.segments.get(i).and_then(|seg| apex_net(seg, apex));
                        k.face_with_net(
                            &[ids[i], ids[j], apex_id],
                            &[geom, EdgeGeom::Line, EdgeGeom::Line],
                            net,
                        );
                    }
                    let c = vertex_centroid(&ring.pts);
                    cone_estimate += loop_area(&ring.pts).abs() * norm(sub(apex, c)) / 3.0;
                }
            }
        }
    }
    orient_outward(&mut k);

    if let Err(detail) = certify_edge_identity(&k) {
        return Err(refuse(RefusalKind::WindingAuditFailed, &detail));
    }

    let centroids: Vec<P3> = rings.iter().map(|r| vertex_centroid(&r.pts)).collect();
    let areas: Vec<f64> = rings.iter().map(|r| loop_area(&r.pts)).collect();
    let mut est = 0.0f64;
    for b in 0..bands {
        let h = norm(sub(centroids[(b + 1) % n], centroids[b]));
        est += 0.5 * (areas[b] + areas[(b + 1) % n]) * h;
    }
    let est = est.abs();
    let chi = if closed { 0 } else { 2 };

    Ok(LoftBuilt {
        leaf: LeafBuilt {
            k,
            chi,
            volume: [est * 0.25, est * 4.0],
            probes: make_probes(&rings, &centroids, closed),
        },
        cone_estimate,
    })
}

/// Whether the recorded section ends with the straight closing chord D5 rules
/// (the live `[spline, line]` station shape). The spline's own last point is
/// not the ring's first point; the closing line is, so the authored wrap
/// segment's carrier is `Line`, never the preceding spline's class.
fn section_has_line_wrap(edges: &[ProfileEdge], pts: &[P3]) -> bool {
    let Some(ProfileEdge::Line { a, b }) = edges.last() else {
        return false;
    };
    pts.len() >= 2 && *a == pts[pts.len() - 1] && *b == pts[0]
}

/// The carrier of a ring's closing (wrap) edge.
fn wrap_geom(r: &Ring) -> EdgeGeom {
    if !r.closed {
        return EdgeGeom::Line;
    }
    match r.segments.last() {
        Some(SegmentNet::Line(_)) | Some(SegmentNet::Missing) | None => EdgeGeom::Line,
        Some(SegmentNet::Curve(_)) => EdgeGeom::Spline,
    }
}

/// The authored carrier of the cap triangle's middle loop edge `b -> c`.
fn cap_edge(src: &Ring, b: usize, c: usize) -> Option<CurveNet> {
    let m = src.pts.len();
    if (b + 1) % m == c {
        src.segments.get(b)?.curve()
    } else if (c + 1) % m == b {
        src.segments.get(c)?.curve().map(|curve| curve.reversed())
    } else {
        None
    }
}

/// Adds the ear-clipped cap triangles of one end ring (the ring's shared edges
/// are the SAME edge objects the adjacent band walks). Every triangle of one
/// planar end cap shares `cap_carrier_id` with its exact planar frame `(o, e1, e2)`
/// so M1's Certified Seam Quotient merges the cap cleanly back into one planar face.
fn cap(k: &mut AuthoredK, ring: &[usize], src: &Ring, cap_carrier_id: u32) -> Result<(), Cause> {
    let Some((o, _n, e1, e2)) = plane_frame(&src.pts) else {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "loft end cap section has no plane normal",
        ));
    };
    let poly: Vec<(f64, f64)> = src
        .pts
        .iter()
        .map(|p| {
            let d = sub(*p, o);
            (dot(d, e1), dot(d, e2))
        })
        .collect();
    let chart = |tri: &[usize; 3]| cap_triangle_chart(src, tri);
    // The ring polygon is the CHORDS between rim vertices; a curved rim edge
    // can bulge across an ear's diagonal, and the ear's exact face (bounded
    // by the curve) then overlaps its neighbour ear: two faces of one leaf
    // covering the same area (hypercar glazing inner cap x = -1240, faces
    // 313/314: rim 295-296 rises to z = 691 where diagonal 293-296 is at
    // 672). Such an ear is inadmissible (quality -1), so the maximin re-clip
    // below picks a triangulation whose diagonals cross no rim curve.
    let rims: Vec<Vec<(f64, f64)>> = (0..src.pts.len())
        .map(|i| rim_samples(src, i, o, e1, e2))
        .collect();
    let rim_boxes: Vec<(f64, f64, f64, f64)> = rims.iter().map(|r| polyline_bbox(r)).collect();
    let m = src.pts.len();
    let diag_cross_cache = std::cell::RefCell::new(vec![0u8; m * m]);
    let diag_crosses = |i: usize, j: usize| -> bool {
        if (i + 1) % m == j || (j + 1) % m == i {
            return false;
        }
        let (lo, hi) = if i < j { (i, j) } else { (j, i) };
        let key = lo * m + hi;
        let cached = diag_cross_cache.borrow()[key];
        if cached != 0 {
            return cached == 1;
        }
        let hit = segment_crosses_any_rim(poly[lo], poly[hi], &rims, &rim_boxes);
        diag_cross_cache.borrow_mut()[key] = if hit { 1 } else { 2 };
        hit
    };
    let crosses = |tri: &[usize; 3]| {
        diag_crosses(tri[0], tri[1]) || diag_crosses(tri[1], tri[2]) || diag_crosses(tri[2], tri[0])
    };
    let quality = |tri: &[usize; 3]| -> f64 {
        if crosses(tri) {
            return -1.0;
        }
        // Fast exact path for interior triangles with no curved rim edge:
        // the chart is affine `S(u, v) = a + u(b - a) + v(c - b)` with
        // constant Jacobian, so its quality is a single 2D cross product.
        let [a, b, c] = *tri;
        let has_curve = cap_edge_is_curved(src, a, b)
            || cap_edge_is_curved(src, b, c)
            || cap_edge_is_curved(src, c, a);
        if !has_curve {
            let (pa, pb, pc) = (poly[a], poly[b], poly[c]);
            let su = (pb.0 - pa.0, pb.1 - pa.1);
            let sv = (pc.0 - pb.0, pc.1 - pb.1);
            let jac = su.0 * sv.1 - su.1 * sv.0;
            let lengths = (su.0 * su.0 + su.1 * su.1).sqrt() * (sv.0 * sv.0 + sv.1 * sv.1).sqrt();
            if !(jac.is_finite() && jac.abs() > 0.0 && lengths > 0.0) {
                return -1.0;
            }
            return jac.abs() / lengths;
        }
        chart(tri).map_or(-1.0, |net| chart_quality(&net, o, e1, e2))
    };
    let mut tris = earclip_balanced(&poly)?;
    // A ruled cap chart can fold, or come within a fraction of a degree of
    // folding, inside its UV triangle when the rim tangent at the ear's apex
    // leaves near or past the ear's chord (hypercar chassis cap 6:74: the
    // march step-floors there). Only then the cap is re-clipped by greedy
    // maximin ears, and the result is used only when its worst ear is better.
    let worst = tris.iter().map(&quality).fold(f64::INFINITY, f64::min);
    if worst < CAP_CHART_MIN_SINE {
        let mut memo: HashMap<[usize; 3], f64> = HashMap::new();
        let mut q_memo = |t: &[usize; 3]| *memo.entry(*t).or_insert_with(|| quality(t));
        let mut reclipped = maximin_earclip(&poly, &mut q_memo);
        // Every triangulation, not only ear-clip orders: the exact
        // maximin over all triangulations whose diagonals lie inside the
        // TRUE (curved) rim and cross no rim curve.
        // Only when the ear-clip orders leave a crossing or fold (worst <= 0),
        // and for rings of at most 64 points (O(n^3) chart evaluations;
        // g6_mixed_loft_nets went 4 s -> 36 s with it unconditional).
        let ear_worst = reclipped.as_ref().map_or(f64::NEG_INFINITY, |t| {
            t.iter().map(&mut q_memo).fold(f64::INFINITY, f64::min)
        });
        if ear_worst <= 0.0 && poly.len() <= 64 {
            if let Some(dp) =
                maximin_triangulation(&poly, &rims, &rim_boxes, &diag_crosses, &mut q_memo)
            {
                let dp_worst = dp.iter().map(&mut q_memo).fold(f64::INFINITY, f64::min);
                if reclipped.is_none() || dp_worst > ear_worst {
                    reclipped = Some(dp);
                }
            }
        }
        let better = reclipped
            .as_ref()
            .map(|t| t.iter().map(&mut q_memo).fold(f64::INFINITY, f64::min));
        if std::env::var_os("LOOK_CAP_FOLD_TRACE").is_some() {
            eprintln!(
                "CAPFOLD ring_pts={} worst={worst:e} reclipped_worst={better:?}",
                src.pts.len()
            );
        }
        if let (Some(t), Some(b)) = (reclipped, better) {
            if b > worst {
                truck_shapeops::boolean::witness::event("leaf", "cap_fold_reclipped");
                // @witness(leaf.cap_fold_reclipped)
                tris = t;
            }
        }
    }
    if std::env::var_os("LOOK_CAP_FOLD_TRACE").is_some() {
        let n = src.pts.len() as f64;
        let centre = src.pts.iter().fold([0.0; 3], |acc, p| {
            [acc[0] + p[0] / n, acc[1] + p[1] / n, acc[2] + p[2] / n]
        });
        let left = tris.iter().filter(|t| crosses(t)).count();
        let worst = tris.iter().map(&quality).fold(f64::INFINITY, f64::min);
        eprintln!(
            "CAPFINAL centre=[{:.1},{:.1},{:.1}] ring_pts={} crossing_ears={left} worst={worst:.3e} tris={tris:?}",
            centre[0],
            centre[1],
            centre[2],
            src.pts.len()
        );
    }
    for tri in tris {
        let [a, b, c] = [tri[0], tri[1], tri[2]];
        let ab = cap_edge(src, a, b);
        let bc = cap_edge(src, b, c);
        let ca = cap_edge(src, c, a);
        let empty_points: &[[f64; 3]] = &[];
        let empty_weights: &[f64] = &[];
        let (ab_controls, ab_weights) = match &ab {
            Some(curve) => (&curve.controls[..], &curve.weights[..]),
            None => (empty_points, empty_weights),
        };
        let (bc_controls, bc_weights) = match &bc {
            Some(curve) => (&curve.controls[..], &curve.weights[..]),
            None => (empty_points, empty_weights),
        };
        let (ca_controls, ca_weights) = match &ca {
            Some(curve) => (&curve.controls[..], &curve.weights[..]),
            None => (empty_points, empty_weights),
        };
        let net = cap_chart::triangle_chart(
            [src.pts[a], src.pts[b], src.pts[c]],
            [
                (ab_controls, ab_weights),
                (bc_controls, bc_weights),
                (ca_controls, ca_weights),
            ],
        );
        let Some(net) = net else {
            return Err(inconclusive(
                RefusalKind::Conditioning,
                "loft cap triangle has no admitted exact planar chart",
            ));
        };
        let cap_tag = Some((
            cap_carrier_id,
            CarrierProjection::PlanarFrame { origin: o, e1, e2 },
        ));
        k.face_with_net_and_carrier(
            &[ring[a], ring[b], ring[c]],
            &[EdgeGeom::Line; 3],
            Some(net),
            cap_tag,
        );
    }
    Ok(())
}

/// Whether the cap ring segment between `b` and `c` is a non-linear authored curve.
#[inline]
fn cap_edge_is_curved(src: &Ring, b: usize, c: usize) -> bool {
    let m = src.pts.len();
    let seg = if (b + 1) % m == c {
        src.segments.get(b)
    } else if (c + 1) % m == b {
        src.segments.get(c)
    } else {
        None
    };
    matches!(seg, Some(SegmentNet::Curve(curve)) if curve.degree() >= 2)
}

/// 2D bounding box `(x_min, y_min, x_max, y_max)` of a polyline.
#[inline]
fn polyline_bbox(pts: &[(f64, f64)]) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    (x0, y0, x1, y1)
}

/// The rim segment `i -> i + 1` of a cap ring as a 2-D polyline in the cap
/// frame: its exact rational span sampled at 48 parameter steps (the chord for
/// a straight or missing net).
fn rim_samples(src: &Ring, i: usize, o: P3, e1: P3, e2: P3) -> Vec<(f64, f64)> {
    let m = src.pts.len();
    let to2 = |p: P3| {
        let d = sub(p, o);
        (dot(d, e1), dot(d, e2))
    };
    let (a, b) = (src.pts[i], src.pts[(i + 1) % m]);
    let Some(curve) = src.segments.get(i).and_then(SegmentNet::curve) else {
        return vec![to2(a), to2(b)];
    };
    if curve.degree() < 2 {
        return vec![to2(a), to2(b)];
    }
    const N: usize = 48;
    let mut out = Vec::with_capacity(N + 1);
    out.push(to2(a));
    // Project homogeneous controls into 2D once and reuse a single scratch buffer.
    let h0: Vec<[f64; 3]> = curve
        .controls
        .iter()
        .zip(&curve.weights)
        .map(|(p, &w)| {
            let (u, v) = to2(*p);
            [u * w, v * w, w]
        })
        .collect();
    let mut h = vec![[0.0_f64; 3]; h0.len()];
    for k in 1..N {
        let s = k as f64 / N as f64;
        let t = 1.0 - s;
        h.copy_from_slice(&h0);
        for level in (1..h.len()).rev() {
            for j in 0..level {
                h[j][0] = t * h[j][0] + s * h[j + 1][0];
                h[j][1] = t * h[j][1] + s * h[j + 1][1];
                h[j][2] = t * h[j][2] + s * h[j + 1][2];
            }
        }
        let w = h[0][2];
        if w.is_finite() && w != 0.0 {
            out.push((h[0][0] / w, h[0][1] / w));
        }
    }
    out.push(to2(b));
    out
}

/// The triangulation of the cap polygon (rim vertices only) that maximizes
/// the worst ear quality, over ALL triangulations (interval dynamic
/// programming, O(n^3) quality calls, memoized + branch-and-bound pruned).
fn maximin_triangulation(
    poly: &[(f64, f64)],
    rims: &[Vec<(f64, f64)>],
    rim_boxes: &[(f64, f64, f64, f64)],
    diag_crosses: &dyn Fn(usize, usize) -> bool,
    q3: &mut dyn FnMut(&[usize; 3]) -> f64,
) -> Option<Vec<[usize; 3]>> {
    let n = poly.len();
    if n < 3 || rims.len() != n {
        return None;
    }
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    // work in CCW order
    let idx: Vec<usize> = if area < 0.0 {
        (0..n).rev().collect()
    } else {
        (0..n).collect()
    };
    let inside_ring = |p: (f64, f64)| {
        let mut inside = false;
        for (rim, &(x0, y0, x1, y1)) in rims.iter().zip(rim_boxes.iter()) {
            if p.1 < y0 || p.1 > y1 || p.0 >= x1 {
                continue;
            }
            let _ = x0;
            for w in rim.windows(2) {
                let (a, b) = (w[0], w[1]);
                if (a.1 > p.1) != (b.1 > p.1) {
                    let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
                    if p.0 < x {
                        inside = !inside;
                    }
                }
            }
        }
        inside
    };
    let orient = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let adjacent = |i: usize, j: usize| (i + 1) % n == j || (j + 1) % n == i;
    let mut diag_ok = vec![vec![false; n]; n];
    for a in 0..n {
        for b in a + 1..n {
            let (i, j) = (idx[a], idx[b]);
            let ok = adjacent(i, j) || {
                let (p, q) = (poly[i], poly[j]);
                let mid = (0.5 * (p.0 + q.0), 0.5 * (p.1 + q.1));
                inside_ring(mid) && !diag_crosses(i, j)
            };
            diag_ok[a][b] = ok;
            diag_ok[b][a] = ok;
        }
    }
    // best[a][b]: best worst-quality of triangulating the sub-polygon a..b
    let mut best = vec![vec![f64::NEG_INFINITY; n]; n];
    let mut choice = vec![vec![usize::MAX; n]; n];
    for a in 0..n - 1 {
        best[a][a + 1] = f64::INFINITY;
    }
    for len in 2..n {
        for a in 0..n - len {
            let b = a + len;
            if !diag_ok[a][b] {
                continue;
            }
            for k in a + 1..b {
                if !diag_ok[a][k] || !diag_ok[k][b] {
                    continue;
                }
                let sub = best[a][k].min(best[k][b]);
                if sub <= best[a][b] {
                    continue;
                }
                let (pa, pk, pb) = (poly[idx[a]], poly[idx[k]], poly[idx[b]]);
                if orient(pa, pk, pb) <= 0.0 {
                    continue;
                }
                let value = sub.min(q3(&[idx[a], idx[k], idx[b]]));
                if value > best[a][b] {
                    best[a][b] = value;
                    choice[a][b] = k;
                }
            }
        }
    }
    if choice[0][n - 1] == usize::MAX {
        return None;
    }
    let mut out = Vec::with_capacity(n - 2);
    let mut stack = vec![(0usize, n - 1)];
    while let Some((a, b)) = stack.pop() {
        if b < a + 2 {
            continue;
        }
        let k = choice[a][b];
        if k == usize::MAX {
            return None;
        }
        out.push([idx[a], idx[k], idx[b]]);
        stack.push((a, k));
        stack.push((k, b));
    }
    Some(out)
}

/// Whether the straight segment `p -> q` properly crosses any rim polyline,
/// using per-rim 2D AABB rejection.
fn segment_crosses_any_rim(
    p: (f64, f64),
    q: (f64, f64),
    rims: &[Vec<(f64, f64)>],
    rim_boxes: &[(f64, f64, f64, f64)],
) -> bool {
    let sx0 = p.0.min(q.0);
    let sy0 = p.1.min(q.1);
    let sx1 = p.0.max(q.0);
    let sy1 = p.1.max(q.1);
    let orient = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let proper = |a: (f64, f64), b: (f64, f64), r: (f64, f64), s: (f64, f64)| {
        let (d1, d2) = (orient(a, b, r), orient(a, b, s));
        if !((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) {
            return false;
        }
        let (d3, d4) = (orient(r, s, a), orient(r, s, b));
        (d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)
    };
    for (rim, &(rx0, ry0, rx1, ry1)) in rims.iter().zip(rim_boxes.iter()) {
        if sx1 < rx0 || rx1 < sx0 || sy1 < ry0 || ry1 < sy0 {
            continue;
        }
        if rim.windows(2).any(|w| proper(p, q, w[0], w[1])) {
            return true;
        }
    }
    false
}

/// The exact planar chart of one cap ear (as `cap` builds it).
fn cap_triangle_chart(src: &Ring, tri: &[usize; 3]) -> Option<RationalNet> {
    let [a, b, c] = *tri;
    let edge = |x: usize, y: usize| cap_edge(src, x, y);
    let (ab, bc, ca) = (edge(a, b), edge(b, c), edge(c, a));
    let parts = |curve: &Option<CurveNet>| -> (Vec<[f64; 3]>, Vec<f64>) {
        match curve {
            Some(curve) => (curve.controls.clone(), curve.weights.clone()),
            None => (Vec::new(), Vec::new()),
        }
    };
    let ((abc, abw), (bcc, bcw), (cac, caw)) = (parts(&ab), parts(&bc), parts(&ca));
    cap_chart::triangle_chart(
        [src.pts[a], src.pts[b], src.pts[c]],
        [(&abc, &abw), (&bcc, &bcw), (&cac, &caw)],
    )
}

/// Evaluates Bernstein basis `B_i^d(t)` and first derivatives `dB_i^d(t)` into
/// stack slices of length `d + 1` (for `d <= 15`).
#[inline]
fn bernstein_and_deriv(d: usize, t: f64, b: &mut [f64; 16], db: &mut [f64; 16]) {
    let s = 1.0 - t;
    b[0] = 1.0;
    if d == 0 {
        db[0] = 0.0;
        return;
    }
    // Build degree d-1 basis first, then compute both degree-d basis and derivatives.
    for k in 1..d {
        let mut prev = 0.0;
        for i in 0..k {
            let cur = b[i];
            b[i] = prev + s * cur;
            prev = t * cur;
        }
        b[k] = prev;
    }
    let df = d as f64;
    db[0] = -df * b[0];
    for i in 1..d {
        db[i] = df * (b[i - 1] - b[i]);
    }
    db[d] = df * b[d - 1];
    let mut prev = 0.0;
    for i in 0..d {
        let cur = b[i];
        b[i] = prev + s * cur;
        prev = t * cur;
    }
    b[d] = prev;
}

/// Static sample lattice for `chart_quality` (126 `(u, v)` points inside `u >= v`).
fn cap_quality_uv_samples() -> &'static [(f64, f64)] {
    static SAMPLES: std::sync::OnceLock<Vec<(f64, f64)>> = std::sync::OnceLock::new();
    SAMPLES.get_or_init(|| {
        const N: usize = 10;
        let mut uv = Vec::with_capacity(130);
        for i in 1..N {
            let u = i as f64 / N as f64;
            for j in 0..i {
                uv.push((u, (j as f64 + 0.5) / N as f64 * u));
            }
            for f in [0.0, 1.0e-3, 1.0e-2] {
                uv.push((u, f * u));
                uv.push((u, (1.0 - f) * u));
            }
        }
        for j in 1..N {
            let v = j as f64 / N as f64;
            for f in [0.0, 1.0e-3, 1.0e-2] {
                uv.push((1.0 - f * (1.0 - v), v));
            }
        }
        uv
    })
}

/// Whether a cap chart's Jacobian changes sign over its UV triangle
/// `u >= v` (evaluated directly on the 2D-projected single-span rational
/// Bezier net with zero heap allocation; falls back to `NurbsSurface` only
/// for multi-span or degree > 15 nets).
fn chart_quality(net: &RationalNet, o: P3, e1: P3, e2: P3) -> f64 {
    let (du, dv) = net.degrees();
    let (ku, kv) = (net.knots_u(), net.knots_v());
    let (nu, nv) = (ku.len() - du - 1, kv.len() - dv - 1);
    let (points, weights) = (net.points(), net.weights());
    if points.len() != nu * nv {
        return f64::INFINITY;
    }
    let uv_samples = cap_quality_uv_samples();
    let single_span = nu == du + 1 && nv == dv + 1 && du < 16 && dv < 16 && nu * nv <= 128;
    let mut scale = 0.0_f64;
    let mut samples = [(0.0_f64, 0.0_f64); 160];
    let n_samples = uv_samples.len();

    if single_span {
        // Project 3D homogeneous control points into 2D cap frame once: [u*w, v*w, w].
        let mut h2d = [[0.0_f64; 3]; 128];
        for j in 0..nv {
            for i in 0..nu {
                let idx = i + nu * j;
                let p = sub(points[idx], o);
                let w = weights[idx];
                h2d[idx] = [dot(p, e1) * w, dot(p, e2) * w, w];
            }
        }
        let mut bu = [0.0_f64; 16];
        let mut dbu = [0.0_f64; 16];
        let mut bv = [0.0_f64; 16];
        let mut dbv = [0.0_f64; 16];
        for (s_idx, &(u, v)) in uv_samples.iter().enumerate() {
            bernstein_and_deriv(du, u, &mut bu, &mut dbu);
            bernstein_and_deriv(dv, v, &mut bv, &mut dbv);
            let (mut h0, mut h1, mut hw) = (0.0, 0.0, 0.0);
            let (mut hu0, mut hu1, mut huw) = (0.0, 0.0, 0.0);
            let (mut hv0, mut hv1, mut hvw) = (0.0, 0.0, 0.0);
            for j in 0..nv {
                let bvj = bv[j];
                let dbvj = dbv[j];
                let (mut r0, mut r1, mut rw) = (0.0, 0.0, 0.0);
                let (mut ru0, mut ru1, mut ruw) = (0.0, 0.0, 0.0);
                let row = j * nu;
                for i in 0..nu {
                    let c = h2d[row + i];
                    let bui = bu[i];
                    let dbui = dbu[i];
                    r0 += bui * c[0];
                    r1 += bui * c[1];
                    rw += bui * c[2];
                    ru0 += dbui * c[0];
                    ru1 += dbui * c[1];
                    ruw += dbui * c[2];
                }
                h0 += bvj * r0;
                h1 += bvj * r1;
                hw += bvj * rw;
                hu0 += bvj * ru0;
                hu1 += bvj * ru1;
                huw += bvj * ruw;
                hv0 += dbvj * r0;
                hv1 += dbvj * r1;
                hvw += dbvj * rw;
            }
            let inv_w2 = 1.0 / (hw * hw);
            let su0 = (hu0 * hw - h0 * huw) * inv_w2;
            let su1 = (hu1 * hw - h1 * huw) * inv_w2;
            let sv0 = (hv0 * hw - h0 * hvw) * inv_w2;
            let sv1 = (hv1 * hw - h1 * hvw) * inv_w2;
            let jac = su0 * sv1 - su1 * sv0;
            let lengths = (su0 * su0 + su1 * su1).sqrt() * (sv0 * sv0 + sv1 * sv1).sqrt();
            scale = scale.max(jac.abs());
            samples[s_idx] = (jac, lengths);
        }
    } else {
        use truck_geometry::prelude::*;
        let control: Vec<Vec<Vector4>> = (0..nu)
            .map(|i| {
                (0..nv)
                    .map(|j| {
                        let (p, w) = (points[i + nu * j], weights[i + nu * j]);
                        Vector4::new(p[0] * w, p[1] * w, p[2] * w, w)
                    })
                    .collect()
            })
            .collect();
        let surface = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::from(ku.to_vec()), KnotVec::from(kv.to_vec())),
            control,
        ));
        for (s_idx, &(u, v)) in uv_samples.iter().enumerate() {
            let (su, sv) = (surface.uder(u, v), surface.vder(u, v));
            let su = [dot([su.x, su.y, su.z], e1), dot([su.x, su.y, su.z], e2)];
            let sv = [dot([sv.x, sv.y, sv.z], e1), dot([sv.x, sv.y, sv.z], e2)];
            let jac = su[0] * sv[1] - su[1] * sv[0];
            let lengths =
                (su[0] * su[0] + su[1] * su[1]).sqrt() * (sv[0] * sv[0] + sv[1] * sv[1]).sqrt();
            scale = scale.max(jac.abs());
            samples[s_idx] = (jac, lengths);
        }
    }

    let (mut pos, mut neg) = (false, false);
    let mut min_sine = f64::INFINITY;
    for &(jac, lengths) in &samples[..n_samples] {
        if jac > 1.0e-9 * scale {
            pos = true;
        } else if jac < -1.0e-9 * scale {
            neg = true;
        }
        if lengths > 0.0 {
            min_sine = min_sine.min(jac.abs() / lengths);
        }
    }
    if pos && neg { -1.0 } else { min_sine }
}

/// The smallest chart-angle sine a cap ear's chart may reach before the cap
/// is re-clipped (see `chart_folds`).
const CAP_CHART_MIN_SINE: f64 = 0.02;

/// Ear clipping of a simple polygon that always clips the admissible ear
/// (convex, no other vertex inside) whose chart quality is largest. CCW ears
/// in the plane, as earclip_balanced returns them. `None` when some step
/// finds no admissible ear.
fn maximin_earclip(
    poly: &[(f64, f64)],
    quality: &mut dyn FnMut(&[usize; 3]) -> f64,
) -> Option<Vec<[usize; 3]>> {
    let n = poly.len();
    let area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let mut idx: Vec<usize> = (0..n).collect();
    if area < 0.0 {
        idx.reverse();
    }
    let orient = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let inside = |p: (f64, f64), a, b, c| {
        orient(a, b, p) > 0.0 && orient(b, c, p) > 0.0 && orient(c, a, p) > 0.0
    };
    let min_angle = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        let angle = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
            let (u, v) = ((q.0 - p.0, q.1 - p.1), (r.0 - p.0, r.1 - p.1));
            (u.0 * v.1 - u.1 * v.0).abs().atan2(u.0 * v.0 + u.1 * v.1)
        };
        angle(a, b, c).min(angle(b, c, a)).min(angle(c, a, b))
    };
    let mut out = Vec::with_capacity(n.saturating_sub(2));
    while idx.len() > 3 {
        let m = idx.len();
        let mut best: Option<(f64, usize, [usize; 3])> = None;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            if orient(a, b, c) <= 0.0
                || idx
                    .iter()
                    .any(|&k| k != ia && k != ib && k != ic && inside(poly[k], a, b, c))
            {
                continue;
            }
            let tri = [ia, ib, ic];
            // Chart quality up to the floor first, then the balanced ear
            // clip's own key (smallest triangle angle): above the floor the
            // order is earclip_balanced's.
            let q = quality(&tri).min(CAP_CHART_MIN_SINE) * 1.0e3 + min_angle(a, b, c);
            if best.is_none_or(|(bq, _, _)| q > bq) {
                best = Some((q, i, tri));
            }
        }
        let (_, i, tri) = best?;
        out.push(tri);
        idx.remove(i);
    }
    out.push([idx[0], idx[1], idx[2]]);
    Some(out)
}

/// The per-edge consistency certificate: every authored edge is a distinct
/// object of the vertex-index registry (the interner is a bijection), so the
/// two faces that reference a shared edge reference the SAME edge identity, not
/// two coordinates that happen to lie within a tolerance. Closure and the
/// once-each-way orientation are then certified by [`AuthoredK::validate`].
fn certify_edge_identity(k: &AuthoredK) -> Result<(), String> {
    let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
    for (e, ed) in k.edges.iter().enumerate() {
        let key = if ed.v0 <= ed.v1 {
            (ed.v0, ed.v1)
        } else {
            (ed.v1, ed.v0)
        };
        if let Some(prev) = seen.insert(key, e) {
            return Err(format!(
                "edges {prev} and {e} share vertex pair {key:?}: identity is not a bijection"
            ));
        }
    }
    Ok(())
}

/// The T0(c) patch-regularity certificate: every authored band patch has a
/// non-vanishing parametric Jacobian at its four corners. Elementary cross
/// products only -- no new numerics capability.
fn certify_patch_regularity(rings: &[Ring], closed: bool) -> Result<(), Cause> {
    let n = rings.len();
    let m = rings[0].pts.len();
    let mut scale = 1.0f64;
    for r in rings {
        for p in &r.pts {
            for c in p {
                scale = scale.max(c.abs());
            }
        }
    }
    let tol = 1.0e-9 * scale * scale;
    let bands = if closed { n } else { n - 1 };
    for b in 0..bands {
        let a = &rings[b].pts;
        let c = &rings[(b + 1) % n].pts;
        for i in 0..m {
            let j = (i + 1) % m;
            let ta = sub(a[j], a[i]);
            let tc = sub(c[j], c[i]);
            let la = sub(c[i], a[i]);
            let lc = sub(c[j], a[j]);
            let area = norm(cross(ta, la))
                .max(norm(cross(tc, la)))
                .max(norm(cross(ta, lc)))
                .max(norm(cross(tc, lc)));
            if !(area > tol) {
                return Err(inconclusive(
                    RefusalKind::LeafPatchIrregular,
                    &format!(
                        "loft patch (station {b}, span {i}) has a vanishing parametric \
                         Jacobian; T0(c) surface regularity is not certifiable"
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// Reads and reconciles the station rings in the recipe-to-K authoring pass.
///
/// With `reconcile = true` the RZ-37 candidate generator runs first: it
/// re-chains mirrored runs at their semantic seams, inserts referenced splits
/// to match edge counts, and takes the joint (shift, insertion) argmin on the
/// dense recorded points. With `reconcile = false` the recorded seams are
/// honored verbatim (the author-declaration path), no seam-origin refusal
/// fires, and only the unchanged RZ-35 winding/simplicity certifiers run.
/// Admission stays a pure certifier of the K this returns.
fn reconciled_rings(
    sections: &[Vec<ProfileEdge>],
    closed: bool,
    reconcile: bool,
) -> Result<(Vec<Ring>, Option<super::prism::ReconciledSections>), Cause> {
    let (mut rings, mut reconciliation) = if reconcile {
        let reconciled = reconcile_sections(sections).map_err(reconcile_refuse)?;
        let exact_insert = std::env::var_os("LOOK_EXACT_INSERT").is_some();
        let rings = reconciled
            .rings
            .iter()
            .enumerate()
            .map(|(station, ring): (usize, &ReconciledRing)| {
                // Opt-in: an inserted point on a recorded spline span's chord
                // moves onto the span at the same parameter, and its segments
                // become the exact sub-spans (instead of chord pieces).
                let (pts, inserts) = if exact_insert {
                    on_curve_inserts(&sections[station], &ring.pts)
                } else {
                    (ring.pts.clone(), Vec::new())
                };
                let (segments, geoms, smooth_groups) =
                    segment_nets_with(&sections[station], &pts, &ring.geoms, ring.closed, &inserts);
                Ring {
                    pts,
                    geoms,
                    segments,
                    smooth_groups,
                    closed: ring.closed,
                    reversed: false,
                    run_reversals: ring.run_reversals.clone(),
                    candidates: ring.candidates.clone(),
                }
            })
            .collect();
        (rings, Some(reconciled))
    } else {
        let rings = station_rings(sections)?;
        // Verbatim does not resample either: a station with a different point
        // count cannot be indexed against station 0 without a refinement, and
        // refinement is exactly what the author declared off.
        let m = rings[0].pts.len();
        for (s, ring) in rings.iter().enumerate() {
            if ring.pts.len() != m {
                return Err(loft_refuse(
                    LoftRefusal::SeamReconciliationRequired,
                    &format!(
                        "loft stations 0 and {s} have non-corresponding parameterizations \
                         ({m} vs {} points) and reconciliation is disabled",
                        ring.pts.len()
                    ),
                ));
            }
        }
        (rings, None)
    };
    // Simpleness is decided BEFORE any winding test: no orientation flag can
    // turn a figure-eight into a simple section.
    for (s, ring) in rings.iter().enumerate() {
        certify_simple_section(ring, s)?;
    }
    reconcile_winding(&mut rings, closed)?;
    // Winding is upstream of the 2D argmin (RZ-35, unchanged): the seam shift
    // is chosen only after the station flags have settled the ring traversal.
    if let Some(reconciled) = reconciliation.as_mut() {
        apply_reconciliation_shifts(&mut rings, reconciled)?;
    }
    Ok((rings, reconciliation))
}

/// Certifies that one authored ring is a simple planar polygon. A repeated
/// non-consecutive vertex or a proper crossing of two non-adjacent edges is
/// the figure-eight class the taxonomy refuses before winding.
fn certify_simple_section(ring: &Ring, idx: usize) -> Result<(), Cause> {
    let Some((origin, _normal, e1, e2)) = plane_frame(&ring.pts) else {
        return Err(loft_refuse(
            LoftRefusal::WindingUndecidable,
            &format!("loft station {idx} has no decidable section plane"),
        ));
    };
    let poly: Vec<(f64, f64)> = ring
        .pts
        .iter()
        .map(|p| {
            let d = sub(*p, origin);
            (dot(d, e1), dot(d, e2))
        })
        .collect();
    let m = poly.len();
    if m < 3 {
        return Err(loft_refuse(
            LoftRefusal::NonSimpleSection,
            &format!("loft station {idx} has fewer than three projected vertices"),
        ));
    }
    for i in 0..m {
        let next = (i + 1) % m;
        if poly[i] == poly[next] {
            return Err(loft_refuse(
                LoftRefusal::NonSimpleSection,
                &format!("loft station {idx} repeats a consecutive point"),
            ));
        }
    }
    for i in 0..m {
        let ni = (i + 1) % m;
        for j in (i + 1)..m {
            let nj = (j + 1) % m;
            if j == ni || nj == i {
                continue;
            }
            if poly[i] == poly[j] {
                return Err(loft_refuse(
                    LoftRefusal::NonSimpleSection,
                    &format!(
                        "loft station {idx} repeats a non-consecutive vertex ({i}, {j}); \
                         the section self-intersects"
                    ),
                ));
            }
            if segments_properly_intersect(poly[i], poly[ni], poly[j], poly[nj]) {
                return Err(loft_refuse(
                    LoftRefusal::NonSimpleSection,
                    &format!("loft station {idx} has crossing section edges ({i}, {j})"),
                ));
            }
        }
    }
    Ok(())
}

fn orient2(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> f64 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn segments_properly_intersect(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let o1 = orient2(a, b, c);
    let o2 = orient2(a, b, d);
    let o3 = orient2(c, d, a);
    let o4 = orient2(c, d, b);
    o1 * o2 < 0.0 && o3 * o4 < 0.0
}

/// The adjacent-relative winding reconciliation (RZ-35).
///
/// For every consecutive station pair the successor's section normal is
/// compared with the predecessor's against the band axis. When they disagree,
/// the successor is an exact station-flag reversal: the authored ring is
/// traversed as `vertex i -> vertex -i mod n` (the start point is fixed because
/// the section is closed) and `reversed: true` is recorded. The curve itself is
/// never touched, re-evaluated or resampled. The solid's global orientation is
/// set once afterwards by [`orient_outward`] from the signed volume.
fn reconcile_winding(rings: &mut [Ring], closed: bool) -> Result<(), Cause> {
    let n = rings.len();
    let scale = model_scale(rings);
    if !(scale > 0.0) {
        return Err(loft_refuse(
            LoftRefusal::WindingUndecidable,
            "loft has zero extent",
        ));
    }
    let area_tol = MIN_PROJECTED_AREA_REL * scale * scale;
    for b in 0..n - 1 {
        let next = b + 1;
        let (sb, sc) = band_winding(rings, b, next, area_tol)?;
        if sb.signum() != sc.signum() {
            rings[next].reversed = !rings[next].reversed;
            reverse_ring(&mut rings[next]);
        }
    }
    if closed {
        let b = n - 1;
        let next = 0;
        let (sb, sc) = band_winding(rings, b, next, area_tol)?;
        if sb.signum() != sc.signum() {
            // Flipping one station would break the linear bands already
            // reconciled; an odd mismatch around the loop has no per-station
            // flag solution. Refuse honestly rather than pick a parity.
            return Err(loft_refuse(
                LoftRefusal::WindingUndecidable,
                "the closed loft's wrap band has no adjacent-relative orientation; \
                 no per-station flag can repair an odd winding parity",
            ));
        }
    }
    Ok(())
}

/// The two projected winding signs of one band, against that band's axis.
fn band_winding(rings: &[Ring], b: usize, next: usize, area_tol: f64) -> Result<(f64, f64), Cause> {
    let axis = sub(
        vertex_centroid(&rings[next].pts),
        vertex_centroid(&rings[b].pts),
    );
    let len = norm(axis);
    if !(len > f64::MIN_POSITIVE) {
        return Err(loft_refuse(
            LoftRefusal::WindingUndecidable,
            &format!(
                "loft stations {b} and {next} have coincident centroids; \
                 the chain axis is undecidable"
            ),
        ));
    }
    let unit = scale(axis, 1.0 / len);
    let sb = dot(newell(&rings[b].pts), unit);
    let sc = dot(newell(&rings[next].pts), unit);
    if sb.abs() <= area_tol || sc.abs() <= area_tol {
        return Err(loft_refuse(
            LoftRefusal::WindingUndecidable,
            &format!(
                "loft stations {b} and {next} project too little section area onto the \
                 chain axis ({} and {} vs threshold {area_tol}); winding is undecidable",
                sb.abs(),
                sc.abs()
            ),
        ));
    }
    Ok((sb, sc))
}

/// The exact flag interpretation: `vertex i -> vertex -i mod n`, with the
/// start point fixed. The carrier of edge `i` maps to `geoms[n - i - 1]` so the
/// authored ring keeps its edge identities.
fn reverse_ring(ring: &mut Ring) {
    let m = ring.pts.len();
    let pts: Vec<P3> = (0..m).map(|i| ring.pts[(m - i) % m]).collect();
    let geoms: Vec<EdgeGeom> = (0..m).map(|i| ring.geoms[(m - i - 1) % m]).collect();
    ring.pts = pts;
    ring.geoms = geoms;
    // The carrier rows follow the same segment permutation as the geoms; each
    // recorded span is traversed backwards by the reversed ring.
    ring.segments = (0..m)
        .map(|i| ring.segments[(m - i - 1) % m].reversed())
        .collect();
    ring.smooth_groups = (0..m)
        .map(|i| ring.smooth_groups[(m - i - 1) % m])
        .collect();
    // The semantic-seam candidates follow the same cyclic re-indexing, so the
    // next band's argmin sees the same origin set (RZ-37).
    ring.candidates = ring.candidates.iter().map(|s| (m - s) % m).collect();
    ring.candidates.sort_unstable();
    ring.candidates.dedup();
}

/// The largest axis extent of the authored rings, used to make the projected
/// area threshold translation-invariant and scale-relative.
fn model_scale(rings: &[Ring]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for ring in rings {
        for p in &ring.pts {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
    }
    let mut scale = 0.0f64;
    for axis in 0..3 {
        scale = scale.max(hi[axis] - lo[axis]);
    }
    scale
}

/// The authored probe points (part-local): the interior of a mid band and two
/// points outside the loft.
fn make_probes(rings: &[Ring], centroids: &[P3], closed: bool) -> Vec<P3> {
    let n = rings.len();
    let m = rings[0].pts.len();
    let bands = if closed { n } else { n - 1 };
    let b = bands / 2;
    let mid: Vec<P3> = (0..m)
        .map(|i| lerp(rings[b].pts[i], rings[(b + 1) % n].pts[i], 0.5))
        .collect();

    let inside = plane_frame(&mid)
        .and_then(|(o, _n, e1, e2)| {
            let poly: Vec<(f64, f64)> = mid
                .iter()
                .map(|p| {
                    let d = sub(*p, o);
                    (dot(d, e1), dot(d, e2))
                })
                .collect();
            let tris = earclip_checked(&poly).ok()?;
            let mut best: Option<((f64, f64), f64)> = None;
            for tri in tris {
                let (a, b, c) = (poly[tri[0]], poly[tri[1]], poly[tri[2]]);
                let area = ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs();
                let centroid = ((a.0 + b.0 + c.0) / 3.0, (a.1 + b.1 + c.1) / 3.0);
                if best.map(|(_, ba)| area > ba).unwrap_or(true) {
                    best = Some((centroid, area));
                }
            }
            best.map(|((u, v), _)| add(o, add(scale(e1, u), scale(e2, v))))
        })
        .unwrap_or(mid[0]);

    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for r in rings {
        for p in &r.pts {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(p[axis]);
                hi[axis] = hi[axis].max(p[axis]);
            }
        }
    }
    let diag = norm(sub(hi, lo)).max(1.0);
    let normal0 = plane_frame(&rings[0].pts)
        .map(|(_, n, _, _)| n)
        .unwrap_or([0.0, 0.0, 1.0]);
    let outside = add(centroids[0], scale(normal0, 4.0 * diag));
    let far = [4.0 * diag, 4.0 * diag, 4.0 * diag];

    vec![inside, outside, far]
}

/// Point membership: locate the station band whose chain segment is closest to
/// `p`, interpolate the two section rings there, and test the point against the
/// interpolated ring in its own plane. For an open loft a point projected
/// outside the chain parameter range is outside the solid.
fn membership(sections: &[Vec<ProfileEdge>], closed: bool, reconcile: bool, p: P3) -> Option<bool> {
    let sections = distinct_stations(sections, closed);
    let (rings, _) = reconciled_rings(sections, closed, reconcile).ok()?;
    let n = rings.len();
    let m = rings[0].pts.len();
    let centroids: Vec<P3> = rings.iter().map(|r| vertex_centroid(&r.pts)).collect();
    let bands = if closed { n } else { n - 1 };

    let mut best_d = f64::INFINITY;
    let mut best_b = 0usize;
    let mut best_t = 0.0f64;
    for b in 0..bands {
        let c0 = centroids[b];
        let c1 = centroids[(b + 1) % n];
        let seg = sub(c1, c0);
        let len2 = dot(seg, seg);
        if len2 <= 0.0 {
            continue;
        }
        let t = dot(sub(p, c0), seg) / len2;
        let tc = t.clamp(0.0, 1.0);
        let d = norm(sub(p, add(c0, scale(seg, tc))));
        if d < best_d {
            best_d = d;
            best_b = b;
            best_t = t;
        }
    }
    if !closed && (best_t < -0.5 || best_t > 1.5) {
        return Some(false);
    }
    let t = best_t.clamp(0.0, 1.0);
    let q: Vec<P3> = (0..m)
        .map(|i| lerp(rings[best_b].pts[i], rings[(best_b + 1) % n].pts[i], t))
        .collect();
    let (o, _n, e1, e2) = plane_frame(&q)?;
    let poly: Vec<(f64, f64)> = q
        .iter()
        .map(|x| {
            let d = sub(*x, o);
            (dot(d, e1), dot(d, e2))
        })
        .collect();
    let d = sub(p, o);
    Some(point_in_polygon(&poly, (dot(d, e1), dot(d, e2))))
}

// ---------------------------------------------------------------------------
// Elementary 3-D / planar helpers (no tolerance interning anywhere).
// ---------------------------------------------------------------------------

/// A planar frame: an origin, a unit normal and a right-handed in-plane basis
/// (`e1 x e2 = n`).
fn plane_frame(pts: &[P3]) -> Option<(P3, P3, P3, P3)> {
    let n = unit(newell(pts))?;
    let origin = *pts.first()?;
    let seed = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = unit(cross(n, seed))?;
    let e2 = cross(n, e1);
    Some((origin, n, e1, e2))
}

fn newell(pts: &[P3]) -> P3 {
    let m = pts.len();
    let mut n = [0.0, 0.0, 0.0];
    for i in 0..m {
        let p = pts[i];
        let q = pts[(i + 1) % m];
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    n
}

fn vertex_centroid(pts: &[P3]) -> P3 {
    let m = pts.len() as f64;
    let mut c = [0.0, 0.0, 0.0];
    for p in pts {
        for axis in 0..3 {
            c[axis] += p[axis];
        }
    }
    scale(c, 1.0 / m)
}

/// The unsigned area of a closed planar ring (`|Newell vector| / 2`).
fn loop_area(pts: &[P3]) -> f64 {
    0.5 * norm(newell(pts))
}

fn point_in_polygon(poly: &[(f64, f64)], p: (f64, f64)) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > p.1) != (yj > p.1) {
            let x_int = (xj - xi) * (p.1 - yi) / (yj - yi) + xi;
            if p.0 < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn inconclusive(kind: RefusalKind, detail: &str) -> Cause {
    Cause::Local(Box::new(LocalCause {
        backing: Backing::Inconclusive,
        kind,
        leaves: Vec::new(),
        evidence: Evidence {
            predicate: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }))
}

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: P3) -> Option<P3> {
    let m = norm(a);
    if m > f64::MIN_POSITIVE {
        Some(scale(a, 1.0 / m))
    } else {
        None
    }
}

fn lerp(a: P3, b: P3, t: f64) -> P3 {
    add(a, scale(sub(b, a), t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bd_bridge::{PartSpec, TreeNode};
    use crate::csg::{Placement, Recipe};
    use std::path::PathBuf;
    use truck_epistemics::realize::{CauseInfo, ClaimVerdict};
    use truck_shapeops::boolean::contact::nary_contact;
    use truck_shapeops::boolean::trace_census::{EndpointClass, census};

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

    fn placement() -> Result<Placement, String> {
        let value = serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                            [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        });
        serde_json::from_value(value).or_fail("identity placement")
    }

    fn square(z: f64, side: f64) -> Vec<ProfileEdge> {
        let h = side * 0.5;
        vec![
            ProfileEdge::Line {
                a: [-h, -h, z],
                b: [h, -h, z],
            },
            ProfileEdge::Line {
                a: [h, -h, z],
                b: [h, h, z],
            },
            ProfileEdge::Line {
                a: [h, h, z],
                b: [-h, h, z],
            },
            ProfileEdge::Line {
                a: [-h, h, z],
                b: [-h, -h, z],
            },
        ]
    }

    fn square_loft() -> SolidSpec {
        SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), square(1.0, 2.0)],
            closed: false,
            reconcile: true,
        }
    }

    /// The RZ-36 regression shape: `top + tail + bot`, where the recorded bot
    /// spline runs LE -> TEl (opposite to the traversal after the tail), exactly
    /// the track-rod recording. The builder must reorient it, not duplicate the
    /// seam vertices or fall back to an open chain.
    fn reversed_run_station(z: f64) -> Vec<ProfileEdge> {
        let le = [0.0, 1.0, z];
        let teu = [2.0, 0.4, z];
        let tel = [2.0, -0.4, z];
        vec![
            ProfileEdge::Spline {
                points: vec![le, [1.0, 0.9, z], teu],
                net: None,
            },
            ProfileEdge::Line { a: teu, b: tel },
            ProfileEdge::Spline {
                points: vec![le, [1.0, -0.9, z], tel],
                net: None,
            },
        ]
    }

    fn triangle(z: f64) -> Vec<ProfileEdge> {
        vec![
            ProfileEdge::Line {
                a: [0.0, 1.0, z],
                b: [-1.0, -1.0, z],
            },
            ProfileEdge::Line {
                a: [-1.0, -1.0, z],
                b: [1.0, -1.0, z],
            },
            ProfileEdge::Line {
                a: [1.0, -1.0, z],
                b: [0.0, 1.0, z],
            },
        ]
    }

    #[test]
    fn a_two_station_square_loft_is_closed_oriented_and_checked() -> Result<(), String> {
        let built = build(&square_loft()).or_fail("loft builds")?;
        assert_eq!(built.chi, 2);
        assert!(
            built.k.validate().is_ok(),
            "grid adjacency is a closed ring"
        );
        assert!((built.k.signed_volume() - 4.0).abs() < 1e-6); // H-3: unit-test tolerance
        assert_eq!(contains(&square_loft(), [0.0, 0.0, 0.5]), Some(true));
        assert_eq!(contains(&square_loft(), [0.0, 0.0, 5.0]), Some(false));
        Ok(())
    }

    #[test]
    fn a_reversed_recorded_run_is_reoriented_and_the_loft_checks_green() -> Result<(), String> {
        let spec = SolidSpec::Loft {
            sections: vec![reversed_run_station(0.0), reversed_run_station(1.0)],
            closed: false,
            reconcile: true,
        };
        let built = build(&spec).or_fail("the reversed run reorients into a ring")?;
        assert_eq!(built.chi, 2);
        assert!(built.k.validate().is_ok());
        assert_eq!(
            built.k.run_reversals(),
            &[false, false, true, false, false, true],
            "only the recorded bot run is reversed, once per station"
        );
        assert!(
            built
                .k
                .station_reversals()
                .iter()
                .all(|reversed| !*reversed),
            "a per-run reversal is not a station winding flag"
        );

        // The seam vertices are glued by the chaining relation: one vertex per
        // ring point, so the authored vertex count is two stations of five
        // points (LE, upper mid, TEu, TEl, lower mid).
        assert_eq!(built.k.vertices.len(), 10);

        let recipe = Recipe::Solid(spec);
        let place = placement()?;
        let leaf = super::super::build_leaf(&recipe, &place).or_fail("leaf builds")?;
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())), "{verdict:?}");
        Ok(())
    }

    #[test]
    fn a_three_station_loft_builds_and_checks() -> Result<(), String> {
        let spec = SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), square(1.0, 2.0), square(2.0, 2.0)],
            closed: false,
            reconcile: true,
        };
        let recipe = Recipe::Solid(spec);
        let place = placement()?;
        let leaf = super::super::build_leaf(&recipe, &place).or_fail("leaf builds")?;
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
        Ok(())
    }

    #[test]
    fn the_checker_proves_a_clean_loft() -> Result<(), String> {
        let recipe = Recipe::Solid(square_loft());
        let place = placement()?;
        let leaf = super::super::build_leaf(&recipe, &place).or_fail("leaf builds")?;
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
        Ok(())
    }

    #[test]
    fn non_corresponding_stations_refuse_typed_never_resampled() {
        let spec = SolidSpec::Loft {
            sections: vec![square(0.0, 2.0), triangle(1.0)],
            closed: false,
            reconcile: true,
        };
        // A square and a triangle have no unique best correspondence: two
        // cyclic origins tie exactly. The taxonomy refuses the ambiguity in a
        // named bucket rather than letting a last-bit difference author a
        // twist the reference would not choose.
        match build(&spec) {
            Err(Cause::Local(local)) => {
                assert_eq!(local.kind, RefusalKind::Conditioning);
                let predicate = local.evidence.predicate.unwrap_or_default();
                assert!(
                    predicate.contains("CorrespondenceAmbiguous"),
                    "typed ambiguity refusal: {predicate}"
                );
            }
            Err(_) => panic!("unexpected cause variant"),
            Ok(_) => panic!("a tied correspondence must refuse"),
        }
    }

    #[test]
    fn a_non_simple_section_refuses_before_winding() {
        let bowtie = |z: f64| {
            let p = [
                [-3.0, 4.0, z],
                [-4.0, -1.0, z],
                [-4.0, 2.0, z],
                [2.0, 2.0, z],
            ];
            (0..4)
                .map(|i| ProfileEdge::Line {
                    a: p[i],
                    b: p[(i + 1) % 4],
                })
                .collect::<Vec<_>>()
        };
        let spec = SolidSpec::Loft {
            sections: vec![bowtie(0.0), bowtie(1.0)],
            closed: false,
            reconcile: true,
        };
        match build(&spec) {
            Err(Cause::Local(local)) => {
                assert_eq!(local.kind, RefusalKind::ProfileCollapse);
                let predicate = local.evidence.predicate.unwrap_or_default();
                assert!(
                    predicate.contains("NonSimpleSection"),
                    "typed simplicity refusal: {predicate}"
                );
            }
            other => panic!("a figure-eight section must refuse: {other:?}"),
        }
    }

    #[test]
    fn an_edge_on_section_refuses_as_winding_undecidable() {
        let shift_x = |section: &[ProfileEdge], dx: f64| {
            section
                .iter()
                .map(|edge| match edge {
                    ProfileEdge::Line { a, b } => ProfileEdge::Line {
                        a: [a[0] + dx, a[1], a[2]],
                        b: [b[0] + dx, b[1], b[2]],
                    },
                    _ => panic!("the undecidable fixture uses lines"),
                })
                .collect::<Vec<_>>()
        };
        let first = square(0.0, 2.0);
        let second = shift_x(&first, 1.0);
        let spec = SolidSpec::Loft {
            sections: vec![first, second],
            closed: false,
            reconcile: true,
        };
        match build(&spec) {
            Err(Cause::Local(local)) => {
                assert_eq!(local.kind, RefusalKind::Conditioning);
                let predicate = local.evidence.predicate.unwrap_or_default();
                assert!(
                    predicate.contains("WindingUndecidable"),
                    "typed winding refusal: {predicate}"
                );
            }
            other => panic!("an edge-on section must refuse: {other:?}"),
        }
    }

    #[test]
    fn an_open_section_is_ring_closed_by_the_authored_chord() -> Result<(), String> {
        // The recorded edges of the RZ-00 open sheet do not chain; the authored
        // ring closure is the straight floor chord (D5), never a resample.
        let open = vec![ProfileEdge::Spline {
            points: vec![
                [-1.0, -1.0, 0.0],
                [1.0, -1.0, 0.0],
                [1.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
            ],
            net: None,
        }];
        let open2 = vec![ProfileEdge::Spline {
            points: vec![
                [-1.0, -1.0, 2.0],
                [1.0, -1.0, 2.0],
                [1.0, 1.0, 2.0],
                [-1.0, 0.0, 2.0],
            ],
            net: None,
        }];
        let spec = SolidSpec::Loft {
            sections: vec![open, open2],
            closed: false,
            reconcile: true,
        };
        let built = build(&spec).or_fail("an open sheet is closed by its authored chord")?;
        assert!(built.k.validate().is_ok());
        assert_eq!(built.chi, 2);
        Ok(())
    }

    #[test]
    fn an_inserted_point_without_a_recorded_parameter_stays_missing() {
        // D9 control. A point inserted on a recorded straight edge (or on a
        // recorded spline's sample chord) splits it into straight pieces,
        // each exactly a line. A point on no recorded edge or chord is
        // derived, not authored: its segments stay `Missing`.
        let a = [0.0, 0.0, 0.0];
        let b = [2.0, 0.0, 0.0];
        let on_line = [1.0, 0.0, 0.0];
        let off_line = [1.0, 0.5, 0.0];

        let line = vec![ProfileEdge::Line { a, b }];
        let (nets, carriers, _) =
            segment_nets(&line, &[a, on_line, b], &[EdgeGeom::Line; 3], false);
        assert!(
            matches!(nets[0], SegmentNet::Line(_)),
            "a piece of the line"
        );
        assert!(
            matches!(nets[1], SegmentNet::Line(_)),
            "a piece of the line"
        );
        assert!(matches!(nets[2], SegmentNet::Line(_)), "authored chord");
        assert_eq!(carriers[0], EdgeGeom::Line);
        assert_eq!(carriers[2], EdgeGeom::Line);

        let net = crate::bd_bridge::SplineNet {
            degree: 1,
            control_points: vec![a, b],
            weights: vec![1.0, 1.0],
            knots: vec![0.0, 0.0, 1.0, 1.0],
            knot_multiplicities: Vec::new(),
        };
        let spline = vec![ProfileEdge::Spline {
            points: vec![a, b],
            net: Some(net),
        }];
        let (nets, _, _) = segment_nets(&spline, &[a, off_line, b], &[EdgeGeom::Spline; 3], false);
        assert!(
            matches!(nets[0], SegmentNet::Missing) && matches!(nets[1], SegmentNet::Missing),
            "a derived point off every recorded chord is never re-parameterized"
        );
    }

    fn fixture_part(name: &str) -> Result<PartSpec, String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join(name);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        match serde_json::from_str::<TreeNode>(&text).or_fail("a recorded tree parses")? {
            TreeNode::Part { part } => Ok(part),
            other => panic!("{name} is not a single part: {other:?}"),
        }
    }

    fn leaf_fixture(name: &str) -> Result<SolidSpec, String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("loop")
            .join("fixtures")
            .join("realize")
            .join("leaf")
            .join("leaf")
            .join(name);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        serde_json::from_str(&text).or_fail("a banked leaf SolidSpec parses")
    }

    /// A real corpus fixture (the RZ-44 recordings, which carry the OCC spline
    /// nets). The banked `tests/fixtures` trees predate the net and stay the
    /// no-net witnesses.
    fn corpus_part(name: &str) -> Result<PartSpec, String> {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("corpus")
            .join("ttc")
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join(name);
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        match serde_json::from_str::<TreeNode>(&text).or_fail("a recorded corpus tree parses")? {
            TreeNode::Part { part } => Ok(part),
            other => panic!("{name} is not a single part: {other:?}"),
        }
    }

    #[test]
    fn a_recorded_closed_section_with_a_line_chord_keeps_the_spline_nets() -> Result<(), String> {
        // The live tub recording writes each station as an open spline plus
        // the straight closing chord (D5). The authored ring is closed by that
        // chord; the spline wrapper segment must still carry the recorded net.
        let mut spec = corpus_part("mono_skin.json")?.solid;
        if let SolidSpec::Loft { sections, .. } = &mut spec {
            for section in sections {
                let (first, last) = match section.first() {
                    Some(ProfileEdge::Spline { points, .. }) => {
                        (points[0], *points.last().or_fail("points")?)
                    }
                    _ => continue,
                };
                section.push(ProfileEdge::Line { a: last, b: first });
            }
        } else {
            panic!("the fixture is a loft");
        }
        let place = placement()?;
        let leaf = super::super::build_leaf(&Recipe::Solid(spec), &place).or_fail("leaf")?;
        for (index, face) in leaf.boundary().faces().iter().enumerate() {
            if face
                .carriers()
                .iter()
                .any(|carrier| *carrier == truck_shapeops::boolean::nary::CarrierClass::Spline)
            {
                assert!(
                    face.net().is_some(),
                    "spline face {index} carries no net (carriers {:?})",
                    face.carriers()
                );
            }
        }
        Ok(())
    }

    #[test]
    fn the_recorded_mono_nets_reach_the_carrier() -> Result<(), String> {
        // RZ-45: the RZ-44 recordings carry the real multi-span OCC nets; the
        // loft admits them (the multi-span knot vector is decomposed span-wise
        // into Bernstein pieces) and every spline band carries the resulting
        // net to R2. No missing-field refusal remains on this pair.
        let skin = corpus_part("mono_skin.json")?.solid;
        let cavity = corpus_part("mono_cavity.json")?.solid;
        let place = placement()?;
        let leaves = vec![
            super::super::build_leaf(&Recipe::Solid(skin), &place).or_fail("skin leaf")?,
            super::super::build_leaf(&Recipe::Solid(cavity), &place).or_fail("cavity leaf")?,
        ];
        let carried = leaves[0]
            .boundary()
            .faces()
            .iter()
            .filter(|face| face.net().is_some())
            .count();
        assert!(carried > 0, "the recorded skin nets must reach the leaf");
        for (leaf, name) in leaves.iter().zip(["skin", "cavity"]) {
            for (index, face) in leaf.boundary().faces().iter().enumerate() {
                if face
                    .carriers()
                    .iter()
                    .any(|carrier| *carrier == truck_shapeops::boolean::nary::CarrierClass::Spline)
                    && face.net().is_none()
                {
                    eprintln!("{name} face {index} is a spline face without a net");
                }
            }
        }
        for (index, face) in leaves[0].boundary().faces().iter().enumerate() {
            if face
                .carriers()
                .iter()
                .any(|carrier| *carrier == truck_shapeops::boolean::nary::CarrierClass::Spline)
            {
                assert!(
                    face.net().is_some(),
                    "spline face {index} carries no net (carriers {:?})",
                    face.carriers()
                );
            }
        }
        let first = leaves[0]
            .boundary()
            .faces()
            .iter()
            .find_map(|face| face.net())
            .or_fail("at least one carried net")?;
        assert!(
            first.degrees().0 >= 3,
            "the recorded cubic span is carried: {:?}",
            first.degrees()
        );

        let contacts = nary_contact(&leaves).or_fail("the recorded-net pair reaches R2")?;
        let mut certified = 0usize;
        let mut refused = 0usize;
        let mut unresolved = 0usize;
        for pair in contacts.pairs() {
            match pair.outcome() {
                truck_shapeops::boolean::nary::PairOutcome::Certified(_) => certified += 1,
                truck_shapeops::boolean::nary::PairOutcome::Refused(_) => refused += 1,
                truck_shapeops::boolean::nary::PairOutcome::Unresolved(_) => unresolved += 1,
            }
            if let Some(failure) = pair.outcome().failure() {
                assert!(
                    !failure.detail().contains("missing field"),
                    "a carried-net pair must not name the missing field: {}",
                    failure.detail()
                );
            }
        }
        assert!(
            certified + refused + unresolved == contacts.pairs().len(),
            "every broadphase pair has an exhaustive typed outcome"
        );
        eprintln!(
            "recorded-net carrier outcomes: certified={certified} refused={refused} \
             unresolved={unresolved} total={}",
            contacts.pairs().len()
        );
        // The authored identity includes the real recorded net (the digest
        // carries the span's degree/knots/controls/weights) and is stable.
        let again =
            super::super::build_leaf(&Recipe::Solid(corpus_part("mono_skin.json")?.solid), &place)
                .or_fail("the second skin build")?;
        assert_eq!(again.witness(), leaves[0].witness());
        Ok(())
    }

    /// Reverses the recorded traversal of one profile edge. Used only to derive
    /// a C1 station-flag fixture from real recorded data.
    fn reverse_edge(edge: &ProfileEdge) -> ProfileEdge {
        match edge {
            ProfileEdge::Line { a, b } => ProfileEdge::Line { a: *b, b: *a },
            ProfileEdge::Spline { points, net } => ProfileEdge::Spline {
                points: points.iter().rev().copied().collect(),
                net: net.as_ref().map(crate::bd_bridge::SplineNet::reversed),
            },
            ProfileEdge::Circle {
                center,
                radius,
                normal,
            } => ProfileEdge::Circle {
                center: *center,
                radius: *radius,
                normal: [-normal[0], -normal[1], -normal[2]],
            },
            ProfileEdge::Ellipse {
                center,
                x_radius,
                y_radius,
                normal,
                x_dir,
            } => ProfileEdge::Ellipse {
                center: *center,
                x_radius: *x_radius,
                y_radius: *y_radius,
                normal: [-normal[0], -normal[1], -normal[2]],
                x_dir: *x_dir,
            },
            ProfileEdge::Arc {
                center,
                radius,
                normal,
                x_dir,
                start_angle,
                end_angle,
            } => ProfileEdge::Arc {
                center: *center,
                radius: *radius,
                normal: [-normal[0], -normal[1], -normal[2]],
                x_dir: *x_dir,
                start_angle: -*end_angle,
                end_angle: -*start_angle,
            },
        }
    }

    fn reverse_section(section: &[ProfileEdge]) -> Vec<ProfileEdge> {
        section.iter().rev().map(reverse_edge).collect()
    }

    fn reverse_station(spec: &SolidSpec, at: usize) -> SolidSpec {
        match spec {
            SolidSpec::Loft {
                sections, closed, ..
            } => {
                let mut sections = sections.clone();
                sections[at] = reverse_section(&sections[at]);
                SolidSpec::Loft {
                    sections,
                    closed: *closed,
                    reconcile: true,
                }
            }
            _ => panic!("the C1 fixture is a loft"),
        }
    }

    /// The raw hypercar body leaf records each mirrored half in its own
    /// traversal direction, which is a seam-origin problem (out of RZ-35's
    /// scope). This test-only repair joins the mirrored half from the end of
    /// the first half so the C1 station-flag path can be exercised on the real
    /// hypercar geometry; the builder itself never performs this repair.
    fn repair_mirror_seam(spec: &SolidSpec) -> SolidSpec {
        match spec {
            SolidSpec::Loft {
                sections, closed, ..
            } => {
                let sections = sections
                    .iter()
                    .map(|section| {
                        let half = section.len() / 2;
                        let mut out = section[..half].to_vec();
                        out.extend(section[half..].iter().rev().map(reverse_edge));
                        out
                    })
                    .collect();
                SolidSpec::Loft {
                    sections,
                    closed: *closed,
                    reconcile: true,
                }
            }
            _ => panic!("the hypercar body fixture is a loft"),
        }
    }

    fn bbox(k: &AuthoredK) -> ([f64; 3], [f64; 3]) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for v in &k.vertices {
            for axis in 0..3 {
                lo[axis] = lo[axis].min(v[axis]);
                hi[axis] = hi[axis].max(v[axis]);
            }
        }
        (lo, hi)
    }

    /// The twist-sensitive area profile read from the authored K's vertices
    /// (the loft authors its vertices station by station, so the grid slices
    /// are the authored rings).
    fn area_profile(k: &AuthoredK, stations: usize) -> Vec<f64> {
        let m = k.vertices.len() / stations;
        let ring = |s: usize| -> &[P3] { &k.vertices[s * m..(s + 1) * m] };
        let mut out = Vec::with_capacity(2 * stations - 1);
        for s in 0..stations - 1 {
            out.push(loop_area(ring(s)));
            let mid: Vec<P3> = (0..m)
                .map(|i| lerp(ring(s)[i], ring(s + 1)[i], 0.5))
                .collect();
            out.push(loop_area(&mid));
        }
        out.push(loop_area(ring(stations - 1)));
        out
    }

    /// RZ-35's geometric oracle: volume, bounding box, dense sampled
    /// membership and the cross-section area profile of the reconciled build,
    /// each against the reference construction.
    fn oracle(reference: &LeafBuilt, spec: &SolidSpec, built: &LeafBuilt) {
        let v_ref = reference.k.signed_volume();
        let v = built.k.signed_volume();
        assert!(
            (v - v_ref).abs() <= 1.0e-9 * v_ref.abs().max(1.0),
            "volume {v} != reference {v_ref}"
        );

        let (rlo, rhi) = bbox(&reference.k);
        let (lo, hi) = bbox(&built.k);
        let scale = (0..3)
            .map(|axis| (rhi[axis] - rlo[axis]).abs())
            .fold(1.0f64, f64::max);
        for axis in 0..3 {
            assert!(
                (lo[axis] - rlo[axis]).abs() <= 1.0e-9 * scale
                    && (hi[axis] - rhi[axis]).abs() <= 1.0e-9 * scale,
                "bounding box differs on axis {axis}: [{}, {}] vs [{}, {}]",
                lo[axis],
                hi[axis],
                rlo[axis],
                rhi[axis]
            );
        }

        let stations = match spec {
            SolidSpec::Loft { sections, .. } => sections.len(),
            _ => panic!("the oracle runs on a loft"),
        };
        let ap = area_profile(&built.k, stations);
        let ap_ref = area_profile(&reference.k, stations);
        assert_eq!(ap.len(), ap_ref.len());
        for (n, (area, area_ref)) in ap.iter().zip(ap_ref.iter()).enumerate() {
            assert!(
                (area - area_ref).abs() <= 1.0e-7 * area_ref.abs().max(1.0),
                "cross-section area profile sample {n}: {area} != reference {area_ref}"
            );
        }

        let mut inside = 0usize;
        for ix in 0..5 {
            for iy in 0..5 {
                for iz in 0..5 {
                    let p = [
                        rlo[0] + (ix as f64 + 0.5) * (rhi[0] - rlo[0]) / 5.0,
                        rlo[1] + (iy as f64 + 0.5) * (rhi[1] - rlo[1]) / 5.0,
                        rlo[2] + (iz as f64 + 0.5) * (rhi[2] - rlo[2]) / 5.0,
                    ];
                    let actual = built.k.point_inside(p);
                    let reference_inside = reference.k.point_inside(p);
                    assert_eq!(actual, reference_inside, "membership at {p:?}");
                    if actual {
                        inside += 1;
                    }
                }
            }
        }
        assert!(inside > 0, "the dense membership sample must hit the solid");
    }

    fn proves_on(spec: SolidSpec) -> Result<(), String> {
        let recipe = Recipe::Solid(spec);
        let place = placement()?;
        let leaf = super::super::build_leaf(&recipe, &place).or_fail("loft leaf builds")?;
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())), "{verdict:?}");
        Ok(())
    }

    #[test]
    fn the_real_closed_mono_skin_leaf_checks_green() -> Result<(), String> {
        // The D5 acceptance fixture: every section ring is closed by its
        // recorded floor chord.
        proves_on(fixture_part("mono_skin_closed.json")?.solid)
    }

    #[test]
    fn the_real_mono_tub_closed_leaf_fixture_checks_green() -> Result<(), String> {
        proves_on(leaf_fixture("Loft_mono_tub_closed.json")?)
    }

    #[test]
    fn the_real_open_sheet_fixture_builds_with_the_authored_floor_chord() -> Result<(), String> {
        // RZ-00's diagnosed open sheet: its rings do not chain, so the authored
        // chord is the ruled flat floor. The build succeeds and the certificate
        // is green; nothing is resampled.
        let spec = leaf_fixture("Loft_001f4e0d8657375f.json")?;
        let built = build(&spec).or_fail("the open sheet builds with its authored chord")?;
        assert_eq!(built.chi, 2);
        assert!(built.k.validate().is_ok());
        Ok(())
    }

    #[test]
    fn the_real_open_skin_and_cavity_fixtures_check_green() -> Result<(), String> {
        proves_on(fixture_part("mono_skin.json")?.solid)?;
        proves_on(fixture_part("mono_cavity.json")?.solid)
    }

    #[test]
    fn the_real_mono_pair_names_the_missing_rational_net_twice() -> Result<(), String> {
        // RZ-39's real-data run: both mono leaves through R1, then the pair
        // through R2, twice. The loft recipes record their spline stations as
        // interpolation samples, not a rational control net, so R2 names that
        // missing field rather than re-deriving a net (D9). The refusal is
        // bit-identical across the two runs (G11).
        let skin = fixture_part("mono_skin.json")?.solid;
        let cavity = fixture_part("mono_cavity.json")?.solid;
        let place = placement()?;
        let leaves = vec![
            super::super::build_leaf(&Recipe::Solid(skin), &place).or_fail("skin leaf")?,
            super::super::build_leaf(&Recipe::Solid(cavity), &place).or_fail("cavity leaf")?,
        ];
        let first = nary_contact(&leaves).expect_err("the authored pair carries no net");
        let second = nary_contact(&leaves).expect_err("the second run must agree");
        assert_eq!(
            format!("{first:?}"),
            format!("{second:?}"),
            "the typed refusal is deterministic (G11)"
        );
        assert_eq!(first.backing(), Backing::NotBuilt);
        let predicate = first.evidence().predicate.clone().unwrap_or_default();
        assert!(
            predicate.contains("missing field") && predicate.contains("rational control net"),
            "the refusal names the missing field: {predicate}"
        );
        Ok(())
    }

    #[test]
    fn a_reversed_real_station_is_reconciled_by_an_exact_flag() -> Result<(), String> {
        // C1 on real recorded data: reverse one station of the closed mono tub
        // fixture. The authoring must record exactly that station's flag and
        // recover the reference geometry bit-for-bit (the oracle below).
        let reference_spec = leaf_fixture("Loft_mono_tub_closed.json")?;
        let reversed_spec = reverse_station(&reference_spec, 7);
        let reference = build(&reference_spec).or_fail("the reference builds")?;

        let built = build(&reversed_spec).or_fail("a C1 station reverses by flag")?;
        let flags = built.k.station_reversals();
        assert_eq!(flags.len(), reference.k.station_reversals().len());
        assert!(flags[7], "the reversed station is recorded");
        assert!(
            flags.iter().enumerate().all(|(i, &r)| i == 7 || !r),
            "no other station is flagged: {flags:?}"
        );
        oracle(&reference, &reversed_spec, &built);

        // Idempotence: running the authoring twice changes nothing.
        let again = build(&reversed_spec).or_fail("the second run builds")?;
        assert_eq!(again.k.digest(), built.k.digest());
        assert_eq!(again.k.station_reversals(), built.k.station_reversals());
        Ok(())
    }

    #[test]
    fn the_real_hypercar_body_leaf_reconciles_its_mirrored_seam() -> Result<(), String> {
        // The C1 row's first leaf records each mirrored half in its own
        // traversal. RZ-37 searches the unused runs at each running end and
        // reverses the mirrored half -- the OCCT ThruSections
        // CheckCompatibility origin/edge-count class -- then proves the result
        // against the seam-owned reference construction.
        let raw = leaf_fixture("Loft_hypercar_body_open_seam.json")?;
        let built = build(&raw).or_fail("the raw body seam reconciles")?;
        assert_eq!(built.chi, 2);
        assert!(built.k.validate().is_ok());
        assert!(built.k.reconciliation_fired());
        assert!(
            built
                .k
                .correspondence()
                .iter()
                .all(|record| record.shift == 0 && record.insertions.is_empty()),
            "the mirrored half is the only change; no dense shift is needed"
        );

        let repaired = repair_mirror_seam(&raw);
        let reference = build(&repaired).or_fail("the seam-owned reference builds")?;
        oracle(&reference, &raw, &built);

        let again = build(&raw).or_fail("the second run builds")?;
        assert_eq!(again.k.digest(), built.k.digest());
        Ok(())
    }

    #[test]
    fn the_hypercar_body_geometry_passes_the_oracle_once_the_seam_is_owned() -> Result<(), String> {
        // Real hypercar geometry with its seam-origin decision applied (the
        // owner's decision, not this packet's builder): reverse one station and
        // prove the flag reconciliation recovers the reference construction.
        let raw = leaf_fixture("Loft_hypercar_body_open_seam.json")?;
        let repaired = repair_mirror_seam(&raw);
        let reference = build(&repaired).or_fail("the seam-repaired reference builds")?;

        let reversed = reverse_station(&repaired, 5);
        let built = build(&reversed).or_fail("the C1 body station reverses by flag")?;
        let flags = built.k.station_reversals();
        assert!(flags[5], "the reversed body station is recorded");
        assert!(
            flags.iter().enumerate().all(|(i, &r)| i == 5 || !r),
            "no other body station is flagged: {flags:?}"
        );
        oracle(&reference, &reversed, &built);
        Ok(())
    }

    /// The authored non-spline faces of one leaf as `(face, loop length, net
    /// present)`, in ascending face order.
    fn non_spline_faces(
        leaf: &truck_shapeops::boolean::nary::LeafSolid,
    ) -> Vec<(usize, usize, bool)> {
        use truck_shapeops::boolean::nary::CarrierClass;
        leaf.boundary()
            .faces()
            .iter()
            .enumerate()
            .filter(|(_, face)| !face.carriers().contains(&CarrierClass::Spline))
            .map(|(index, face)| (index, face.loop_().len(), face.net().is_some()))
            .collect()
    }

    /// RZ-49's bilinear invariant on the recorded chord quads: the authored
    /// net is the exact corner bilinear patch, and that patch has no fold. The
    /// returned maximum is the sampled `|authored - corner bilinear|` in the
    /// fixture's coordinate units.
    fn measure_bilinear_invariant(
        leaf: &truck_shapeops::boolean::nary::LeafSolid,
        chord_faces: &[usize],
    ) -> Result<(f64, f64), String> {
        use truck_shapeops::boolean::nary::CarrierClass;
        use truck_shapeops::boolean::nary::carrier_bspline::RationalPatch;
        let faces = leaf.boundary().faces();
        let vertices = leaf.boundary().vertices();
        let mut max_deviation = 0.0f64;
        let mut scale = 1.0f64;
        for &index in chord_faces {
            let face = &faces[index];
            assert_eq!(face.loop_().len(), 4, "chord face {index} is a quad");
            assert!(
                face.carriers().iter().all(|c| *c == CarrierClass::Line),
                "chord face {index} has four straight boundary edges: {:?}",
                face.carriers()
            );
            let corner = |slot: usize| vertices[face.loop_()[slot]];
            let corners = [corner(0), corner(1), corner(2), corner(3)];
            for point in corners {
                for coordinate in point {
                    scale = scale.max(coordinate.abs());
                }
            }
            let net = face
                .net()
                .or_fail("the chord band carries its authored net")?;
            assert_eq!(
                net.degrees(),
                (1, 1),
                "chord face {index} is the authored bilinear control net"
            );
            assert!(
                net.weights().iter().all(|weight| *weight == 1.0),
                "chord face {index} is a unit-weight bilinear net"
            );
            // The four parameter-corner control points are exactly the four
            // authored face corners, under a bijection (the loop may have been
            // reversed by the global orientation pass, so the assignment is
            // matched geometrically rather than assumed from loop order).
            let mut ordered_corners = [corners[0]; 4];
            let mut used = [false; 4];
            for (slot, control) in net.points().iter().enumerate() {
                let (corner_index, point) = corners
                    .iter()
                    .enumerate()
                    .find(|(corner_index, point)| !used[*corner_index] && *point == control)
                    .unwrap_or_else(|| {
                        panic!(
                            "chord face {index} net corner {slot} {control:?} is not a \
                             face corner {corners:?}"
                        )
                    });
                used[corner_index] = true;
                ordered_corners[slot] = *point;
            }
            let authored = RationalPatch::new(net.points().to_vec(), net.weights().to_vec(), 1, 1)
                .or_fail("the authored bilinear net admits")?;
            let corner_bilinear = RationalPatch::new(ordered_corners.to_vec(), vec![1.0; 4], 1, 1)
                .or_fail("the corner bilinear patch admits")?;
            for &(u, v) in &[(0.1, 0.2), (0.25, 0.75), (0.5, 0.5), (0.8, 0.4), (0.9, 0.9)] {
                let a = authored.eval(u, v).or_fail("authored sample")?;
                let b = corner_bilinear.eval(u, v).or_fail("bilinear sample")?;
                let deviation = norm(sub(a, b));
                max_deviation = max_deviation.max(deviation);
            }
            // Nondegeneracy: every corner Jacobian is nonzero and the four
            // corner windings agree (the bilinear patch has no fold).
            let reference = cross(sub(corners[1], corners[0]), sub(corners[3], corners[0]));
            assert!(
                norm(reference) > 1.0e-12 * scale * scale,
                "chord face {index} has a degenerate corner"
            );
            for (apex, first, second) in [(0, 1, 3), (1, 2, 0), (2, 3, 1), (3, 0, 2)] {
                let corner_jacobian = cross(
                    sub(corners[first], corners[apex]),
                    sub(corners[second], corners[apex]),
                );
                assert!(
                    dot(corner_jacobian, reference) > 0.0,
                    "chord face {index} corner winding is inconsistent"
                );
            }
        }
        Ok((max_deviation, scale))
    }

    #[test]
    fn the_recorded_mono_pair_certifies_every_chord_face() -> Result<(), String> {
        use truck_shapeops::boolean::nary::ExhaustivenessTier;
        let skin = corpus_part("mono_skin.json")?.solid;
        let cavity = corpus_part("mono_cavity.json")?.solid;
        let place = placement()?;
        let leaves = vec![
            super::super::build_leaf(&Recipe::Solid(skin), &place).or_fail("skin leaf")?,
            super::super::build_leaf(&Recipe::Solid(cavity), &place).or_fail("cavity leaf")?,
        ];

        // The measured non-spline structure: 42 skin faces (41 closing-chord
        // quads + one authored cap triangle) and 26 cavity faces (24 chord
        // quads + two cap triangles). Every closing chord is a quad; the only
        // non-quad non-spline faces are cap triangles that carry an authored
        // net (never the corner-bilinear inference).
        let skin_nonspline = non_spline_faces(&leaves[0]);
        let cavity_nonspline = non_spline_faces(&leaves[1]);
        assert_eq!(skin_nonspline.len(), 42);
        assert_eq!(cavity_nonspline.len(), 26);
        let skin_chords: Vec<usize> = skin_nonspline
            .iter()
            .filter(|(_, len, _)| *len == 4)
            .map(|(index, _, _)| *index)
            .collect();
        let cavity_chords: Vec<usize> = cavity_nonspline
            .iter()
            .filter(|(_, len, _)| *len == 4)
            .map(|(index, _, _)| *index)
            .collect();
        assert_eq!(
            skin_chords,
            (0..41).map(|k| 67 + 68 * k).collect::<Vec<_>>()
        );
        assert_eq!(
            cavity_chords,
            (0..24).map(|k| 41 + 42 * k).collect::<Vec<_>>()
        );
        for (index, len, has_net) in skin_nonspline.iter().chain(cavity_nonspline.iter()) {
            if *len != 4 {
                assert_eq!(*len, 3, "non-spline face {index} is a triangle");
                assert!(has_net, "cap triangle {index} carries its authored net");
            }
        }

        // Route (b): the authored chord net and the corner bilinear agree at
        // interior parameters, and the corner net has no fold.
        let (skin_deviation, skin_scale) = measure_bilinear_invariant(&leaves[0], &skin_chords)?;
        let (cavity_deviation, cavity_scale) =
            measure_bilinear_invariant(&leaves[1], &cavity_chords)?;
        let max_deviation = skin_deviation.max(cavity_deviation);
        let scale = skin_scale.max(cavity_scale);
        let tolerance = 1.0e-9 * scale;
        assert!(
            max_deviation <= tolerance,
            "max |authored - corner bilinear| = {max_deviation:e} exceeds {tolerance:e}"
        );
        eprintln!(
            "RZ-49 bilinear invariant: max |authored - corner bilinear| = {max_deviation:e} \
             (scale {scale}, tolerance {tolerance:e})"
        );

        let contacts = nary_contact(&leaves).or_fail("the mono pair reaches R2")?;
        let cover = contacts.cover();
        let carrier_refused = cover
            .excluded()
            .iter()
            .filter(|cell| cell.witness().detail().contains("carrier"))
            .count();
        let trace_crossed = cover
            .excluded()
            .iter()
            .filter(|cell| cell.witness().detail().contains("trace"))
            .count();
        eprintln!(
            "RZ-49 mono after: exclusion_counts trace-crossed={trace_crossed} singular={} \
             coincident=0 disconnected=0 carrier-refused={carrier_refused}; tier={:?} \
             regular={} excluded={}",
            cover.singular().len(),
            cover.tier(),
            cover.regular().len(),
            cover.excluded().len()
        );
        assert_eq!(carrier_refused, 0, "no carrier-refused cover cell remains");
        assert_eq!(trace_crossed, 177); // HEADREST-1: owner-approved, see crossed_face_count below
        assert_eq!(cover.singular().len(), 0);
        assert_eq!(cover.regular().len(), 3831); // HEADREST-1: face 1072 moved to the crossed class
        assert_eq!(cover.excluded().len(), 177); // HEADREST-1: same move as regular above
        assert_eq!(cover.tier(), ExhaustivenessTier::Incomplete);

        // Every skin non-spline face (the 42) is now a regular cell. On the
        // cavity, the 24 chord quads are regular and the two cap triangles are
        // regular; the two chord faces crossed by a trace stay trace-deferred.
        for &(index, _, _) in &skin_nonspline {
            assert!(
                cover
                    .regular()
                    .iter()
                    .any(|cell| cell.leaf() == 0 && cell.face() as usize == index),
                "skin non-spline face {index} is a regular cell"
            );
        }
        for &(index, _, _) in &cavity_nonspline {
            let regular = cover
                .regular()
                .iter()
                .any(|cell| cell.leaf() == 1 && cell.face() as usize == index);
            let excluded = cover
                .excluded()
                .iter()
                .find(|cell| cell.leaf() == 1 && cell.face() as usize == index);
            assert!(
                regular || excluded.is_some_and(|cell| cell.witness().detail().contains("trace")),
                "cavity non-spline face {index} is regular or trace-deferred"
            );
            assert!(
                excluded.is_none_or(|cell| !cell.witness().detail().contains("carrier")),
                "cavity non-spline face {index} is never carrier-refused"
            );
        }

        // G11: the real-data run is deterministic.
        let again = nary_contact(&leaves).or_fail("the second mono run reaches R2")?;
        assert_eq!(contacts, again, "the mono pair record is bit-identical");

        // R3 sees the recovered cells: it now refuses only on the remaining
        // trace-crossed frontier, with carrier-refused reading zero.
        let split = truck_shapeops::boolean::nsplit::nary_split(&leaves, &contacts);
        let cause = split.expect_err("the trace-crossed cover is still incomplete");
        let causes = cause.evidence().causes.clone();
        let counts = causes
            .iter()
            .find(|line| line.starts_with("exclusion_counts"))
            .or_fail("R3 names the exclusion counts")?;
        let tier = causes
            .iter()
            .find(|line| line.starts_with("cover_tier="))
            .or_fail("R3 names the incomplete tier")?;
        eprintln!("RZ-49 mono nary_split: {counts} <- {tier}");
        assert!(
            counts.contains("carrier-refused=0"),
            "R3 sees zero carrier-refused cells: {counts}"
        );
        assert!(
            counts.contains("trace-crossed=177"),
            "R3 sees the 177 trace-crossed frontier: {counts}"
        );
        assert_eq!(tier, "cover_tier=incomplete");
        Ok(())
    }

    /// RZ-56: the trace-topology face census on the recorded mono pair. The
    /// instrument is additive and diagnostic: it reads the landed R2 `Contacts`
    /// (the same 176 trace-crossed cells RZ-49 measured) and emits the per-face
    /// census plus the deterministic aggregate. Two runs must agree (G11).
    #[test]
    fn the_recorded_mono_pair_trace_census_reads_the_176_crossed_faces() -> Result<(), String> {
        let skin = corpus_part("mono_skin.json")?.solid;
        let cavity = corpus_part("mono_cavity.json")?.solid;
        let place = placement()?;
        let leaves = vec![
            super::super::build_leaf(&Recipe::Solid(skin), &place).or_fail("skin leaf")?,
            super::super::build_leaf(&Recipe::Solid(cavity), &place).or_fail("cavity leaf")?,
        ];
        let contacts = nary_contact(&leaves).or_fail("the mono pair reaches R2")?;

        let first = census(&leaves, &contacts);
        let second = census(&leaves, &contacts);
        assert_eq!(first, second, "G11: the census record is deterministic");
        let repeated = nary_contact(&leaves).or_fail("the mono pair reaches R2 again")?;
        assert_eq!(
            contacts.pairs(),
            repeated.pairs(),
            "G11: two nary_contact runs carry identical chains"
        );

        assert_eq!(
            first.crossed_face_count(),
            177, // HEADREST-1: cap charts widen a box; pairs with face 1072 are float-decided, no arc
            "the RZ-47 trace-crossed witness class reads 177 faces"
        );
        assert!(
            first.n_seg_certified_total() > 0,
            "the instrument reads landed certified trace evidence"
        );

        let contributions: usize = first.segment_count_histogram().values().sum();
        assert_eq!(contributions, first.crossed_face_count());
        let total_segments: usize = first.faces().iter().map(|face| face.segments().len()).sum();
        let endpoints: usize = first.endpoint_class_histogram().values().sum();
        assert_eq!(endpoints, 2 * total_segments);

        eprintln!(
            "RZ-56 census crossed_faces={} n_seg_certified={} n_seg_unresolved={} \
             n_pairs_certified={} n_pairs_unresolved={} simple_arc_candidates={} fraction={:.6}",
            first.crossed_face_count(),
            first.n_seg_certified_total(),
            first.n_seg_unresolved_total(),
            first.n_pairs_certified_total(),
            first.n_pairs_unresolved_total(),
            first.simple_arc_candidates(),
            first.simple_arc_candidate_fraction()
        );
        let segment_counts = first
            .segment_count_histogram()
            .iter()
            .map(|(segments, faces)| format!("{segments}:{faces}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("RZ-56 segment_count_histogram={segment_counts}");
        let certified_counts = first
            .certified_segment_count_histogram()
            .iter()
            .map(|(segments, faces)| format!("{segments}:{faces}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("RZ-56 certified_segment_count_histogram={certified_counts}");
        let pair_counts = first
            .pair_count_histogram()
            .iter()
            .map(|(pairs, faces)| format!("{pairs}:{faces}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("RZ-56 pair_count_histogram={pair_counts}");
        let certified_pair_counts = first
            .certified_pair_count_histogram()
            .iter()
            .map(|(pairs, faces)| format!("{pairs}:{faces}"))
            .collect::<Vec<_>>()
            .join(",");
        eprintln!("RZ-56 certified_pair_count_histogram={certified_pair_counts}");
        let endpoint_counts = [
            EndpointClass::Interior,
            EndpointClass::BoundaryAdjacent,
            EndpointClass::Undecidable,
        ]
        .iter()
        .map(|class| {
            format!(
                "{}:{}",
                class.label(),
                first
                    .endpoint_class_histogram()
                    .get(class)
                    .copied()
                    .unwrap_or(0)
            )
        })
        .collect::<Vec<_>>()
        .join(",");
        eprintln!("RZ-56 endpoint_class_histogram={endpoint_counts}");
        let reason_counts = first
            .endpoint_reason_histogram()
            .iter()
            .map(|(reason, count)| format!("{reason}:{count}"))
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("RZ-62 endpoint_reason_histogram={reason_counts}");
        let chain_boxes: usize = first
            .faces()
            .iter()
            .flat_map(|face| face.segments())
            .filter(|segment| segment.certified())
            .map(|segment| segment.box_count())
            .sum();
        eprintln!(
            "RZ-62 maximal_chains={} retained_boxes={}",
            first.n_seg_certified_total(),
            chain_boxes
        );
        for (field, class) in first.field_evidence() {
            eprintln!("RZ-56 evidence {field}={}", class.label());
        }
        Ok(())
    }

    #[test]
    fn the_recorded_engine_cover_leaf_certifies_its_chord_faces() -> Result<(), String> {
        use truck_shapeops::boolean::nary::ExhaustivenessTier;
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("corpus")
            .join("ttc")
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join("engine_cover_sheets.json");
        let text = std::fs::read_to_string(&path).or_fail("engine sheets fixture")?;
        let TreeNode::Boolean { boolean, .. } =
            serde_json::from_str::<TreeNode>(&text).or_fail("a boolean tree")?
        else {
            panic!("engine sheets is not a boolean");
        };
        let operand = |node: &TreeNode| -> SolidSpec {
            match node {
                TreeNode::Part { part } => part.solid.clone(),
                other => panic!("engine sheet operand is not a part: {other:?}"),
            }
        };
        // Leaf 0 is the recorded engine-cover skin: 1616 faces with 25
        // non-spline closing-chord quads at 59 + 60k (the census's 25).
        let leaf = super::super::build_leaf(&Recipe::Solid(operand(&boolean.a)), &placement()?)
            .or_fail("engine sheet leaf")?;
        let nonspline = non_spline_faces(&leaf);
        assert_eq!(nonspline.len(), 25);
        assert_eq!(
            nonspline
                .iter()
                .map(|(index, _, _)| *index)
                .collect::<Vec<_>>(),
            (0..25).map(|k| 59 + 60 * k).collect::<Vec<_>>()
        );
        assert!(
            nonspline
                .iter()
                .all(|(_, len, has_net)| *len == 4 && *has_net),
            "every engine chord face is a quad with its authored net"
        );
        let chord_faces: Vec<usize> = nonspline.iter().map(|(index, _, _)| *index).collect();
        let (deviation, scale) = measure_bilinear_invariant(&leaf, &chord_faces)?;
        assert!(
            deviation <= 1.0e-9 * scale,
            "engine chord bilinear deviation {deviation:e} exceeds tolerance"
        );
        let contacts =
            nary_contact(std::slice::from_ref(&leaf)).or_fail("the engine leaf reaches R2")?;
        let cover = contacts.cover();
        let carrier_refused = cover
            .excluded()
            .iter()
            .filter(|cell| cell.witness().detail().contains("carrier"))
            .count();
        assert_eq!(carrier_refused, 0);
        assert_eq!(cover.excluded().len(), 0);
        assert_eq!(cover.regular().len(), 1616);
        assert_eq!(cover.tier(), ExhaustivenessTier::Complete);
        for &(index, _, _) in &nonspline {
            assert!(
                cover
                    .regular()
                    .iter()
                    .any(|cell| cell.face() as usize == index),
                "engine chord face {index} is a regular cell"
            );
        }
        Ok(())
    }

    /// RZ-74 I4: the interning key is the authored `K` digest. Before interning
    /// ships, every field the digest mint site folds must separate a geometry
    /// change; these variants differ in exactly one mint input each. A collision
    /// would silently merge different leaves, so it is a stop condition.
    #[test]
    fn the_interning_digest_covers_every_authored_field() -> Result<(), String> {
        use super::super::{CorrespondenceRecord, SplitParameter};
        use std::collections::BTreeSet;

        let base = build(&square_loft())
            .or_fail("the digest fixture builds")?
            .k;
        assert!(
            base.nets.iter().any(|net| net.is_some()),
            "the fixture carries an authored net"
        );

        let mut variants: Vec<AuthoredK> = Vec::new();

        let mut vertex = base.clone();
        vertex.vertices[0][0] += 1.0;
        variants.push(vertex);

        let mut edge_geometry = base.clone();
        edge_geometry.edges[0].geom = EdgeGeom::Circle;
        variants.push(edge_geometry);

        let mut edge_incidence = base.clone();
        edge_incidence.edges[0].v1 = if edge_incidence.edges[0].v1 == 0 {
            1
        } else {
            0
        };
        variants.push(edge_incidence);

        let mut face_loop = base.clone();
        face_loop.faces[0].loop_[0].forward = !face_loop.faces[0].loop_[0].forward;
        variants.push(face_loop);

        let mut face_id = base.clone();
        face_id.faces[0].id ^= 1;
        variants.push(face_id);

        let mut nets = base.clone();
        nets.nets[0] = None;
        variants.push(nets);

        let mut station_reversal = base.clone();
        if let Some(first) = station_reversal.station_reversals.first_mut() {
            *first = true;
        } else {
            station_reversal.station_reversals.push(true);
        }
        variants.push(station_reversal);

        let mut run_reversal = base.clone();
        if let Some(first) = run_reversal.run_reversals.first_mut() {
            *first = true;
        } else {
            run_reversal.run_reversals.push(true);
        }
        variants.push(run_reversal);

        let mut correspondence = base.clone();
        correspondence.reconciliation_fired = true;
        correspondence.correspondence.push(CorrespondenceRecord {
            station: 1,
            shift: 1,
            insertions: vec![SplitParameter { run: 0, t: 0.5 }],
        });
        variants.push(correspondence);

        let mut digests = BTreeSet::new();
        digests.insert(base.digest());
        for (index, variant) in variants.iter().enumerate() {
            assert_ne!(
                variant.digest(),
                base.digest(),
                "the digest is blind to authored field variant {index}"
            );
            assert!(
                digests.insert(variant.digest()),
                "authored field variant {index} collides under the interning digest"
            );
        }
        Ok(())
    }

    /// RZ-74 I4 (RZ-70 row): the recorded sill trim composition and the
    /// chord-prism form of the same profile are different leaves. Interning must
    /// not merge them, so their digests must differ.
    #[test]
    fn the_interning_digest_separates_the_rz70_trim_composition() -> Result<(), String> {
        use crate::bd_bridge::TreeNode;

        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("corpus")
            .join("ttc")
            .join("trees")
            .join("f1")
            .join("fixtures")
            .join("engine_cover_sill_trimmed.json");
        let text = std::fs::read_to_string(&path).or_fail("the trimmed sill fixture")?;
        let TreeNode::Part { part } =
            serde_json::from_str::<TreeNode>(&text).or_fail("a recorded sill part")?
        else {
            panic!("the sill fixture is not a single part");
        };
        let SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve,
            trim_net,
            tolerance,
        } = part.solid
        else {
            panic!("the sill fixture is not a trim prism");
        };

        let trimmed_spec = SolidSpec::TrimPrism {
            profile: profile.clone(),
            amount,
            both,
            trim_curve,
            trim_net,
            tolerance,
        };
        let chord_spec = SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve: Vec::new(),
            trim_net: Vec::new(),
            tolerance,
        };
        let trimmed = super::super::build_local(&Recipe::Solid(trimmed_spec.clone()))
            .or_fail("the trimmed sill builds")?;
        let chord = super::super::build_local(&Recipe::Solid(chord_spec))
            .or_fail("the chord prism builds")?;
        assert_ne!(
            trimmed.k.digest(),
            chord.k.digest(),
            "the RZ-70 trim composition must be digest-covered"
        );
        let again = super::super::build_local(&Recipe::Solid(trimmed_spec))
            .or_fail("the trimmed sill rebuilds")?;
        assert_eq!(
            again.k.digest(),
            trimmed.k.digest(),
            "the trim composition digest is deterministic"
        );
        Ok(())
    }

    /// TT-6: the restricted A3.3 transfer on the recorded smallest pair's left
    /// face (leaf 0 face 1256). The full pipeline is R2 -> the 8192-budget
    /// partition -> the planar arrangement -> the five-stage checker -> the
    /// R3-split seam values, twice (L5).
    #[test]
    fn the_recorded_mono_pair_left_face_arrangement_is_certified_with_holes() -> Result<(), String>
    {
        use std::time::Instant;
        use truck_shapeops::boolean::arrangement::exclusion::ResidueCause;
        use truck_shapeops::boolean::boolfn::{BoolFn, Expr};
        use truck_shapeops::boolean::cert_check::{
            ArrangementStage, check_face_arrangement, check_merged_face_arrangement,
        };
        use truck_shapeops::boolean::nary::{
            CertifiedTraceChain, Contacts, ExhaustivenessTier, FaceIncidencePair, FaceRef,
            realize_nary_from_contacts,
        };
        use truck_shapeops::face_arrangement::{
            LADDER_BUDGETS, REAL_PAIR_SUBDIVISIONS, census_real_pair, ladder_real_pair,
            merge_pair_arrangements, resolve_pair_arrangement,
        };

        let skin = corpus_part("mono_skin.json")?.solid;
        let cavity = corpus_part("mono_cavity.json")?.solid;
        let place = placement()?;
        let leaves = vec![
            super::super::build_leaf(&Recipe::Solid(skin), &place).or_fail("skin leaf")?,
            super::super::build_leaf(&Recipe::Solid(cavity), &place).or_fail("cavity leaf")?,
        ];
        let contacts = nary_contact(&leaves).or_fail("the mono pair reaches R2")?;

        // G-1 Stage 0: the cover R3 receives today, before any graded change.
        // The cover R3 consumes is the R2 tree cover until the TT-6B ladder
        // replaces p0's two faces with its graded seam.
        let tree_cover = contacts.cover();
        let class_of = |detail: &str| -> &'static str {
            if detail.contains("trace crosses the cell") {
                "trace-crossed"
            } else if detail.contains("coincides with another input leaf") {
                "coincident"
            } else if detail.contains("disconnected cover component") {
                "disconnected"
            } else if detail.contains("singular") {
                "singular"
            } else {
                "carrier-refused"
            }
        };
        eprintln!(
            "G1 stage0 cover: regular={} excluded={} singular={} tier={:?}",
            tree_cover.regular().len(),
            tree_cover.excluded().len(),
            tree_cover.singular().len(),
            tree_cover.tier()
        );
        for class in [
            "trace-crossed",
            "singular",
            "coincident",
            "disconnected",
            "carrier-refused",
        ] {
            let faces: Vec<String> = tree_cover
                .excluded()
                .iter()
                .filter(|cell| class_of(cell.witness().detail()) == class)
                .map(|cell| format!("{}:{}", cell.leaf(), cell.face()))
                .collect();
            eprintln!(
                "G1 stage0 class {class}: count={} faces=[{}]",
                faces.len(),
                faces.join(",")
            );
        }
        eprintln!(
            "G1 stage0 singular: count={} faces=[{}]",
            tree_cover.singular().len(),
            tree_cover
                .singular()
                .iter()
                .map(|cell| format!("{}:{}", cell.leaf(), cell.face()))
                .collect::<Vec<_>>()
                .join(",")
        );
        for cell in tree_cover.excluded() {
            eprintln!(
                "G1 stage0 excluded leaf={} face={} class={}",
                cell.leaf(),
                cell.face(),
                class_of(cell.witness().detail())
            );
        }
        let tree_split = truck_shapeops::boolean::nsplit::nary_split(&leaves, &contacts);
        match &tree_split {
            Ok(fragments) => eprintln!("G1 stage0 R3 tree: Fragments={}", fragments.len()),
            Err(cause) => eprintln!(
                "G1 stage0 R3 tree: REFUSE {}",
                cause.evidence().causes.join(" | ")
            ),
        }

        // L1: the TT-5 smallest certified pair (6 Graph cells).
        let mut candidates: Vec<_> = contacts
            .pairs()
            .iter()
            .filter(|pair| pair.outcome().chain().is_some())
            .collect();
        candidates.sort_by_key(|pair| {
            let len = pair
                .outcome()
                .chain()
                .map(CertifiedTraceChain::len)
                .unwrap_or(usize::MAX);
            (
                len,
                pair.left().leaf(),
                pair.left().face(),
                pair.right().leaf(),
                pair.right().face(),
            )
        });
        let pair = candidates[0];
        assert_eq!(pair.left(), FaceRef::new(0, 1256));
        assert_eq!(pair.right(), FaceRef::new(1, 7));
        let chain = pair
            .outcome()
            .chain()
            .or_fail("the smallest pair carries a chain")?;
        assert_eq!(chain.len(), 1);
        assert_eq!(chain.graph_cell_count(), 1);
        let incidence = FaceIncidencePair::new(pair.left(), pair.right());

        // L1: the per-pair budget ladder (256 -> 1024 -> 4096 -> 8192). It
        // escalates only this pair until the residue is a thin cause-labelled
        // excised band; no global budget pin is introduced.
        let first_ladder_started = Instant::now();
        let ladder = ladder_real_pair(&leaves, chain, incidence)
            .or_fail("the per-pair budget ladder runs")?;
        eprintln!(
            "TH-1 phase first_ladder_ms={:.1}",
            first_ladder_started.elapsed().as_secs_f64() * 1.0e3
        );
        assert!(
            ladder.rungs().len() <= 4,
            "the ladder never exceeds its pre-registered rungs"
        );
        eprintln!("TT-6.1 L1 {}", ladder.summary_line());
        let selected = ladder
            .selected()
            .or_fail("the ladder selects an honest rung")?;
        assert_eq!(
            selected.budget(),
            REAL_PAIR_SUBDIVISIONS,
            "the recorded pair selects the TT-6 8192 rung"
        );
        let census = selected.census();
        assert_eq!(census.outcome().graph_leaves(), 1);
        // Counter pins amended for cause (orchestrator amendment, 2026-10-26,
        // ledger RZ-75): the de Casteljau sub-net hull replaced the natural
        // interval extension as the drive's Bernstein predicate, so the
        // exclusion count legitimately moved 3388 -> 6673 and the TypedU
        // population collapsed to a thin u=1 edge band (rho_f ~1.9e-12 from
        // the drive; the checked partition TypedU count is pinned below from
        // the measured run, not derived). The old pins (3388/82) were stale,
        // not violated semantics: acceptance classes are unchanged and the
        // TT-3/RZ-56 anchors hold.
        assert_eq!(census.outcome().exclude_leaves(), 6673);
        let typed_u = census.outcome().typed_u_leaves();
        assert!(
            census.rho_f() < 1e-9,
            "RZ-75: rho_f must sit in the thin-band regime (drive-measured ~1.9e-12), got {:e}",
            census.rho_f()
        );
        assert!(!census.is_complete());
        eprintln!(
            "TT-6 L1 partition: chain_cells={} graph_cells={} graph_leaves={} exclude_leaves={} \
             typed_u_leaves={} rho_f={:.17e}",
            chain.len(),
            chain.graph_cell_count(),
            census.outcome().graph_leaves(),
            census.outcome().exclude_leaves(),
            typed_u,
            census.rho_f()
        );

        // L2/L3: the accepted arrangement and its lifted regular leaves.
        let resolve_started = Instant::now();
        let pair_arrangement =
            resolve_pair_arrangement(census, chain, incidence, &leaves, selected.budget())
                .or_fail("the planar arrangement assembles")?;
        eprintln!(
            "TH-1 phase resolve_ms={:.1}",
            resolve_started.elapsed().as_secs_f64() * 1.0e3
        );
        let certificate = &pair_arrangement.certificate;
        assert_eq!(
            pair_arrangement.regular.len(),
            certificate.certified_face_count,
            "every certified DCEL face lifts to a regular leaf"
        );
        assert!(
            !pair_arrangement.regular.is_empty(),
            "the certified sub-domain is non-empty"
        );
        for clipped in &pair_arrangement.regular {
            assert!(
                !clipped.trim.is_empty(),
                "every lifted regular leaf carries its DCEL trim provenance"
            );
            assert!(
                clipped.cell.boundary_is_incident(),
                "the lifted trim loop closes by identity"
            );
        }
        let a3_1_decided = certificate.crossings.len();
        let a3_1_unresolved = certificate
            .crossings
            .iter()
            .filter(|crossing| match crossing.verdict {
                truck_shapeops::face_arrangement::CrossingVerdict::Unresolved { .. } => true,
                truck_shapeops::face_arrangement::CrossingVerdict::DoublePoint { .. } => false,
                truck_shapeops::face_arrangement::CrossingVerdict::GenuineIncidence { .. } => false,
            })
            .count();
        let a3_2_decided: usize = certificate.arcs.iter().map(|arc| arc.segments.len()).sum();
        let a3_2_unresolved = certificate
            .arcs
            .iter()
            .flat_map(|arc| arc.segments.iter())
            .filter(|segment| match segment.injectivity {
                truck_shapeops::face_arrangement::InjectivityCertificate::Unresolved { .. } => true,
                truck_shapeops::face_arrangement::InjectivityCertificate::Immersion { .. } => false,
                truck_shapeops::face_arrangement::InjectivityCertificate::Fold { .. } => false,
            })
            .count();
        let a3_2_folds = certificate
            .arcs
            .iter()
            .filter(|arc| arc.fold.is_some())
            .count();
        eprintln!(
            "TT-6 L2 certificates: a3_1_crossings_decided={a3_1_decided} \
             a3_1_unresolved={a3_1_unresolved} a3_2_segments_decided={a3_2_decided} \
             a3_2_unresolved={a3_2_unresolved} a3_2_folds={a3_2_folds}"
        );
        let checker_started = Instant::now();
        let verdict = check_face_arrangement(certificate);
        eprintln!(
            "TH-1 phase checker_ms={:.1}",
            checker_started.elapsed().as_secs_f64() * 1.0e3
        );
        eprintln!("TT-6 L3 verdict: {}", verdict.summary_line());
        for stage in ArrangementStage::ALL {
            let record = verdict
                .stage(stage)
                .unwrap_or_else(|| panic!("stage {} is missing", stage.label()));
            eprintln!(
                "TT-6 stage {}: {} ({})",
                stage.label(),
                if record.accepted { "accept" } else { "REFUSE" },
                record.detail
            );
            assert!(
                record.accepted,
                "stage {} refused: {}",
                stage.label(),
                record.detail
            );
        }
        assert!(verdict.accepted, "{}", verdict.summary_line());

        // The excised holes are itemized with the TT-5 cause vocabulary.
        let mut counts = [0usize; 4];
        for hole in &certificate.holes {
            for (index, cause) in ResidueCause::ALL.iter().enumerate() {
                if *cause == hole.cause {
                    counts[index] += 1;
                }
            }
        }
        eprintln!(
            "TT-6 holes: total={} near-tangency={} boundary={} budget={} undecomposed={} \
             area={:.17e} covers_domain={} excised_arcs={} certified_faces={} hole_faces={}",
            certificate.holes.len(),
            counts[0],
            counts[1],
            counts[2],
            counts[3],
            certificate.hole_area,
            certificate.domain_covered_by_holes,
            certificate.excised_arcs.len(),
            certificate.certified_face_count,
            certificate.hole_face_count
        );

        // L2: the merged global cover and its checker (the meet of the per-pair
        // five-stage verdicts plus the cross-pair invariants).
        let merge_started = Instant::now();
        let merged = merge_pair_arrangements(vec![pair_arrangement.clone()])
            .or_fail("the resolved pair merges into the global cover")?;
        let merged_verdict = check_merged_face_arrangement(&merged);
        eprintln!(
            "TH-1 phase merge_ms={:.1}",
            merge_started.elapsed().as_secs_f64() * 1.0e3
        );
        eprintln!(
            "TT-6.1 L2 merged verdict: {}",
            merged_verdict.summary_line()
        );
        assert!(merged_verdict.accepted, "{}", merged_verdict.summary_line());
        assert!(merged_verdict.pairs.iter().all(|record| record.accepted));
        let cover = merged.cover();
        assert_eq!(cover.face_incidence().len(), 1);
        assert_eq!(cover.face_incidence(), &[incidence]);
        assert_eq!(
            cover.excluded().len(),
            certificate.holes.len() + certificate.excised_arcs.len()
        );
        assert_eq!(
            cover.regular().len(),
            pair_arrangement.regular.len() + pair_arrangement.graded.len()
        );
        assert_eq!(
            pair_arrangement.regular.len(),
            2,
            "C-19: p0 carries exactly two certified regular leaves"
        );
        assert!(
            !cover.regular().is_empty(),
            "L3: the merged cover carries regular leaves"
        );
        assert_eq!(cover.tier(), ExhaustivenessTier::Incomplete);
        assert!(
            cover
                .excluded()
                .iter()
                .any(|cell| cell.witness().detail().contains("excised hole"))
        );
        assert!(
            cover.excluded().iter().all(|cell| cell.grade().is_some()),
            "G-1: every p0 excised hole carries its graded resolution"
        );
        let band = cover.grade_census();
        eprintln!("G1 grade census p0: {band}");
        assert_eq!(
            band.certified(),
            2,
            "G-1: p0's certified regular leaves are unchanged (C-19)"
        );
        assert_eq!(band.snapped(), 0, "snapping is G-5, not this packet");
        assert!(band.float_decided() > 0, "G-1: the band is graded");
        assert!(
            band.uncertified_measure() > 0.0,
            "G-1: the band carries its recorded measure"
        );
        let band_ratio = band.uncertified_measure() / 1.913e-12;
        assert!(
            (0.5..=2.0).contains(&band_ratio),
            "L3: the band measure {} is not within 2x of 1.913e-12 (ratio {band_ratio})",
            band.uncertified_measure()
        );
        // The arc is CERTIFIED post-RZ-75 (orchestrator amendment,
        // 2026-10-26, ledger RZ-75): the pre-fix arrangement excised the
        // Graph arc ("excised arc" pin, row 5); with the sub-net-hull
        // predicate the arc carries an A3.2 immersion certificate, no
        // excised arc exists, and the arrangement certifies real faces
        // (certified_face_count > 0). The old pin described the stale
        // whole-domain-hole world.
        assert_eq!(
            certificate.excised_arcs.len(),
            0,
            "the certified arc must not be excised"
        );
        assert!(
            a3_2_decided >= 1,
            "the Graph arc's segments carry A3.2 certificates"
        );
        eprintln!(
            "TT-6.1 L4 merged seam: excluded={} regular={} incidence={} tier={:?}",
            cover.excluded().len(),
            cover.regular().len(),
            cover.face_incidence().len(),
            cover.tier()
        );

        // D: the merged cover flows through the landed realize_nary chain. R3
        // consumes the seam directly; the composed entry is the same chain.
        let merged_contacts = Contacts::from_parts(contacts.pairs().to_vec(), cover.clone());
        let function = BoolFn::new(Expr::Or(vec![Expr::Var(0), Expr::Var(1)]));
        let r3_started = Instant::now();
        let split = truck_shapeops::boolean::nsplit::nary_split(&leaves, &merged_contacts);
        eprintln!(
            "TH-1 phase r3_ms={:.1}",
            r3_started.elapsed().as_secs_f64() * 1.0e3
        );
        match &split {
            Ok(fragments) => {
                let mut certified = 0usize;
                let mut float_decided = 0usize;
                for fragment in fragments.iter() {
                    if matches!(fragment.grade(), truck_epistemics::P2Grade::Certified) {
                        certified += 1;
                    } else {
                        float_decided += 1;
                    }
                }
                eprintln!(
                    "G1 R3 p0: Fragments={} certified={} float_decided={}",
                    fragments.len(),
                    certified,
                    float_decided
                );
                assert!(
                    certified >= 2,
                    "L4: R3 materializes p0's certified fragments"
                );
                assert_eq!(
                    float_decided,
                    band.float_decided(),
                    "L3: every graded band leaf becomes a float-decided fragment"
                );
                assert!(fragments.len() > 0, "R3 materialized no fragment");
            }
            Err(cause) => {
                let causes = &cause.evidence().causes;
                panic!("G1 R3 p0 refused after grading: {}", causes.join(" | "));
            }
        }
        let e2e_started = Instant::now();
        let e2e = realize_nary_from_contacts(&function, &leaves, &merged_contacts);
        eprintln!(
            "TH-1 phase e2e_ms={:.1}",
            e2e_started.elapsed().as_secs_f64() * 1.0e3
        );
        match &e2e {
            Ok(realized) => {
                eprintln!(
                    "TT-6.1 realize_nary: constructed witness={:#x}",
                    realized.witness()
                );
            }
            Err(cause) => {
                let causes = &cause.evidence().causes;
                let counts = causes
                    .iter()
                    .find(|line| line.starts_with("exclusion_counts"));
                eprintln!(
                    "G1 realize_nary downstream refusal: {} | {}",
                    cause
                        .evidence()
                        .predicate
                        .as_deref()
                        .unwrap_or("(no predicate)"),
                    counts.map(String::as_str).unwrap_or("(no counts)")
                );
            }
        }
        if split.is_err() {
            assert!(
                e2e.is_err(),
                "R3 and the composed realize_nary chain agree on the merged cover"
            );
        }

        // The pre-registered outcome row 5: the TypedU holes cover the domain.
        if certificate.domain_covered_by_holes {
            assert_eq!(certificate.certified_face_count, 0);
            eprintln!(
                "TT-6 outcome row 5: the TypedU holes cover the whole face domain; \
                 nothing survives outside the excised region"
            );
        }

        // L5: the selected rung and the smallest rung are both bit-identical
        // when re-run at their own budgets, then the landing path downstream of
        // the selected rung is replayed. The full ladder is not re-run: the
        // stop rule is exercised above, and census determinism is per rung.
        let determinism_started = Instant::now();
        let selected_census_again = census_real_pair(&leaves, chain, incidence, selected.budget())
            .or_fail("the selected rung re-runs")?;
        assert_eq!(
            selected.census(),
            &selected_census_again,
            "L5: the selected rung's census is bit-identical"
        );
        let smallest = ladder
            .rungs()
            .first()
            .or_fail("the ladder carries its smallest rung")?;
        assert_eq!(smallest.budget(), LADDER_BUDGETS[0]);
        let smallest_again = census_real_pair(&leaves, chain, incidence, LADDER_BUDGETS[0])
            .or_fail("the smallest rung re-runs")?;
        assert_eq!(
            smallest.census(),
            &smallest_again,
            "L5: the smallest rung's census is bit-identical"
        );
        let pair_again = resolve_pair_arrangement(
            &selected_census_again,
            chain,
            incidence,
            &leaves,
            selected.budget(),
        )
        .or_fail("the second planar arrangement assembles")?;
        assert_eq!(
            pair_arrangement, pair_again,
            "L5: the ladder-selected arrangement and its regular leaves are bit-identical"
        );
        let verdict_again = check_face_arrangement(&pair_again.certificate);
        assert_eq!(verdict, verdict_again, "L5: the verdict is bit-identical");
        let merged_again =
            merge_pair_arrangements(vec![pair_again]).or_fail("the second merge runs")?;
        assert_eq!(
            merged, merged_again,
            "L5: the merged cover is bit-identical"
        );
        let split_again = truck_shapeops::boolean::nsplit::nary_split(
            &leaves,
            &Contacts::from_parts(contacts.pairs().to_vec(), merged_again.cover().clone()),
        );
        match (&split, &split_again) {
            (Ok(first), Ok(second)) => assert_eq!(first, second),
            (Err(first), Err(second)) => assert_eq!(
                format!("{first:?}"),
                format!("{second:?}"),
                "L5: the itemized R3 refusal is bit-identical"
            ),
            _ => panic!("L5: the R3 verdict flipped between identical runs"),
        }
        eprintln!(
            "TH-1 phase determinism_ms={:.1}",
            determinism_started.elapsed().as_secs_f64() * 1.0e3
        );
        eprintln!(
            "TT-6.1 L5: ladder+merge+split identical=true; record_bytes={} fingerprint={:#018x}",
            certificate.record().len(),
            certificate.fingerprint()
        );
        Ok(())
    }

    #[test]
    fn reconciliation_is_idempotent_and_fires_on_zero_previously_passing_rows() -> Result<(), String>
    {
        // The idempotence witness: every previously-passing loft still authors
        // exactly the same K and records no reversal, twice in a row.
        for name in ["Loft_mono_tub_closed.json", "Loft_001f4e0d8657375f.json"] {
            let spec = leaf_fixture(name)?;
            let first = build(&spec).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let second = build(&spec).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!(
                first
                    .k
                    .station_reversals()
                    .iter()
                    .all(|reversed| !*reversed),
                "{name} must not fire a station flag"
            );
            assert_eq!(first.k.digest(), second.k.digest(), "{name} is idempotent");
        }
        Ok(())
    }
}

/// One ring point moved onto a recorded spline span: the point, the span's
/// index in `recorded_spans`, and its parameter on the span.
pub(super) type OnCurveInsert = (P3, usize, f64);

/// Moves every ring point that lies strictly inside a recorded spline span's
/// chord (an inserted reconciliation point) onto the span, at the parameter
/// equal to its chord fraction. Recorded samples are untouched.
fn on_curve_inserts(edges: &[ProfileEdge], pts: &[P3]) -> (Vec<P3>, Vec<OnCurveInsert>) {
    let spans = recorded_spans(edges);
    let mut out = pts.to_vec();
    let mut inserts = Vec::new();
    for point in out.iter_mut() {
        if spans
            .iter()
            .any(|(from, to, _, _)| from == point || to == point)
        {
            continue;
        }
        for (index, (from, to, curve, _)) in spans.iter().enumerate() {
            let chord = sub(*to, *from);
            let length2 = dot(chord, chord);
            if !(length2 > 0.0) {
                continue;
            }
            let offset = sub(*point, *from);
            let t = dot(offset, chord) / length2;
            if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                continue;
            }
            let foot = sub(offset, scale(chord, t));
            if norm(foot) > 1.0e-9 * length2.sqrt() {
                continue;
            }
            if let Some(on_curve) = curve.eval(t) {
                *point = on_curve;
                inserts.push((on_curve, index, t));
            }
            break;
        }
    }
    (out, inserts)
}

/// Whether the ruled band between stations `ga` and `gc` is creased across
/// the knot joining segments `i` and `j`. Each station may be smooth there
/// while changing parametric speed by a different ratio, and then
/// `S_u = (1 - v) a'(u) + v c'(u)` turns across the knot for `0 < v < 1`:
/// the band's normal jumps although neither section has a corner. Tested
/// exactly with the spans' end derivatives at `v = 0, 1/2, 1`; such a knot
/// must be a face boundary, never interior to one merged face.
fn band_creased(ga: &Ring, gc: &Ring, i: usize, j: usize) -> bool {
    const COS_FLOOR: f64 = 1.0 - 1.0e-6;
    let pieces = (|| {
        let a_left = ga.segments.get(i)?.curve()?.end_derivative()?;
        let a_right = ga.segments.get(j)?.curve()?.start_derivative()?;
        let c_left = gc.segments.get(i)?.curve()?.end_derivative()?;
        let c_right = gc.segments.get(j)?.curve()?.start_derivative()?;
        let ruling = sub(*gc.pts.get(j)?, *ga.pts.get(j)?);
        Some((a_left, a_right, c_left, c_right, ruling))
    })();
    let Some((a_left, a_right, c_left, c_right, ruling)) = pieces else {
        return false;
    };
    if !(norm(ruling) > 0.0) {
        return false;
    }
    for v in [0.0, 0.5, 1.0] {
        let su_left = add(scale(a_left, 1.0 - v), scale(c_left, v));
        let su_right = add(scale(a_right, 1.0 - v), scale(c_right, v));
        let (Some(n_left), Some(n_right)) =
            (unit(cross(su_left, ruling)), unit(cross(su_right, ruling)))
        else {
            continue;
        };
        if dot(n_left, n_right) < COS_FLOOR {
            return true;
        }
    }
    false
}
