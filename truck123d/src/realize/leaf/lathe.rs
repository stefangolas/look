#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Lathe / SectionLathe leaf family (RZ-22a, absorbing RZ-22b).
//!
//! Profile rings (`LatheEdge::{Line, Arc, Spline}`) are decomposed into exact
//! rational Bezier meridian spans and revolved over exact azimuthal quadratic
//! sectors (`<= 90 deg`, weights `[1, cos(dtheta/2), 1]`) into tensor-product
//! degree-`(2, d_v)` `RationalNet` patches. Adjacency is AUTHORED through the
//! shared [`super::AuthoredK`] edge interner, never recovered by a tolerance
//! stitch. Axis-contact segments (`r == 0`) use one shared axis vertex and
//! collapsed-side pole nets (`RationalNet::from_parts_with_pole`) or 5-face
//! O-grid flat disk caps; partial-arc revolutions (including holed
//! `SectionLathe` wedges) cap both meridian end planes cleanly.

use truck_epistemics::realize::RefusalKind;
use truck_shapeops::boolean::nary::{CarrierProjection, RationalNet};

use crate::bd_bridge::{LatheEdge, SolidSpec, SplineNet};

use super::{
    AuthoredK, Cause, EdgeGeom, LeafBuilt, P3, RING_SEGMENTS, conic_arc_u,
    emit_conic_disk_cap_ogrid, meridian_caps, orient_outward, refuse, revolve_profile,
    signed_area_2d,
};

/// Sample the same oriented, capped revolution at the requested display density.
pub(crate) fn display_triangles(
    spec: &SolidSpec,
    deflection: f64,
) -> Result<Option<Vec<[f64; 9]>>, String> {
    use std::f64::consts::{PI, TAU};
    let mut arc = 360.;
    let mut start = 0.;
    let mut axis = "z";
    let ring = match spec {
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => {
            arc = *arc_deg;
            start = *start_deg;
            contour(profile)
                .map_err(|e| format!("display profile: {e:?}"))?
                .0
        }
        SolidSpec::Cylinder {
            radius,
            height,
            axis: dir,
        } => {
            axis = dir;
            vec![
                (0., -height / 2.),
                (*radius, -height / 2.),
                (*radius, height / 2.),
                (0., height / 2.),
            ]
        }
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => {
            let mut r = vec![
                (0., -height / 2.),
                (*bottom_radius, -height / 2.),
                (*top_radius, height / 2.),
                (0., height / 2.),
            ];
            r.dedup();
            r
        }
        SolidSpec::Sphere { radius } => {
            let n = crate::bd_bridge::sweep_segments(*radius, Some(deflection / 2.)).div_ceil(2);
            (0..=n)
                .map(|i| {
                    let angle = PI * i as f64 / n as f64;
                    (
                        if i == 0 || i == n {
                            0.
                        } else {
                            radius * angle.sin()
                        },
                        -radius * angle.cos(),
                    )
                })
                .collect()
        }
        SolidSpec::Torus { major, minor } => {
            let n = crate::bd_bridge::sweep_segments(*minor, Some(deflection / 2.));
            (0..n)
                .map(|i| {
                    let angle = TAU * i as f64 / n as f64;
                    (major + minor * angle.cos(), minor * angle.sin())
                })
                .collect()
        }
        _ => return Ok(None),
    };
    let edges = vec![EdgeGeom::Line; ring.len()];
    let radius = ring.iter().map(|p| p.0).fold(0., f64::max);
    let full = crate::bd_bridge::sweep_segments(radius, Some(deflection));
    let n = ((full as f64 * arc / 360.).ceil() as usize).max(3);
    if n.saturating_mul(ring.len()) > 2_000_000 {
        return Err("display deflection exceeds the per-member mesh budget".into());
    }
    let boundary = revolve_profile(&ring, &edges, arc, start, n)
        .boundary()
        .ok_or("invalid display revolution")?;
    let vertices = boundary.vertices();
    let mut result = Vec::new();
    for face in boundary.faces() {
        for [a, b, c] in truck_shapeops::boolean::nassemble::triangulate_leaf_face(vertices, face) {
            let [a, b, c] = [a, b, c].map(|i| {
                let [x, y, z] = vertices[i];
                match axis {
                    "x" => [z, y, -x],
                    "y" => [x, z, -y],
                    _ => [x, y, z],
                }
            });
            result.push([a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]);
        }
    }
    Ok(Some(result))
}

/// Builds a Lathe or SectionLathe `K`.
pub(crate) fn build(spec: &SolidSpec) -> Result<LeafBuilt, Cause> {
    match spec {
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => lathe(profile, &[], *arc_deg, *start_deg),
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            start_deg,
        } => lathe(profile, holes, *arc_deg, *start_deg),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe builder dispatched a non-lathe recipe",
        )),
    }
}

fn lathe(
    outer: &[LatheEdge],
    holes: &[Vec<LatheEdge>],
    arc_deg: f64,
    start_deg: f64,
) -> Result<LeafBuilt, Cause> {
    if !(arc_deg > 0.0 && arc_deg <= 360.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe arc is outside (0, 360]",
        ));
    }
    let mut scale = profile_scale_of(outer);
    for hole in holes {
        scale = scale.max(profile_scale_of(hole));
    }
    let axis_snap_tol = 1.0e-12 * scale; // H-3: radial axis snap scaled by profile extent

    let mut outer_segs = meridian_segments(outer, axis_snap_tol)?;
    let (mut op, _) = sample_meridian_ring(&outer_segs);
    if op.len() < 3 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe outer profile has fewer than three points",
        ));
    }
    if let Some((i, j)) = super::touching_edges_2d(&op) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            &format!(
                "lathe profile touches itself: edges {i} and {j} meet, so the revolved wall is pinched to zero thickness there"
            ),
        ));
    }
    if signed_area_2d(&op) < 0.0 {
        reverse_meridian_ring(&mut outer_segs);
        (op, _) = sample_meridian_ring(&outer_segs);
    }

    let mut hole_segs_list = Vec::with_capacity(holes.len());
    let mut hole_polys = Vec::with_capacity(holes.len());
    for hole in holes {
        let mut h_segs = meridian_segments(hole, axis_snap_tol)?;
        let (mut hp, _) = sample_meridian_ring(&h_segs);
        if hp.len() < 3 {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "section-lathe hole has fewer than three points",
            ));
        }
        if let Some((i, j)) = super::touching_edges_2d(&hp) {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                &format!(
                    "section-lathe hole touches itself: edges {i} and {j} meet, so the revolved wall is pinched to zero thickness there"
                ),
            ));
        }
        if signed_area_2d(&hp) < 0.0 {
            reverse_meridian_ring(&mut h_segs);
            (hp, _) = sample_meridian_ring(&h_segs);
        }
        hole_segs_list.push(h_segs);
        hole_polys.push(hp);
    }

    let full = (arc_deg - 360.0).abs() <= f64::MIN_POSITIVE || arc_deg >= 360.0;
    let k = revolve_rational_lathe(
        &outer_segs,
        &hole_segs_list,
        arc_deg,
        start_deg,
        RING_SEGMENTS,
    )?;
    let chi = k.euler();
    let outer_vol = revolve_volume(&op, arc_deg);
    let mut hole_vol = 0.0;
    for hp in &hole_polys {
        hole_vol += revolve_volume(hp, if full { 360.0 } else { arc_deg });
    }

    let (rc, zc) = area_centroid(&op);
    let mid_theta = (start_deg + 0.5 * arc_deg).to_radians();
    let (ms, mc) = mid_theta.sin_cos();
    let mut probes = vec![[rc * mc, rc * ms, zc], [0.0, 0.0, 1.0e3 + 10.0 * scale]];
    if let Some(hp) = hole_polys.first() {
        let (hr, hz) = area_centroid(hp);
        probes.push([hr * mc, hr * ms, hz]);
    }

    let vol = outer_vol - hole_vol;
    Ok(LeafBuilt {
        k,
        chi,
        volume: [vol * 0.9, vol * 1.1],
        probes,
    })
}

/// Exact rational revolution fit error: zero because every `LatheEdge` variant
/// (`Line`, `Arc`, `Spline`) builds exact rational tensor-product `RationalNet`
/// patches with no chord approximation. Zero for any other recipe.
pub(crate) fn chord_fit_error(spec: &SolidSpec) -> f64 {
    match spec {
        SolidSpec::Lathe { .. } | SolidSpec::SectionLathe { .. } => 0.0,
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => 0.0,
    }
}

/// The recipe's own membership predicate: revolve of the outer contour minus
/// the holes, at the point's `(radius, z)` projection and (for a wedge) its
/// angular sector.
pub(crate) fn contains(spec: &SolidSpec, p: P3) -> Option<bool> {
    let (profile, holes, arc_deg, start_deg) = match spec {
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => (profile, &[][..], *arc_deg, *start_deg),
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            start_deg,
        } => (profile, &holes[..], *arc_deg, *start_deg),
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Cone { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. }
        | SolidSpec::Prism { .. }
        | SolidSpec::SectionPrism { .. }
        | SolidSpec::TrimPrism { .. }
        | SolidSpec::Member { .. }
        | SolidSpec::ScrewSweep { .. }
        | SolidSpec::Polyhedron { .. }
        | SolidSpec::Tube { .. }
        | SolidSpec::Loft { .. } => return None,
    };
    let (op, _) = match contour(profile) {
        Ok(v) => v,
        Err(_) => return None,
    };
    let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
    let z = p[2];
    if arc_deg < 360.0 {
        let theta = p[1].atan2(p[0]).to_degrees();
        let rel = (theta - start_deg).rem_euclid(360.0);
        if rel > arc_deg {
            return Some(false);
        }
    }
    if !point_in_polygon(&op, (r, z)) {
        return Some(false);
    }
    for hole in holes {
        let (hp, _) = match contour(hole) {
            Ok(v) => v,
            Err(_) => return None,
        };
        if point_in_polygon(&hp, (r, z)) {
            return Some(false);
        }
    }
    Some(true)
}

/// Converts a recorded lathe boundary into a closed 2-D polyline plus the
/// carrier class of each resulting segment, with scale-aware on-axis pole
/// snapping.
fn contour(edges: &[LatheEdge]) -> Result<(Vec<(f64, f64)>, Vec<EdgeGeom>), Cause> {
    let scale = profile_scale_of(edges);
    let axis_snap_tol = 1.0e-12 * scale; // H-3: radial axis snap scaled by profile extent
    let segs = meridian_segments(edges, axis_snap_tol)?;
    Ok(sample_meridian_ring(&segs))
}

#[derive(Clone, Debug)]
struct MeridianSeg {
    pts: Vec<(f64, f64)>,
    weights: Vec<f64>,
    geom: EdgeGeom,
}

impl MeridianSeg {
    fn is_on_axis(&self) -> bool {
        self.pts.iter().all(|&(r, _)| r == 0.0)
    }

    fn is_flat_z_line(&self) -> bool {
        self.pts.len() == 2 && self.pts[0].1 == self.pts[1].1
    }

    fn reverse(&mut self) {
        self.pts.reverse();
        self.weights.reverse();
    }
}

fn profile_scale_of(edges: &[LatheEdge]) -> f64 {
    let mut max_c = 0.0_f64;
    for edge in edges {
        match edge {
            LatheEdge::Line { a, b } => {
                max_c = max_c
                    .max(a[0].abs())
                    .max(a[1].abs())
                    .max(b[0].abs())
                    .max(b[1].abs());
            }
            LatheEdge::Spline { points, net, .. } => {
                for p in points {
                    max_c = max_c.max(p[0].abs()).max(p[1].abs());
                }
                if let Some(n) = net {
                    for p in &n.control_points {
                        max_c = max_c.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
                    }
                }
            }
            LatheEdge::Arc { center, radius, .. } => {
                max_c = max_c
                    .max(center[0].abs() + radius.abs())
                    .max(center[1].abs() + radius.abs());
            }
        }
    }
    max_c.max(f64::MIN_POSITIVE)
}

fn snap_r(r: f64, axis_snap_tol: f64) -> Result<f64, Cause> {
    if !r.is_finite() {
        return Err(refuse(
            RefusalKind::NonFinite,
            "lathe profile has a non-finite radius",
        ));
    }
    if r.abs() <= axis_snap_tol {
        Ok(0.0)
    } else if r < 0.0 {
        Err(refuse(
            RefusalKind::ProfileCollapse,
            "lathe profile has a negative radius",
        ))
    } else {
        Ok(r)
    }
}

fn eval_meridian_seg(seg: &MeridianSeg, v: f64) -> (f64, f64) {
    let n = seg.pts.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if v <= 0.0 {
        return seg.pts[0];
    }
    if v >= 1.0 {
        return seg.pts[n - 1];
    }
    let mut h: Vec<[f64; 3]> = seg
        .pts
        .iter()
        .zip(seg.weights.iter())
        .map(|(&(r, z), &w)| [r * w, z * w, w])
        .collect();
    for level in 1..n {
        for i in 0..(n - level) {
            for k in 0..3 {
                h[i][k] = (1.0 - v) * h[i][k] + v * h[i + 1][k];
            }
        }
    }
    let w = h[0][2];
    if !(w.abs() > 0.0 && w.is_finite()) {
        return seg.pts[0];
    }
    (h[0][0] / w, h[0][1] / w)
}

fn split_meridian_seg_at(seg: &MeridianSeg, t: f64) -> (MeridianSeg, MeridianSeg) {
    let n = seg.pts.len();
    let mut work: Vec<[f64; 3]> = seg
        .pts
        .iter()
        .zip(seg.weights.iter())
        .map(|(&(r, z), &w)| [r * w, z * w, w])
        .collect();
    let mut left_h = Vec::with_capacity(n);
    let mut right_h = Vec::with_capacity(n);
    left_h.push(work[0]);
    right_h.push(work[n - 1]);
    let omt = 1.0 - t;
    for level in 1..n {
        for i in 0..(n - level) {
            for k in 0..3 {
                work[i][k] = omt * work[i][k] + t * work[i + 1][k];
            }
        }
        left_h.push(work[0]);
        right_h.push(work[n - 1 - level]);
    }
    right_h.reverse();
    let decode = |hs: Vec<[f64; 3]>| -> (Vec<(f64, f64)>, Vec<f64>) {
        let mut pts = Vec::with_capacity(hs.len());
        let mut ws = Vec::with_capacity(hs.len());
        for h in hs {
            let w = h[2];
            pts.push((h[0] / w, h[1] / w));
            ws.push(w);
        }
        (pts, ws)
    };
    let (l_pts, l_w) = decode(left_h);
    let (mut r_pts, r_w) = decode(right_h);
    let mid = l_pts[n - 1];
    r_pts[0] = mid;
    (
        MeridianSeg {
            pts: l_pts,
            weights: l_w,
            geom: seg.geom,
        },
        MeridianSeg {
            pts: r_pts,
            weights: r_w,
            geom: seg.geom,
        },
    )
}

fn split_meridian_seg_uniform(seg: MeridianSeg, n_pieces: usize) -> Vec<MeridianSeg> {
    if n_pieces <= 1 {
        return vec![seg];
    }
    let mut out = Vec::with_capacity(n_pieces);
    let mut rem = seg;
    for k in 0..(n_pieces - 1) {
        let t = 1.0 / ((n_pieces - k) as f64);
        let (left, right) = split_meridian_seg_at(&rem, t);
        out.push(left);
        rem = right;
    }
    out.push(rem);
    out
}

fn spline_net_meridian_spans(
    snapped_pts: &[[f64; 2]],
    net: &SplineNet,
    axis_snap_tol: f64,
) -> Option<Vec<MeridianSeg>> {
    use truck_geometry::prelude::{BSplineCurve, KnotVec, Vector4};
    if snapped_pts.len() < 2
        || net.degree == 0
        || net.control_points.len() != net.weights.len()
        || net.weights.iter().any(|w| !w.is_finite() || *w <= 0.0)
    {
        return None;
    }
    let knots = if !net.knots.is_empty() {
        net.knots.clone()
    } else if !net.knot_multiplicities.is_empty() {
        let mut out = Vec::new();
        for &(val, mult) in &net.knot_multiplicities {
            if !val.is_finite() {
                return None;
            }
            out.extend(std::iter::repeat_n(val, mult));
        }
        out
    } else {
        return None;
    };
    if knots.len() != net.control_points.len() + net.degree + 1
        || knots.iter().any(|k| !k.is_finite())
        || knots.windows(2).any(|w| w[0] > w[1])
        || !knots.iter().take(net.degree + 1).all(|k| *k == knots[0])
        || !knots
            .iter()
            .rev()
            .take(net.degree + 1)
            .all(|k| *k == knots[knots.len() - 1])
    {
        return None;
    }
    let first_cp = net.control_points.first()?;
    let last_cp = net.control_points.last()?;
    let p_first = snapped_pts.first()?;
    let p_last = snapped_pts.last()?;
    let dist_xz = (first_cp[0] - p_first[0]).hypot(first_cp[2] - p_first[1])
        + (last_cp[0] - p_last[0]).hypot(last_cp[2] - p_last[1]);
    let dist_xy = (first_cp[0] - p_first[0]).hypot(first_cp[1] - p_first[1])
        + (last_cp[0] - p_last[0]).hypot(last_cp[1] - p_last[1]);
    let use_xz = dist_xz <= dist_xy;
    let hom: Vec<Vector4> = net
        .control_points
        .iter()
        .zip(net.weights.iter())
        .map(|(p, &w)| {
            let z = if use_xz { p[2] } else { p[1] };
            Vector4::new(p[0] * w, z * w, 0.0, w)
        })
        .collect();
    let curve = BSplineCurve::new(KnotVec::from(knots), hom);
    let pieces = curve.bezier_decomposition();
    let mut out = Vec::with_capacity(pieces.len());
    let sub_per_span = (32usize / pieces.len().max(1)).clamp(1, 8);
    for piece in pieces {
        let ctrls = piece.control_points();
        if ctrls.len() < 2 {
            return None;
        }
        let mut pts = Vec::with_capacity(ctrls.len());
        let mut weights = Vec::with_capacity(ctrls.len());
        for c in ctrls {
            let w = c[3];
            if !(w.is_finite() && w > 0.0) {
                return None;
            }
            pts.push((c[0] / w, c[1] / w));
            weights.push(w);
        }
        if let Some(first) = pts.first_mut() {
            first.0 = snap_r(first.0, axis_snap_tol).ok()?;
        }
        if let Some(last) = pts.last_mut() {
            last.0 = snap_r(last.0, axis_snap_tol).ok()?;
        }
        let seg = MeridianSeg {
            pts,
            weights,
            geom: EdgeGeom::Spline,
        };
        out.extend(split_meridian_seg_uniform(seg, sub_per_span));
    }
    Some(out)
}

fn meridian_segments(edges: &[LatheEdge], axis_snap_tol: f64) -> Result<Vec<MeridianSeg>, Cause> {
    let mut segs: Vec<MeridianSeg> = Vec::new();
    let push_seg = |segs: &mut Vec<MeridianSeg>, seg: MeridianSeg| -> Result<(), Cause> {
        // Verify interior curve samples do not dip below -axis_snap_tol.
        for s in 0..=8 {
            let (r, z) = eval_meridian_seg(&seg, s as f64 / 8.0);
            if !r.is_finite() || !z.is_finite() {
                return Err(refuse(
                    RefusalKind::NonFinite,
                    "lathe profile curve evaluates non-finite",
                ));
            }
            if r < -axis_snap_tol {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "lathe profile has a negative radius",
                ));
            }
        }
        let r0 = seg.pts.first().map_or(0.0, |p| p.0);
        let r1 = seg.pts.last().map_or(0.0, |p| p.0);
        if r0 == 0.0 && r1 == 0.0 && !seg.is_on_axis() {
            let (left, right) = split_meridian_seg_at(&seg, 0.5);
            segs.push(left);
            segs.push(right);
        } else {
            segs.push(seg);
        }
        Ok(())
    };

    for edge in edges {
        match edge {
            LatheEdge::Line { a, b } => {
                if !a[1].is_finite() || !b[1].is_finite() {
                    return Err(refuse(
                        RefusalKind::NonFinite,
                        "lathe line endpoint has non-finite axial coordinate",
                    ));
                }
                let r0 = snap_r(a[0], axis_snap_tol)?;
                let r1 = snap_r(b[0], axis_snap_tol)?;
                if (r0 - r1).hypot(a[1] - b[1]) <= f64::MIN_POSITIVE {
                    continue;
                }
                push_seg(
                    &mut segs,
                    MeridianSeg {
                        pts: vec![(r0, a[1]), (r1, b[1])],
                        weights: vec![1.0, 1.0],
                        geom: EdgeGeom::Line,
                    },
                )?;
            }
            LatheEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                let finite = center
                    .iter()
                    .chain([radius, start_angle, end_angle])
                    .all(|v| v.is_finite());
                if !finite {
                    return Err(refuse(
                        RefusalKind::NonFinite,
                        "lathe arc has non-finite parameter",
                    ));
                }
                if !(*radius > 0.0) || start_angle == end_angle {
                    return Err(refuse(
                        RefusalKind::ProfileCollapse,
                        "lathe arc has zero radius or zero sweep",
                    ));
                }
                let sweep = end_angle - start_angle;
                let pieces =
                    ((sweep.abs() / crate::bd_bridge::LATHE_ARC_CHORD_DEG).ceil() as usize).max(1);
                let step = sweep / pieces as f64;
                let half_rad = (0.5 * step).to_radians();
                let w_mid = half_rad.cos();
                for i in 0..pieces {
                    let a0 = start_angle + step * i as f64;
                    let a1 = if i + 1 == pieces {
                        *end_angle
                    } else {
                        a0 + step
                    };
                    let p0 = crate::bd_bridge::lathe_arc_point(*center, *radius, a0);
                    let p2 = crate::bd_bridge::lathe_arc_point(*center, *radius, a1);
                    let r0 = snap_r(p0[0], axis_snap_tol)?;
                    let r2 = snap_r(p2[0], axis_snap_tol)?;
                    let mid_rad = (0.5 * (a0 + a1)).to_radians();
                    let reach = radius / w_mid;
                    let r1_raw = center[0] + reach * mid_rad.cos();
                    let r1 = if r1_raw.abs() <= axis_snap_tol {
                        0.0
                    } else {
                        r1_raw
                    };
                    let z1 = center[1] + reach * mid_rad.sin();
                    push_seg(
                        &mut segs,
                        MeridianSeg {
                            pts: vec![(r0, p0[1]), (r1, z1), (r2, p2[1])],
                            weights: vec![1.0, w_mid, 1.0],
                            geom: EdgeGeom::Circle,
                        },
                    )?;
                }
            }
            LatheEdge::Spline {
                points,
                net,
                tangents,
            } => {
                if points.len() < 2 {
                    return Err(refuse(
                        RefusalKind::ProfileCollapse,
                        "lathe spline has fewer than two points",
                    ));
                }
                let mut snapped = Vec::with_capacity(points.len());
                for p in points {
                    if !p[1].is_finite() {
                        return Err(refuse(
                            RefusalKind::NonFinite,
                            "lathe spline sample has non-finite axial coordinate",
                        ));
                    }
                    snapped.push([snap_r(p[0], axis_snap_tol)?, p[1]]);
                }
                if let Some(spline_net) = net {
                    if let Some(net_segs) =
                        spline_net_meridian_spans(&snapped, spline_net, axis_snap_tol)
                    {
                        for seg in net_segs {
                            push_seg(&mut segs, seg)?;
                        }
                        continue;
                    }
                }
                let spans = crate::bd_bridge::spline_spans_t(&snapped, tangents.as_ref()).map_err(
                    |_| {
                        refuse(
                            RefusalKind::ProfileCollapse,
                            "lathe spline interpolation failed",
                        )
                    },
                )?;
                let sub_per_span = (32usize / spans.len().max(1)).clamp(1, 8);
                let power_to_bernstein = |c: [f64; 4]| -> [f64; 4] {
                    [
                        c[0],
                        c[0] + c[1] / 3.0,
                        c[0] + 2.0 * c[1] / 3.0 + c[2] / 3.0,
                        c[0] + c[1] + c[2] + c[3],
                    ]
                };
                for span in &spans {
                    let rb = power_to_bernstein(span.r);
                    let zb = power_to_bernstein(span.z);
                    let r0 = snap_r(rb[0], axis_snap_tol)?;
                    let r3 = snap_r(rb[3], axis_snap_tol)?;
                    let seg = MeridianSeg {
                        pts: vec![(r0, zb[0]), (rb[1], zb[1]), (rb[2], zb[2]), (r3, zb[3])],
                        weights: vec![1.0; 4],
                        geom: EdgeGeom::Spline,
                    };
                    for sub in split_meridian_seg_uniform(seg, sub_per_span) {
                        push_seg(&mut segs, sub)?;
                    }
                }
            }
        }
    }

    // Align adjacent segment endpoints that agree within `axis_snap_tol`
    // (preferring Line endpoints when present) so shared vertices match
    // bit-identically with their incident rational control nets.
    let n = segs.len();
    if n >= 2 {
        for i in 0..n {
            let j = (i + 1) % n;
            let a_end = *segs[i].pts.last().unwrap_or(&(0.0, 0.0));
            let b_start = segs[j].pts[0];
            if a_end != b_start && (a_end.0 - b_start.0).hypot(a_end.1 - b_start.1) <= axis_snap_tol
            {
                let chosen = if segs[j].geom == EdgeGeom::Line {
                    b_start
                } else {
                    a_end
                };
                if let Some(last) = segs[i].pts.last_mut() {
                    *last = chosen;
                }
                segs[j].pts[0] = chosen;
            }
        }
    }

    Ok(segs)
}

fn reverse_meridian_ring(segs: &mut [MeridianSeg]) {
    segs.reverse();
    for seg in segs.iter_mut() {
        seg.reverse();
    }
}

fn sample_meridian_ring(segs: &[MeridianSeg]) -> (Vec<(f64, f64)>, Vec<EdgeGeom>) {
    let mut pts = Vec::new();
    let mut geoms = Vec::new();
    for seg in segs {
        let (r, z) = seg.pts[0];
        let pt = (if r == 0.0 { 0.0 } else { r }, z);
        if pts.last() != Some(&pt) {
            pts.push(pt);
            geoms.push(seg.geom);
        }
    }
    if pts.len() >= 2 && pts.first() == pts.last() {
        pts.pop();
        geoms.pop();
    }
    (pts, geoms)
}

enum PoleMode {
    None,
    AtV0,
    AtV1,
}

fn revolve_meridian_patch_net(
    seg: &MeridianSeg,
    theta_a: f64,
    theta_b: f64,
    u_params: &[f64],
    pole_mode: PoleMode,
) -> Option<RationalNet> {
    let degree_v = seg.pts.len().checked_sub(1)?;
    if degree_v == 0 || u_params.len() < 2 {
        return None;
    }
    let delta = theta_b - theta_a;
    let w_mid = (0.5 * delta).cos();
    if !(w_mid > 0.1 && w_mid.is_finite()) {
        return None;
    }
    let theta_m = 0.5 * (theta_a + theta_b);
    let (sa, ca) = theta_a.sin_cos();
    let (sm, cm) = theta_m.sin_cos();
    let (sb, cb) = theta_b.sin_cos();

    let mut points = Vec::with_capacity(3 * (degree_v + 1));
    let mut weights = Vec::with_capacity(3 * (degree_v + 1));
    for (&(rj, zj), &wj) in seg.pts.iter().zip(seg.weights.iter()) {
        let r_mid = rj / w_mid;
        points.push([rj * ca, rj * sa, zj]);
        weights.push(wj);
        points.push([r_mid * cm, r_mid * sm, zj]);
        weights.push(wj * w_mid);
        points.push([rj * cb, rj * sb, zj]);
        weights.push(wj);
    }
    let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    let mut knots_v = Vec::with_capacity(2 * (degree_v + 1));
    knots_v.extend(std::iter::repeat_n(0.0, degree_v + 1));
    knots_v.extend(std::iter::repeat_n(1.0, degree_v + 1));

    match pole_mode {
        PoleMode::None => {
            let mut loop_uv = Vec::with_capacity(2 * u_params.len());
            for &u in u_params {
                loop_uv.push([u, 0.0]);
            }
            for &u in u_params.iter().rev() {
                loop_uv.push([u, 1.0]);
            }
            RationalNet::from_parts(2, degree_v, knots_u, knots_v, points, weights, loop_uv)
        }
        PoleMode::AtV0 => {
            let mut loop_uv = Vec::with_capacity(1 + u_params.len());
            loop_uv.push([0.0, 0.0]);
            for &u in u_params.iter().rev() {
                loop_uv.push([u, 1.0]);
            }
            RationalNet::from_parts_with_pole(
                2,
                degree_v,
                knots_u,
                knots_v,
                points,
                weights,
                loop_uv,
                0,
                [1.0, 0.0],
            )
        }
        PoleMode::AtV1 => {
            let mut loop_uv = Vec::with_capacity(1 + u_params.len());
            loop_uv.push([1.0, 1.0]);
            for &u in u_params {
                loop_uv.push([u, 0.0]);
            }
            RationalNet::from_parts_with_pole(
                2,
                degree_v,
                knots_u,
                knots_v,
                points,
                weights,
                loop_uv,
                0,
                [0.0, 1.0],
            )
        }
    }
}

struct RevolvedContour {
    k: AuthoredK,
    cap0: Vec<usize>,
    capn: Vec<usize>,
    cap_geoms: Vec<EdgeGeom>,
    cap_poly: Vec<(f64, f64)>,
}

fn revolve_rational_contour(
    segs: &[MeridianSeg],
    arc_deg: f64,
    start_deg: f64,
    steps: usize,
) -> Result<RevolvedContour, Cause> {
    let mut k = AuthoredK::default();
    let m = segs.len();
    let full = (arc_deg - 360.0).abs() <= f64::MIN_POSITIVE;
    const DEG_EPS: f64 = 1.0e-9; // H-3: dimensionless angular degree guard
    let n_chunks = if full {
        4usize
    } else if arc_deg <= 90.0 + DEG_EPS {
        1usize
    } else if arc_deg <= 180.0 + DEG_EPS {
        2usize
    } else {
        4usize
    };
    let chunk_deg = arc_deg / (n_chunks as f64);
    let chunk_rad = chunk_deg.to_radians();

    let mut lattice = 360.0 / (steps as f64);
    const LATTICE_REL: f64 = 1.0 + 1.0e-12; // H-3: dimensionless angular lattice ratio
    const MIN_LATTICE_DEG: f64 = 1.0e-6; // H-3: dimensionless angular step floor
    while lattice > arc_deg / (steps as f64) * LATTICE_REL && lattice > MIN_LATTICE_DEG {
        lattice *= 0.5;
    }
    let mut station_deg: Vec<f64> = Vec::new();
    let mut chunk_bounds: Vec<usize> = vec![0];
    if full {
        let per = steps / n_chunks;
        for st in 0..=steps {
            station_deg.push(start_deg + arc_deg * (st as f64) / (steps as f64));
        }
        for q in 1..=n_chunks {
            chunk_bounds.push(q * per);
        }
    } else {
        station_deg.push(start_deg);
        for q in 0..n_chunks {
            let a = start_deg + (q as f64) * chunk_deg;
            let b = a + chunk_deg;
            let margin = 1.0e-6 * lattice; // H-3: dimensionless angular margin scaled by lattice step
            let mut t = ((a + margin) / lattice).ceil() * lattice;
            while t < b - margin {
                station_deg.push(t);
                t += lattice;
            }
            station_deg.push(b);
            chunk_bounds.push(station_deg.len() - 1);
        }
    }
    let n_stations = if full { steps } else { station_deg.len() };

    let is_flat_disk_cap = |i: usize| -> bool {
        if !full {
            return false;
        }
        let seg = &segs[i];
        if !seg.is_flat_z_line() {
            return false;
        }
        let r0 = seg.pts[0].0;
        let r1 = seg.pts[1].0;
        (r0 == 0.0) ^ (r1 == 0.0)
    };

    let mut axis_needed = vec![false; m];
    for (i, seg) in segs.iter().enumerate() {
        if !full {
            if seg.pts[0].0 == 0.0 {
                axis_needed[i] = true;
            }
            continue;
        }
        if seg.is_on_axis() || is_flat_disk_cap(i) {
            continue;
        }
        let j = (i + 1) % m;
        if seg.pts[0].0 == 0.0 {
            axis_needed[i] = true;
        }
        if seg.pts.last().is_some_and(|p| p.0 == 0.0) {
            axis_needed[j] = true;
        }
    }
    let mut axis: Vec<Option<usize>> = vec![None; m];
    for (i, seg) in segs.iter().enumerate() {
        let (x, z) = seg.pts[0];
        if x == 0.0 && axis_needed[i] {
            axis[i] = Some(k.vertex([0.0, 0.0, z]));
        }
    }

    let mut j_vid = vec![vec![0usize; m]; n_stations];
    for st in 0..n_stations {
        let theta = station_deg[st].to_radians();
        let (s, c) = theta.sin_cos();
        for (i, seg) in segs.iter().enumerate() {
            let (x, z) = seg.pts[0];
            j_vid[st][i] = if x == 0.0 {
                axis[i].unwrap_or(0)
            } else {
                k.vertex([x * c, x * s, z])
            };
        }
    }

    let wrap = |st: usize| -> usize { if full { st % steps } else { st } };
    let chunk_u = |q: usize| -> Vec<f64> {
        let a = station_deg[chunk_bounds[q]];
        (chunk_bounds[q]..=chunk_bounds[q + 1])
            .map(|st| conic_arc_u((station_deg[st] - a).to_radians(), 0.0, chunk_rad))
            .collect()
    };
    let ax = [1.0, 0.0, 0.0];
    let ay = [0.0, 1.0, 0.0];
    let start_rad = start_deg.to_radians();
    let mut next_cid = 0u32;

    for (i, seg) in segs.iter().enumerate() {
        if seg.is_on_axis() {
            continue;
        }
        let j = (i + 1) % m;
        let (xi, zi) = seg.pts[0];
        let (xj, zj) = *seg.pts.last().unwrap_or(&(xi, zi));
        if is_flat_disk_cap(i) {
            let (r, z, rim_idx, flip) = if xi == 0.0 {
                (xj, zj, j, true)
            } else {
                (xi, zi, i, false)
            };
            let rim: Vec<usize> = (0..steps).map(|st| j_vid[st][rim_idx]).collect();
            let ok = emit_conic_disk_cap_ogrid(
                &mut k,
                [0.0, 0.0, z],
                ax,
                ay,
                r,
                r,
                &rim,
                start_rad,
                EdgeGeom::Circle,
                flip,
            );
            if !ok {
                let cap: Vec<usize> = if flip {
                    rim.into_iter().rev().collect()
                } else {
                    rim
                };
                k.face(&cap, &vec![EdgeGeom::Circle; steps]);
            }
            continue;
        }

        let raw_h: f64 = seg
            .pts
            .windows(2)
            .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
            .sum();
        let r_avg = seg.pts.iter().map(|p| p.0.abs()).sum::<f64>() / (seg.pts.len() as f64);
        let raw_arc = r_avg * chunk_rad;
        let span_ref = raw_h.max(raw_arc).max(f64::MIN_POSITIVE);
        let band_h = raw_h.max(1.0e-12 * span_ref); // H-3: scaled to patch span
        let arc_len = raw_arc.max(1.0e-12 * span_ref); // H-3: scaled to patch span

        for q in 0..n_chunks {
            let st0 = chunk_bounds[q];
            let chunk_steps = chunk_bounds[q + 1] - st0;
            let u_params = chunk_u(q);
            let th_a = start_rad + (q as f64) * chunk_rad;
            let th_b = th_a + chunk_rad;
            let (net, verts, fgeoms) = if xi == 0.0 {
                let axis_v = axis[i].unwrap_or(0);
                let net = revolve_meridian_patch_net(seg, th_a, th_b, &u_params, PoleMode::AtV0);
                let mut verts = Vec::with_capacity(chunk_steps + 2);
                let mut fgeoms = Vec::with_capacity(chunk_steps + 2);
                verts.push(axis_v);
                fgeoms.push(seg.geom);
                for s in (0..=chunk_steps).rev() {
                    verts.push(j_vid[wrap(st0 + s)][j]);
                    if s > 0 {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(seg.geom);
                    }
                }
                (net, verts, fgeoms)
            } else if xj == 0.0 {
                let axis_v = axis[j].unwrap_or(0);
                let net = revolve_meridian_patch_net(seg, th_a, th_b, &u_params, PoleMode::AtV1);
                let mut verts = Vec::with_capacity(chunk_steps + 2);
                let mut fgeoms = Vec::with_capacity(chunk_steps + 2);
                verts.push(axis_v);
                fgeoms.push(seg.geom);
                for s in 0..=chunk_steps {
                    verts.push(j_vid[wrap(st0 + s)][i]);
                    if s < chunk_steps {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(seg.geom);
                    }
                }
                (net, verts, fgeoms)
            } else {
                let net = if seg.pts.len() == 2 {
                    super::conic_ruled_arc_net(
                        [0.0, 0.0, zi],
                        xi,
                        xi,
                        [0.0, 0.0, zj],
                        xj,
                        xj,
                        ax,
                        ay,
                        th_a,
                        th_b,
                        &u_params,
                    )
                } else {
                    revolve_meridian_patch_net(seg, th_a, th_b, &u_params, PoleMode::None)
                };
                let mut verts = Vec::with_capacity(2 * (chunk_steps + 1));
                let mut fgeoms = Vec::with_capacity(2 * (chunk_steps + 1));
                for s in 0..=chunk_steps {
                    verts.push(j_vid[wrap(st0 + s)][i]);
                    if s < chunk_steps {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(seg.geom);
                    }
                }
                for s in (0..=chunk_steps).rev() {
                    verts.push(j_vid[wrap(st0 + s)][j]);
                    if s > 0 {
                        fgeoms.push(EdgeGeom::Circle);
                    } else {
                        fgeoms.push(seg.geom);
                    }
                }
                (net, verts, fgeoms)
            };
            let cid = next_cid;
            next_cid += 1;
            let tag = Some((
                cid,
                CarrierProjection::SpanUv {
                    lo: [0.0, 0.0],
                    hi: [arc_len, band_h],
                },
            ));
            k.face_with_net_and_carrier(&verts, &fgeoms, net, tag);
        }
    }

    let mut cap0 = Vec::new();
    let mut capn = Vec::new();
    let mut cap_geoms = Vec::new();
    let mut cap_poly = Vec::new();
    if !full {
        let last_st = n_stations - 1;
        for (i, seg) in segs.iter().enumerate() {
            cap0.push(j_vid[0][i]);
            capn.push(j_vid[last_st][i]);
            cap_geoms.push(seg.geom);
            cap_poly.push(seg.pts[0]);
        }
    }

    Ok(RevolvedContour {
        k,
        cap0,
        capn,
        cap_geoms,
        cap_poly,
    })
}

fn revolve_rational_lathe(
    outer: &[MeridianSeg],
    holes: &[Vec<MeridianSeg>],
    arc_deg: f64,
    start_deg: f64,
    steps: usize,
) -> Result<AuthoredK, Cause> {
    let full = (arc_deg - 360.0).abs() <= f64::MIN_POSITIVE;
    let mut outer_rev = revolve_rational_contour(outer, arc_deg, start_deg, steps)?;
    if full {
        orient_outward(&mut outer_rev.k);
        for hole in holes {
            let mut hr = revolve_rational_contour(hole, 360.0, 0.0, steps)?;
            orient_outward(&mut hr.k);
            outer_rev.k.merge(&hr.k.flipped());
        }
        return Ok(outer_rev.k);
    }

    if holes.is_empty() {
        meridian_caps(
            &mut outer_rev.k,
            &outer_rev.cap0,
            &outer_rev.capn,
            &outer_rev.cap_poly,
            &outer_rev.cap_geoms,
        );
        orient_outward(&mut outer_rev.k);
        return Ok(outer_rev.k);
    }

    let mut hole_caps0 = Vec::with_capacity(holes.len());
    let mut hole_geoms0 = Vec::with_capacity(holes.len());
    let mut hole_capsn = Vec::with_capacity(holes.len());
    let mut hole_geomsn = Vec::with_capacity(holes.len());

    for hole in holes {
        let mut hr = revolve_rational_contour(hole, arc_deg, start_deg, steps)?;
        // Orient the hole solid outward before flipping so the flipped hole
        // walls face into the void and match `cap0` / `capn` consistently.
        orient_outward(&mut hr.k);
        let voff = outer_rev.k.vertex_count();
        let flipped = hr.k.flipped();
        outer_rev.k.merge(&flipped);

        // `cap0` hole loop runs opposite to `outer` (CW in `(r, z)`), matching
        // the flipped hole wall's start-plane edges.
        let mut hc0: Vec<usize> = hr.cap0.iter().map(|&v| v + voff).collect();
        hc0.reverse();
        let hg0 = super::reversed_edge_labels(&hr.cap_geoms);
        hole_caps0.push(hc0);
        hole_geoms0.push(hg0);

        let hcn: Vec<usize> = hr.capn.iter().map(|&v| v + voff).collect();
        hole_capsn.push(hcn);
        hole_geomsn.push(hr.cap_geoms);
    }

    outer_rev.k.face_with_holes(
        &outer_rev.cap0,
        &outer_rev.cap_geoms,
        &hole_caps0,
        &hole_geoms0,
    );
    let mut capn_rev = outer_rev.capn.clone();
    capn_rev.reverse();
    let capn_geoms = super::reversed_edge_labels(&outer_rev.cap_geoms);
    outer_rev
        .k
        .face_with_holes(&capn_rev, &capn_geoms, &hole_capsn, &hole_geomsn);

    orient_outward(&mut outer_rev.k);
    Ok(outer_rev.k)
}

/// The smooth volume of a solid of revolution of a profile over `arc_deg`
/// degrees (Pappus's centroid theorem).
fn revolve_volume(poly: &[(f64, f64)], arc_deg: f64) -> f64 {
    let (rc, _) = area_centroid(poly);
    let area = unsigned_area(poly);
    let theta = arc_deg.to_radians();
    theta * rc * area
}

fn unsigned_area(poly: &[(f64, f64)]) -> f64 {
    let n = poly.len();
    let mut a = 0.0;
    for i in 0..n {
        let (x0, y0) = poly[i];
        let (x1, y1) = poly[(i + 1) % n];
        a += x0 * y1 - x1 * y0;
    }
    (a * 0.5).abs()
}

/// The area centroid radius `(r, z)` of a closed polyline.
fn area_centroid(poly: &[(f64, f64)]) -> (f64, f64) {
    let n = poly.len();
    let mut a = 0.0;
    let mut cx = 0.0;
    let mut cz = 0.0;
    for i in 0..n {
        let (x0, z0) = poly[i];
        let (x1, z1) = poly[(i + 1) % n];
        let cross = x0 * z1 - x1 * z0;
        a += cross;
        cx += (x0 + x1) * cross;
        cz += (z0 + z1) * cross;
    }
    if a.abs() <= f64::MIN_POSITIVE {
        return poly.first().copied().unwrap_or((0.0, 0.0));
    }
    (cx / (3.0 * a), cz / (3.0 * a))
}

/// Even-odd point-in-polygon on a closed 2-D polyline.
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

#[cfg(test)]
mod tests {
    use super::*;
    use truck_epistemics::realize::ClaimVerdict;

    fn line(a: [f64; 2], b: [f64; 2]) -> LatheEdge {
        LatheEdge::Line { a, b }
    }

    fn rectangle() -> Vec<LatheEdge> {
        vec![
            line([1.0, -1.0], [1.0, 1.0]),
            line([1.0, 1.0], [0.0, 1.0]),
            line([0.0, 1.0], [0.0, -1.0]),
            line([0.0, -1.0], [1.0, -1.0]),
        ]
    }

    #[test]
    fn a_full_rectangle_lathe_is_a_cylinder() {
        let spec = SolidSpec::Lathe {
            profile: rectangle(),
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        let b = build(&spec).expect("lathe builds");
        assert_eq!(b.chi, 2);
        assert!(b.k.validate().is_ok());
        let v = b.k.signed_volume();
        assert!((b.volume[0]..=b.volume[1]).contains(&v));
        assert_eq!(contains(&spec, [0.0, 0.0, 0.0]), Some(true));
        assert_eq!(contains(&spec, [0.0, 0.0, 5.0]), Some(false));
    }

    #[test]
    fn a_partial_wedge_is_closed_with_two_caps() {
        let spec = SolidSpec::Lathe {
            profile: rectangle(),
            arc_deg: 90.0,
            start_deg: 0.0,
        };
        let b = build(&spec).expect("wedge builds");
        assert!(b.k.validate().is_ok());
        let v = b.k.signed_volume();
        assert!(v > 0.0);
        assert!((b.volume[0]..=b.volume[1]).contains(&v), "wedge volume {v}");
        assert_eq!(contains(&spec, [0.5, 0.0, 0.0]), Some(true));
        assert_eq!(contains(&spec, [-0.5, 0.0, 0.0]), Some(false));
    }

    #[test]
    fn a_section_lathe_with_a_hole_subtracts_the_void() {
        let hole = vec![
            line([0.2, -0.5], [0.2, 0.5]),
            line([0.2, 0.5], [0.0, 0.5]),
            line([0.0, 0.5], [0.0, -0.5]),
            line([0.0, -0.5], [0.2, -0.5]),
        ];
        let spec = SolidSpec::SectionLathe {
            profile: rectangle(),
            holes: vec![hole],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        let b = build(&spec).expect("section lathe builds");
        assert!(b.k.validate().is_ok());
        assert_eq!(contains(&spec, [0.1, 0.0, 0.0]), Some(false));
        assert_eq!(contains(&spec, [0.6, 0.0, 0.0]), Some(true));
    }

    #[test]
    fn the_checker_proves_a_clean_lathe() {
        use crate::csg::{Placement, Recipe};
        let recipe = Recipe::Solid(SolidSpec::Lathe {
            profile: rectangle(),
            arc_deg: 360.0,
            start_deg: 0.0,
        });
        let place: Placement = serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .expect("identity placement");
        let leaf = super::super::build_leaf(&recipe, &place).expect("leaf builds");
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(matches!(verdict, ClaimVerdict::Proven(())));
    }

    fn identity_place() -> crate::csg::Placement {
        serde_json::from_value(serde_json::json!({
            "m": {"rows": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0],
                           [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]},
            "det_sign": 1
        }))
        .expect("identity placement")
    }

    fn assert_rational_lathe_exact(
        spec: SolidSpec,
        exact_vol: f64,
        expect_pole: bool,
        label: &str,
    ) {
        use crate::csg::Recipe;
        let recipe = Recipe::Solid(spec);
        let place = identity_place();
        let leaf = super::super::build_leaf(&recipe, &place).expect(label);
        let verdict = super::super::check_leaf(&leaf, (&recipe, &place));
        assert!(
            matches!(verdict, ClaimVerdict::Proven(())),
            "{label}: {verdict:?}"
        );
        let leaf_scale = leaf
            .boundary()
            .vertices()
            .iter()
            .flat_map(|v| v.iter())
            .fold(0.0_f64, |m, c| m.max(c.abs()))
            .max(f64::MIN_POSITIVE);
        let gaps = super::super::g8_corner_gap_census(&leaf);
        let max_gap = gaps.iter().map(|&(_, g)| g).fold(0.0_f64, f64::max);
        assert!(
            max_gap <= 1.0e-11 * leaf_scale, // H-3: test corner gap scaled by leaf extent
            "{label}: corner gap {max_gap} (scale {leaf_scale})"
        );
        let side = super::super::g8_shared_edge_side_gap_census(&leaf);
        assert_eq!(side.over_tau, 0, "{label}: side gaps over tau: {side:?}");
        if expect_pole {
            assert!(
                leaf.boundary()
                    .faces()
                    .iter()
                    .any(|f| f.net().is_some_and(|n| n.pole().is_some())),
                "{label}: expected at least one pole net"
            );
        }
        let realized = truck_shapeops::boolean::nassemble::realize_single_leaf(&leaf)
            .expect("realize_single_leaf");
        let table = realized.result_table().expect("result_table");
        let (vol, _) = table.exact_volume_and_area();
        assert!(
            (vol - exact_vol).abs() <= 1.0e-9 * exact_vol, // H-3: relative volume check
            "{label}: exact vol {vol} != {exact_vol}"
        );
    }

    #[test]
    fn revolved_cubic_dome_paraboloid_and_ring_are_exact_rational() {
        let pi = std::f64::consts::PI;
        // 1. spline/revolved-cubic-dome
        let p0: [f64; 2] = [9.0, 0.0];
        let p1: [f64; 2] = [12.0, 4.0];
        let p2: [f64; 2] = [9.0, 10.0];
        let p3: [f64; 2] = [0.0, 10.0];
        let h = (p3[0] - p0[0]).hypot(p3[1] - p0[1]);
        let dome = SolidSpec::Lathe {
            profile: vec![
                line(p3, [0.0, 0.0]),
                line([0.0, 0.0], p0),
                LatheEdge::Spline {
                    points: vec![p0, p3],
                    net: None,
                    tangents: Some([
                        [3.0 * (p1[0] - p0[0]) / h, 3.0 * (p1[1] - p0[1]) / h],
                        [3.0 * (p3[0] - p2[0]) / h, 3.0 * (p3[1] - p2[1]) / h],
                    ]),
                },
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        assert_rational_lathe_exact(dome, 27459.0 * pi / 35.0, true, "revolved-cubic-dome");

        // 2. geometry/paraboloid
        let hp = 8.0_f64.hypot(8.0);
        let paraboloid = SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Spline {
                    points: vec![[0.0, 0.0], [8.0, 8.0]],
                    net: None,
                    tangents: Some([[8.0 / hp, 0.0], [8.0 / hp, 16.0 / hp]]),
                },
                line([8.0, 8.0], [0.0, 8.0]),
                line([0.0, 8.0], [0.0, 0.0]),
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        assert_rational_lathe_exact(paraboloid, 256.0 * pi, true, "paraboloid");

        // 3. geometry/periodic-bspline-ring
        let quad = |q0: [f64; 2], q1: [f64; 2], q2: [f64; 2]| -> LatheEdge {
            let hd = (q2[0] - q0[0]).hypot(q2[1] - q0[1]);
            LatheEdge::Spline {
                points: vec![q0, q2],
                net: None,
                tangents: Some([
                    [2.0 * (q1[0] - q0[0]) / hd, 2.0 * (q1[1] - q0[1]) / hd],
                    [2.0 * (q2[0] - q1[0]) / hd, 2.0 * (q2[1] - q1[1]) / hd],
                ]),
            }
        };
        let ring = SolidSpec::Lathe {
            profile: vec![
                quad([13.0, 0.0], [13.0, 3.0], [10.0, 3.0]),
                quad([10.0, 3.0], [7.0, 3.0], [7.0, 0.0]),
                quad([7.0, 0.0], [7.0, -3.0], [10.0, -3.0]),
                quad([10.0, -3.0], [13.0, -3.0], [13.0, 0.0]),
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        assert_rational_lathe_exact(ring, 600.0 * pi, false, "periodic-bspline-ring");
    }

    #[test]
    fn lemon_horn_and_spindle_torus_snap_axis_poles() {
        let pi = std::f64::consts::PI;
        let scales = [1.0e-3, 1.0, 1.0e3]; // H-3: test multi-scale ladder
        for scale in scales {
            let ang = (3.0_f64 / 5.0).acos().to_degrees();
            let lemon = SolidSpec::Lathe {
                profile: vec![
                    LatheEdge::Arc {
                        center: [-3.0 * scale, 0.0],
                        radius: 5.0 * scale,
                        start_angle: -ang,
                        end_angle: ang,
                    },
                    line([0.0, 4.0 * scale], [0.0, -4.0 * scale]),
                ],
                arc_deg: 360.0,
                start_deg: 0.0,
            };
            let lemon_v = pi * (472.0 / 3.0 - 150.0 * (4.0_f64 / 5.0).asin()) * scale.powi(3);
            assert_rational_lathe_exact(lemon, lemon_v, true, "lemon");
        }

        let horn = SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Arc {
                    center: [5.0, 0.0],
                    radius: 5.0,
                    start_angle: -180.0,
                    end_angle: 0.0,
                },
                LatheEdge::Arc {
                    center: [5.0, 0.0],
                    radius: 5.0,
                    start_angle: 0.0,
                    end_angle: 180.0,
                },
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        assert_rational_lathe_exact(horn, 2.0 * pi * pi * 5.0 * 25.0, true, "horn-torus");

        let sang = (-3.0_f64 / 5.0).acos().to_degrees();
        let spindle = SolidSpec::Lathe {
            profile: vec![
                LatheEdge::Arc {
                    center: [3.0, 0.0],
                    radius: 5.0,
                    start_angle: -sang,
                    end_angle: sang,
                },
                line([0.0, 4.0], [0.0, -4.0]),
            ],
            arc_deg: 360.0,
            start_deg: 0.0,
        };
        let spindle_v = pi * (472.0 / 3.0 + 150.0 * pi - 150.0 * (4.0_f64 / 5.0).asin());
        assert_rational_lathe_exact(spindle, spindle_v, true, "spindle-torus");
    }

    #[test]
    fn partial_arc_section_lathe_caps_both_meridians() {
        let pi = std::f64::consts::PI;
        let outer = vec![
            line([21.0, -9.0], [39.0, -9.0]),
            line([39.0, -9.0], [39.0, 9.0]),
            line([39.0, 9.0], [21.0, 9.0]),
            line([21.0, 9.0], [21.0, -9.0]),
        ];
        let inner = vec![
            line([23.0, -7.0], [37.0, -7.0]),
            line([37.0, -7.0], [37.0, 7.0]),
            line([37.0, 7.0], [23.0, 7.0]),
            line([23.0, 7.0], [23.0, -7.0]),
        ];
        let spec = SolidSpec::SectionLathe {
            profile: outer,
            holes: vec![inner],
            arc_deg: 90.0,
            start_deg: 0.0,
        };
        assert_rational_lathe_exact(spec.clone(), 1920.0 * pi, false, "duct-elbow");
        assert_eq!(contains(&spec, [30.0, 0.0, 0.0]), Some(false));
        assert_eq!(contains(&spec, [22.0, 0.0, 0.0]), Some(true));
        assert_eq!(contains(&spec, [0.0, 22.0, 0.0]), Some(true));
        assert_eq!(contains(&spec, [-22.0, 0.0, 0.0]), Some(false));
    }
}
