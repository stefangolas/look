#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Clean-room 3-axis CNC cutter swept-volume construction (`FR-D2`, `FR-D3`).
//!
//! Realizes [`SolidSweepSpec::Cnc3Axis`] for `FlatEnd`, `BallEnd`, `BullNose`,
//! and `Drill` cutters over `Line` and `Arc` moves:
//! - Connected $G^1$ horizontal XY paths (both open contours with end caps and
//!   closed annular loops) are built as a single watertight [`AuthoredK`] using
//!   exact planar, degree-`(2,1)` cylindrical/conical, and degree-`(2,2)`
//!   toroidal/spherical `RationalNet` carriers (`ConstructionGrade::CERTIFIED`).
//! - Arbitrary 3D slanted/ramping moves and crossing passes coalesce collinear
//!   and vertical segments, partition envelopes deterministically via
//!   [`crate::bd_bridge::batch_tool_indices`], and build exact per-move solids
//!   (single watertight Minkowski `AuthoredK` for slanted `BallEnd` moves, exact
//!   cylinder/revolved translations for `FlatEnd`/`BullNose`/`Drill`).

use truck_epistemics::realize::RefusalKind;
use truck_shapeops::boolean::nary::{ConstructionGrade, LeafSolid, RationalNet};

use crate::bd_bridge::{
    Cnc5AxisPassSpec, CncCutterSpec, CncMoveSpec, SweepMotionSpec, SweepToolSpec, ToolEnvelope,
    batch_tool_indices,
};

use super::solid_sweep::{
    MeridianSeg, SolidSweepOutput, add, bezier_knots, build_capsule_authored,
    build_cylinder_translation, build_lathe_revolve_local, build_motion_sweep,
    build_revolved_rot_or_screw, build_revolved_translation, dot, emit_planar_spline_face,
    eval_cheb5_multi_u, finalize_authored_k, fit_cheb5_multispan_surface, norm, orthonormal_basis,
    record_fitted_grade, scale, sub, unit,
};
use super::{
    AuthoredK, Cause, EdgeGeom, P3, conic_arc_u, conic_ruled_arc_net, conic_ruled_arc_pole_net,
    refuse,
};

const TOL_REL_12: f64 = 1.0e-12; // H-3
const TOL_REL_11: f64 = 1.0e-11; // H-3
const TOL_REL_10: f64 = 1.0e-10; // H-3
const TOL_REL_9: f64 = 1.0e-9; // H-3
const TOL_REL_8: f64 = 1.0e-8; // H-3
const TOL_REL_7: f64 = 1.0e-7; // H-3
const TOL_REL_6: f64 = 1.0e-6; // H-3
const TOL_REL_5: f64 = 1.0e-5; // H-3
const TOL_REL_4: f64 = 1.0e-4; // H-3

const CONTOUR_QS: usize = 8;

/// Cutter meridian geometry above tip height `z_tip`.
#[derive(Clone, Copy, Debug)]
struct CutterProfile {
    radius: f64,
    height: f64,
    /// Radius of flat tip center (`R` for FlatEnd, `R - r` for BullNose, `0` for BallEnd/Drill).
    flat_r: f64,
    /// Height above tip where vertical outer cylinder starts (`0` for FlatEnd, `r` for BullNose, `R` for BallEnd, `tip_h` for Drill).
    cyl_z: f64,
    kind: ProfileCornerKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ProfileCornerKind {
    Flat,
    Toroidal { radius: f64 },
    Spherical,
    Conical,
}

fn parse_cutter_profile(cutter: &CncCutterSpec) -> Result<CutterProfile, Cause> {
    match *cutter {
        CncCutterSpec::FlatEnd { radius, height } => {
            if !(radius > 0.0 && radius.is_finite() && height > 0.0 && height.is_finite()) {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid FlatEnd cutter dimensions",
                ));
            }
            Ok(CutterProfile {
                radius,
                height,
                flat_r: radius,
                cyl_z: 0.0,
                kind: ProfileCornerKind::Flat,
            })
        }
        CncCutterSpec::BallEnd { radius, height } => {
            if !(radius > 0.0
                && radius.is_finite()
                && height >= radius * (1.0 - TOL_REL_12)
                && height.is_finite())
            {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid BallEnd cutter dimensions",
                ));
            }
            Ok(CutterProfile {
                radius,
                height: height.max(radius),
                flat_r: 0.0,
                cyl_z: radius,
                kind: ProfileCornerKind::Spherical,
            })
        }
        CncCutterSpec::BullNose {
            radius,
            corner_radius,
            height,
        } => {
            if !(radius > 0.0
                && radius.is_finite()
                && corner_radius > 0.0
                && corner_radius <= radius * (1.0 + TOL_REL_12)
                && corner_radius.is_finite()
                && height >= corner_radius * (1.0 - TOL_REL_12)
                && height.is_finite())
            {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid BullNose cutter dimensions",
                ));
            }
            let r = corner_radius.min(radius);
            if radius - r <= TOL_REL_12 * radius {
                Ok(CutterProfile {
                    radius,
                    height: height.max(radius),
                    flat_r: 0.0,
                    cyl_z: radius,
                    kind: ProfileCornerKind::Spherical,
                })
            } else {
                Ok(CutterProfile {
                    radius,
                    height: height.max(r),
                    flat_r: radius - r,
                    cyl_z: r,
                    kind: ProfileCornerKind::Toroidal { radius: r },
                })
            }
        }
        CncCutterSpec::Drill {
            radius,
            tip_angle_deg,
            height,
        } => {
            if !(radius > 0.0
                && radius.is_finite()
                && tip_angle_deg > 0.0
                && tip_angle_deg < 180.0
                && tip_angle_deg.is_finite()
                && height.is_finite())
            {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid Drill cutter dimensions",
                ));
            }
            let half = 0.5 * tip_angle_deg.to_radians();
            let tip_h = radius / half.tan();
            if !(tip_h.is_finite() && height >= tip_h * (1.0 - TOL_REL_12)) {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "drill height smaller than tip cone",
                ));
            }
            Ok(CutterProfile {
                radius,
                height: height.max(tip_h),
                flat_r: 0.0,
                cyl_z: tip_h,
                kind: ProfileCornerKind::Conical,
            })
        }
    }
}

fn cutter_meridian_segs(prof: CutterProfile) -> Vec<MeridianSeg> {
    let mut segs = Vec::new();
    match prof.kind {
        ProfileCornerKind::Flat => {
            segs.push(MeridianSeg::Line {
                r0: 0.0,
                z0: 0.0,
                r1: prof.radius,
                z1: 0.0,
            });
            segs.push(MeridianSeg::Line {
                r0: prof.radius,
                z0: 0.0,
                r1: prof.radius,
                z1: prof.height,
            });
            segs.push(MeridianSeg::Line {
                r0: prof.radius,
                z0: prof.height,
                r1: 0.0,
                z1: prof.height,
            });
        }
        ProfileCornerKind::Spherical => {
            segs.push(MeridianSeg::Arc {
                cr: 0.0,
                cz: prof.radius,
                radius: prof.radius,
                a0: -std::f64::consts::FRAC_PI_2,
                a1: 0.0,
            });
            if prof.height > prof.cyl_z + TOL_REL_12 * prof.radius {
                segs.push(MeridianSeg::Line {
                    r0: prof.radius,
                    z0: prof.cyl_z,
                    r1: prof.radius,
                    z1: prof.height,
                });
            }
            segs.push(MeridianSeg::Line {
                r0: prof.radius,
                z0: prof.height,
                r1: 0.0,
                z1: prof.height,
            });
        }
        ProfileCornerKind::Toroidal { radius: cr } => {
            segs.push(MeridianSeg::Line {
                r0: 0.0,
                z0: 0.0,
                r1: prof.flat_r,
                z1: 0.0,
            });
            segs.push(MeridianSeg::Arc {
                cr: prof.flat_r,
                cz: cr,
                radius: cr,
                a0: -std::f64::consts::FRAC_PI_2,
                a1: 0.0,
            });
            if prof.height > prof.cyl_z + TOL_REL_12 * prof.radius {
                segs.push(MeridianSeg::Line {
                    r0: prof.radius,
                    z0: prof.cyl_z,
                    r1: prof.radius,
                    z1: prof.height,
                });
            }
            segs.push(MeridianSeg::Line {
                r0: prof.radius,
                z0: prof.height,
                r1: 0.0,
                z1: prof.height,
            });
        }
        ProfileCornerKind::Conical => {
            segs.push(MeridianSeg::Line {
                r0: 0.0,
                z0: 0.0,
                r1: prof.radius,
                z1: prof.cyl_z,
            });
            if prof.height > prof.cyl_z + TOL_REL_12 * prof.radius {
                segs.push(MeridianSeg::Line {
                    r0: prof.radius,
                    z0: prof.cyl_z,
                    r1: prof.radius,
                    z1: prof.height,
                });
            }
            segs.push(MeridianSeg::Line {
                r0: prof.radius,
                z0: prof.height,
                r1: 0.0,
                z1: prof.height,
            });
        }
    }
    segs
}

/// Exact degree-`(2, 2)` rational patch on a circular torus or sphere pole cap:
/// `P(u, v) = center + (r_maj + r_min * cos(phi(v))) * e_r(theta(u)) + r_min * sin(phi(v)) * ax_z`
/// where `theta(u) in [th_a, th_b]` (|th_b - th_a| <= pi/2) and
/// `phi(v) in [phi_a, phi_b]` (|phi_b - phi_a| <= pi/2).
#[allow(clippy::too_many_arguments)]
fn exact_torus_or_sphere_quad_net(
    center: P3,
    ax_x: P3,
    ax_y: P3,
    ax_z: P3,
    r_maj: f64,
    r_min: f64,
    th_a: f64,
    th_b: f64,
    phi_a: f64,
    phi_b: f64,
    u_params: &[f64],
    v_params: &[f64],
    pole_at_v0: bool,
) -> Option<RationalNet> {
    let dth = th_b - th_a;
    let dphi = phi_b - phi_a;
    let wu_mid = (0.5 * dth.abs()).cos();
    let wv_mid = (0.5 * dphi.abs()).cos();
    if !(wu_mid > 0.0 && wv_mid > 0.0) {
        return None;
    }

    let th_m = 0.5 * (th_a + th_b);
    let e_a = add(scale(ax_x, th_a.cos()), scale(ax_y, th_a.sin()));
    let e_b = add(scale(ax_x, th_b.cos()), scale(ax_y, th_b.sin()));
    let e_m = add(
        scale(ax_x, th_m.cos() / wu_mid),
        scale(ax_y, th_m.sin() / wu_mid),
    );
    let e_ctrl = [e_a, e_m, e_b];
    let wu_ctrl = [1.0, wu_mid, 1.0];

    let phi_m = 0.5 * (phi_a + phi_b);
    let rc_ctrl = [phi_a.cos(), phi_m.cos() / wv_mid, phi_b.cos()];
    let zs_ctrl = [phi_a.sin(), phi_m.sin() / wv_mid, phi_b.sin()];
    let wv_ctrl = [1.0, wv_mid, 1.0];

    let mut points = Vec::with_capacity(9);
    let mut weights = Vec::with_capacity(9);
    for j in 0..3 {
        let rr = r_maj + r_min * rc_ctrl[j];
        let zz = r_min * zs_ctrl[j];
        for i in 0..3 {
            let p = add(center, add(scale(e_ctrl[i], rr), scale(ax_z, zz)));
            points.push(p);
            weights.push(wu_ctrl[i] * wv_ctrl[j]);
        }
    }

    let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
    if pole_at_v0 {
        let nu = u_params.len();
        let nv = v_params.len();
        let mut loop_uv = Vec::with_capacity(1 + (nv - 1) + (nu - 1) + (nv - 2));
        loop_uv.push([0.0, 0.0]);
        for &v in &v_params[1..nv] {
            loop_uv.push([1.0, v]);
        }
        for &u in u_params[..nu - 1].iter().rev() {
            loop_uv.push([u, 1.0]);
        }
        for &v in v_params[1..nv - 1].iter().rev() {
            loop_uv.push([0.0, v]);
        }
        RationalNet::from_parts_with_pole(
            2,
            2,
            knots.clone(),
            knots,
            points,
            weights,
            loop_uv,
            0,
            [1.0, 0.0],
        )
    } else {
        let nu = u_params.len();
        let nv = v_params.len();
        let mut loop_uv = Vec::with_capacity(2 * nu + 2 * (nv.saturating_sub(2)));
        for &u in u_params {
            loop_uv.push([u, 0.0]);
        }
        for &v in &v_params[1..nv - 1] {
            loop_uv.push([1.0, v]);
        }
        for &u in u_params.iter().rev() {
            loop_uv.push([u, 1.0]);
        }
        for &v in v_params[1..nv - 1].iter().rev() {
            loop_uv.push([0.0, v]);
        }
        RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, loop_uv)
    }
}

// ---------------------------------------------------------------------------
// Path A: Connected G^1 Horizontal Contour Builder (Exact CERTIFIED AuthoredK)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Seg2D {
    Line {
        p0: [f64; 2],
        p1: [f64; 2],
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        th0: f64,
        th1: f64,
    },
}

impl Seg2D {
    fn start_pos(&self) -> [f64; 2] {
        match *self {
            Self::Line { p0, .. } => p0,
            Self::Arc {
                center,
                radius,
                th0,
                ..
            } => [
                center[0] + radius * th0.cos(),
                center[1] + radius * th0.sin(),
            ],
        }
    }

    fn end_pos(&self) -> [f64; 2] {
        match *self {
            Self::Line { p1, .. } => p1,
            Self::Arc {
                center,
                radius,
                th1,
                ..
            } => [
                center[0] + radius * th1.cos(),
                center[1] + radius * th1.sin(),
            ],
        }
    }

    fn start_tan(&self) -> Option<[f64; 2]> {
        match *self {
            Self::Line { p0, p1 } => {
                let dx = p1[0] - p0[0];
                let dy = p1[1] - p0[1];
                let l = dx.hypot(dy);
                (l > f64::MIN_POSITIVE).then_some([dx / l, dy / l])
            }
            Self::Arc { th0, th1, .. } => {
                let s = if th1 >= th0 { 1.0 } else { -1.0 };
                Some([-s * th0.sin(), s * th0.cos()])
            }
        }
    }

    fn end_tan(&self) -> Option<[f64; 2]> {
        match *self {
            Self::Line { p0, p1 } => {
                let dx = p1[0] - p0[0];
                let dy = p1[1] - p0[1];
                let l = dx.hypot(dy);
                (l > f64::MIN_POSITIVE).then_some([dx / l, dy / l])
            }
            Self::Arc { th0, th1, .. } => {
                let s = if th1 >= th0 { 1.0 } else { -1.0 };
                Some([-s * th1.sin(), s * th1.cos()])
            }
        }
    }

    fn eval(&self, s: f64) -> [f64; 2] {
        match *self {
            Self::Line { p0, p1 } => [p0[0] + s * (p1[0] - p0[0]), p0[1] + s * (p1[1] - p0[1])],
            Self::Arc {
                center,
                radius,
                th0,
                th1,
            } => {
                let th = th0 + s * (th1 - th0);
                [center[0] + radius * th.cos(), center[1] + radius * th.sin()]
            }
        }
    }

    fn tan(&self, s: f64) -> [f64; 2] {
        match *self {
            Self::Line { .. } => self.start_tan().unwrap_or([1.0, 0.0]),
            Self::Arc { th0, th1, .. } => {
                let th = th0 + s * (th1 - th0);
                let sign = if th1 >= th0 { 1.0 } else { -1.0 };
                [-sign * th.sin(), sign * th.cos()]
            }
        }
    }

    fn edge_geom(&self) -> EdgeGeom {
        match *self {
            Self::Line { .. } => EdgeGeom::Line,
            Self::Arc { .. } => EdgeGeom::Spline,
        }
    }
}

fn decompose_arc_2d(
    from: [f64; 2],
    to: [f64; 2],
    center: [f64; 2],
    ccw: bool,
    cutter_r: f64,
    scale_ref: f64,
) -> Option<Vec<Seg2D>> {
    let r0 = (from[0] - center[0]).hypot(from[1] - center[1]);
    let r1 = (to[0] - center[0]).hypot(to[1] - center[1]);
    if r0 <= cutter_r * (1.0 + TOL_REL_6) || (r0 - r1).abs() > TOL_REL_5 * scale_ref.max(r0) {
        return None;
    }
    let radius = 0.5 * (r0 + r1);
    let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
    let a1_raw = (to[1] - center[1]).atan2(to[0] - center[0]);
    let tau = std::f64::consts::TAU;
    let dth = if ccw {
        let mut d = (a1_raw - a0).rem_euclid(tau);
        if d <= TOL_REL_9 {
            d = tau;
        }
        d
    } else {
        let mut d = (a1_raw - a0).rem_euclid(tau);
        if d >= tau - TOL_REL_9 {
            d = -tau;
        } else if d > TOL_REL_9 {
            d -= tau;
        } else {
            d = -tau;
        }
        d
    };
    let n_sub = ((dth.abs() / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(n_sub);
    for i in 0..n_sub {
        let t0 = a0 + dth * (i as f64) / (n_sub as f64);
        let t1 = a0 + dth * ((i + 1) as f64) / (n_sub as f64);
        out.push(Seg2D::Arc {
            center,
            radius,
            th0: t0,
            th1: t1,
        });
    }
    Some(out)
}

fn seg_min_dist_2d(a0: [f64; 2], a1: [f64; 2], b0: [f64; 2], b1: [f64; 2]) -> f64 {
    let pt_seg = |p: [f64; 2], s0: [f64; 2], s1: [f64; 2]| -> f64 {
        let vx = s1[0] - s0[0];
        let vy = s1[1] - s0[1];
        let d2 = vx * vx + vy * vy;
        let t = if d2 > 0.0 {
            (((p[0] - s0[0]) * vx + (p[1] - s0[1]) * vy) / d2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p[0] - (s0[0] + t * vx)).hypot(p[1] - (s0[1] + t * vy))
    };
    let orient = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| -> f64 {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let o1 = orient(a0, a1, b0);
    let o2 = orient(a0, a1, b1);
    let o3 = orient(b0, b1, a0);
    let o4 = orient(b0, b1, a1);
    if o1 * o2 < 0.0 && o3 * o4 < 0.0 {
        return 0.0;
    }
    pt_seg(a0, b0, b1)
        .min(pt_seg(a1, b0, b1))
        .min(pt_seg(b0, a0, a1))
        .min(pt_seg(b1, a0, a1))
}

/// Checks if all `moves` form a single continuous, non-self-intersecting,
/// `G^1`-smooth horizontal XY contour at constant `z_tip`.
fn try_parse_horizontal_g1_contour(
    prof: CutterProfile,
    moves: &[CncMoveSpec],
) -> Option<(f64, Vec<Seg2D>, bool)> {
    if moves.is_empty() {
        return None;
    }
    let z0 = match moves[0] {
        CncMoveSpec::Line { from, .. } | CncMoveSpec::Arc { from, .. } => from[2],
    };
    let mut scale_ref = prof.radius;
    for mv in moves {
        match *mv {
            CncMoveSpec::Line { from, to } => {
                scale_ref = scale_ref
                    .max((to[0] - from[0]).hypot(to[1] - from[1]))
                    .max(from[0].abs())
                    .max(from[1].abs());
            }
            CncMoveSpec::Arc { from, center, .. } => {
                let ar = (from[0] - center[0]).hypot(from[1] - center[1]);
                scale_ref = scale_ref.max(ar).max(center[0].abs()).max(center[1].abs());
            }
        }
    }
    let z_tol = TOL_REL_8 * scale_ref.max(prof.radius);
    let pos_tol = TOL_REL_7 * scale_ref.max(prof.radius);

    let mut segs: Vec<Seg2D> = Vec::new();
    for mv in moves {
        match *mv {
            CncMoveSpec::Line { from, to } => {
                if (from[2] - z0).abs() > z_tol || (to[2] - z0).abs() > z_tol {
                    return None;
                }
                let l = (to[0] - from[0]).hypot(to[1] - from[1]);
                if l <= pos_tol {
                    continue;
                }
                segs.push(Seg2D::Line {
                    p0: [from[0], from[1]],
                    p1: [to[0], to[1]],
                });
            }
            CncMoveSpec::Arc {
                from,
                to,
                center,
                normal,
                ccw,
            } => {
                if (from[2] - z0).abs() > z_tol
                    || (to[2] - z0).abs() > z_tol
                    || (center[2] - z0).abs() > z_tol
                {
                    return None;
                }
                let nu = unit(normal)?;
                if nu[0].abs() > TOL_REL_6 || nu[1].abs() > TOL_REL_6 {
                    return None;
                }
                let effective_ccw = if nu[2] >= 0.0 { ccw } else { !ccw };
                let sub_arcs = decompose_arc_2d(
                    [from[0], from[1]],
                    [to[0], to[1]],
                    [center[0], center[1]],
                    effective_ccw,
                    prof.radius,
                    scale_ref,
                )?;
                segs.extend(sub_arcs);
            }
        }
    }
    if segs.is_empty() {
        return None;
    }

    // Verify chain connectivity and G^1 tangency between consecutive segments.
    for i in 0..segs.len() - 1 {
        let p_a = segs[i].end_pos();
        let p_b = segs[i + 1].start_pos();
        if (p_a[0] - p_b[0]).hypot(p_a[1] - p_b[1]) > pos_tol {
            return None;
        }
        let t_a = segs[i].end_tan()?;
        let t_b = segs[i + 1].start_tan()?;
        if t_a[0] * t_b[0] + t_a[1] * t_b[1] < 1.0 - TOL_REL_6 {
            return None;
        }
    }

    let p_last = segs.last()?.end_pos();
    let p_first = segs[0].start_pos();
    let mut is_closed = false;
    if (p_last[0] - p_first[0]).hypot(p_last[1] - p_first[1]) <= pos_tol {
        if segs.len() < 2 {
            return None;
        }
        let t_last = segs.last()?.end_tan()?;
        let t_first = segs[0].start_tan()?;
        if t_last[0] * t_first[0] + t_last[1] * t_first[1] >= 1.0 - TOL_REL_6 {
            is_closed = true;
        } else {
            return None;
        }
    }

    // Reject self-overlapping / tight crossing segments so those fall through to per-move boolean.
    let mut poly_samples: Vec<(usize, [f64; 2])> = Vec::new();
    let mut s_arc: Vec<f64> = Vec::new();
    let mut s_accum = 0.0_f64;
    for (si, seg) in segs.iter().enumerate() {
        let (n_samp, seg_len) = match seg {
            Seg2D::Line { p0, p1 } => (2, (p1[0] - p0[0]).hypot(p1[1] - p0[1])),
            Seg2D::Arc {
                radius, th0, th1, ..
            } => (4, radius * (th1 - th0).abs()),
        };
        for j in 0..n_samp {
            let t = (j as f64) / (n_samp as f64);
            poly_samples.push((si, seg.eval(t)));
            s_arc.push(s_accum + t * seg_len);
        }
        s_accum += seg_len;
    }
    if !is_closed {
        poly_samples.push((segs.len() - 1, segs.last()?.end_pos()));
        s_arc.push(s_accum);
    }
    let m_pts = poly_samples.len();
    let local_turn_arc = std::f64::consts::PI * prof.radius * (1.0 + TOL_REL_4);
    for i in 0..poly_samples.len().saturating_sub(1) {
        let a0 = poly_samples[i].1;
        let a1 = poly_samples[i + 1].1;
        for j in (i + 3)..poly_samples.len().saturating_sub(1) {
            if is_closed && i == 0 && j + 2 >= m_pts {
                continue;
            }
            if s_arc[j] - s_arc[i + 1] <= local_turn_arc {
                continue;
            }
            if is_closed && s_accum - (s_arc[j + 1] - s_arc[i]) <= local_turn_arc {
                continue;
            }
            if seg_min_dist_2d(a0, a1, poly_samples[j].1, poly_samples[j + 1].1)
                <= 2.0 * prof.radius * (1.0 + TOL_REL_4)
            {
                return None;
            }
        }
    }

    Some((z0, segs, is_closed))
}

/// Builds a single watertight [`LeafSolid`] (`ConstructionGrade::CERTIFIED`)
/// for any connected $G^1$ horizontal XY contour.
fn build_horizontal_contour_leaf(
    prof: CutterProfile,
    z0: f64,
    segs: &[Seg2D],
    is_closed: bool,
) -> Result<LeafSolid, Cause> {
    let qs = CONTOUR_QS;
    let ax_x = [1.0, 0.0, 0.0];
    let ax_y = [0.0, 1.0, 0.0];
    let ax_z = [0.0, 0.0, 1.0];

    let seg_steps: Vec<usize> = segs
        .iter()
        .map(|seg| match seg {
            Seg2D::Line { .. } => 1,
            Seg2D::Arc { .. } => qs,
        })
        .collect();
    let u_arc_params: Vec<f64> = (0..=qs)
        .map(|s| {
            conic_arc_u(
                (s as f64) * std::f64::consts::FRAC_PI_2 / (qs as f64),
                0.0,
                std::f64::consts::FRAC_PI_2,
            )
        })
        .collect();
    let phi_a = -std::f64::consts::FRAC_PI_2;
    let phi_b = 0.0_f64;
    let v_phi_params: Vec<f64> = (0..=qs)
        .map(|s| {
            let ph = phi_a + (phi_b - phi_a) * (s as f64) / (qs as f64);
            conic_arc_u(ph, phi_a, phi_b)
        })
        .collect();

    let mut k = AuthoredK::default();
    let z_cyl_bot = z0 + prof.cyl_z;
    let z_top = z0 + prof.height;
    let has_cyl_wall = z_top > z_cyl_bot + TOL_REL_12 * prof.radius;
    let has_flat_bottom = prof.flat_r > 0.0;

    let n_path_verts: usize = seg_steps.iter().sum::<usize>() + usize::from(!is_closed);

    let sample_at = |seg_idx: usize, step: usize| -> ([f64; 2], [f64; 2]) {
        let seg = &segs[seg_idx];
        let n = seg_steps[seg_idx];
        let s = (step as f64) / (n as f64);
        let p = seg.eval(s);
        let t = seg.tan(s);
        (p, t)
    };

    // Collect ordered `(xy, tan)` stations along segments.
    let mut path_stations: Vec<([f64; 2], [f64; 2])> = Vec::with_capacity(n_path_verts);
    for (si, &n_st) in seg_steps.iter().enumerate() {
        for j in 0..n_st {
            path_stations.push(sample_at(si, j));
        }
    }
    if !is_closed {
        let last = segs.len() - 1;
        path_stations.push(sample_at(last, seg_steps[last]));
    }
    debug_assert_eq!(path_stations.len(), n_path_verts);

    let make_ring_at_offset =
        |k: &mut AuthoredK, offset_w: f64, z_h: f64| -> (Vec<usize>, Vec<P3>) {
            let mut vids = Vec::with_capacity(path_stations.len());
            let mut pts = Vec::with_capacity(path_stations.len());
            for &(xy, t) in &path_stations {
                let nr = [t[1], -t[0]];
                let p = [xy[0] + offset_w * nr[0], xy[1] + offset_w * nr[1], z_h];
                vids.push(k.vertex(p));
                pts.push(p);
            }
            (vids, pts)
        };

    let (right_top, right_top_pts) = make_ring_at_offset(&mut k, prof.radius, z_top);
    let (left_top, left_top_pts) = make_ring_at_offset(&mut k, -prof.radius, z_top);
    let (right_cyl, right_cyl_pts) = if has_cyl_wall {
        make_ring_at_offset(&mut k, prof.radius, z_cyl_bot)
    } else {
        (right_top.clone(), right_top_pts.clone())
    };
    let (left_cyl, left_cyl_pts) = if has_cyl_wall {
        make_ring_at_offset(&mut k, -prof.radius, z_cyl_bot)
    } else {
        (left_top.clone(), left_top_pts.clone())
    };

    let (keel_opt, right_flat, right_flat_pts, left_flat, left_flat_pts) = if has_flat_bottom {
        if prof.kind == ProfileCornerKind::Flat {
            (
                None,
                right_cyl.clone(),
                right_cyl_pts.clone(),
                left_cyl.clone(),
                left_cyl_pts.clone(),
            )
        } else {
            let (rf, rfp) = make_ring_at_offset(&mut k, prof.flat_r, z0);
            let (lf, lfp) = make_ring_at_offset(&mut k, -prof.flat_r, z0);
            (None, rf, rfp, lf, lfp)
        }
    } else {
        let mut keel = Vec::with_capacity(path_stations.len());
        let mut keel_pts = Vec::with_capacity(path_stations.len());
        for &(xy, _) in &path_stations {
            let p = [xy[0], xy[1], z0];
            keel.push(k.vertex(p));
            keel_pts.push(p);
        }
        (
            Some(keel.clone()),
            keel.clone(),
            keel_pts.clone(),
            keel,
            keel_pts,
        )
    };

    // For open contours, allocate start and end semicircular cap rings cleanly!
    struct CapRings {
        /// `2 * qs + 1` vertices along outer cap (`top`), where `[0]` connects to `start_ring_left/end_ring_right` and `[2*qs]` to the other.
        top: Vec<usize>,
        top_pts: Vec<P3>,
        cyl: Vec<usize>,
        flat: Vec<usize>,
        flat_pts: Vec<P3>,
        /// For `BullNose` (`has_flat_bottom && has_corner`) or `BallEnd` (`!has_flat_bottom`), we also need vertices at the middle `90 deg` seam meridian (`q=0..1`) from `flat` up to `cyl` (`phi` intermediate points `1..qs`).
        seam_mid: Vec<usize>,
    }

    let build_open_cap = |k: &mut AuthoredK,
                          xy_ctr: [f64; 2],
                          th_start: f64,
                          top_first: usize,
                          top_first_p: P3,
                          top_last: usize,
                          top_last_p: P3,
                          cyl_first: usize,
                          cyl_last: usize,
                          flat_first: usize,
                          flat_first_p: P3,
                          flat_last: usize,
                          flat_last_p: P3|
     -> CapRings {
        let n_cap = 2 * qs;
        let mut top = Vec::with_capacity(n_cap + 1);
        let mut top_pts = Vec::with_capacity(n_cap + 1);
        let mut cyl = Vec::with_capacity(n_cap + 1);
        let mut flat = Vec::with_capacity(n_cap + 1);
        let mut flat_pts = Vec::with_capacity(n_cap + 1);
        top.push(top_first);
        top_pts.push(top_first_p);
        cyl.push(cyl_first);
        flat.push(flat_first);
        flat_pts.push(flat_first_p);
        for s in 1..n_cap {
            let th = th_start + std::f64::consts::PI * (s as f64) / (n_cap as f64);
            let (si, co) = th.sin_cos();
            let p_top = [
                xy_ctr[0] + prof.radius * co,
                xy_ctr[1] + prof.radius * si,
                z_top,
            ];
            let v_top = k.vertex(p_top);
            top.push(v_top);
            top_pts.push(p_top);
            let v_cyl = if has_cyl_wall {
                k.vertex([
                    xy_ctr[0] + prof.radius * co,
                    xy_ctr[1] + prof.radius * si,
                    z_cyl_bot,
                ])
            } else {
                v_top
            };
            cyl.push(v_cyl);
            let (v_flat, p_flat) = if !has_flat_bottom {
                (flat_first, flat_first_p) // pole vertex at keel!
            } else if prof.kind == ProfileCornerKind::Flat {
                (
                    v_cyl,
                    [
                        xy_ctr[0] + prof.radius * co,
                        xy_ctr[1] + prof.radius * si,
                        z_cyl_bot,
                    ],
                )
            } else {
                let pf = [
                    xy_ctr[0] + prof.flat_r * co,
                    xy_ctr[1] + prof.flat_r * si,
                    z0,
                ];
                (k.vertex(pf), pf)
            };
            flat.push(v_flat);
            flat_pts.push(p_flat);
        }
        top.push(top_last);
        top_pts.push(top_last_p);
        cyl.push(cyl_last);
        flat.push(flat_last);
        flat_pts.push(flat_last_p);

        // If fillet/torus/sphere corner exists with intermediate `phi` steps:
        let seam_mid = if matches!(
            prof.kind,
            ProfileCornerKind::Toroidal { .. } | ProfileCornerKind::Spherical
        ) {
            let r_c = match prof.kind {
                ProfileCornerKind::Toroidal { radius } => radius,
                ProfileCornerKind::Spherical => prof.radius,
                ProfileCornerKind::Flat | ProfileCornerKind::Conical => 0.0,
            };
            let th_m = th_start + std::f64::consts::FRAC_PI_2;
            let (si, co) = th_m.sin_cos();
            (1..qs)
                .map(|j| {
                    let ph = phi_a + (phi_b - phi_a) * (j as f64) / (qs as f64);
                    let rr = prof.flat_r + r_c * ph.cos();
                    let zz = z_cyl_bot + r_c * ph.sin();
                    k.vertex([xy_ctr[0] + rr * co, xy_ctr[1] + rr * si, zz])
                })
                .collect()
        } else {
            Vec::new()
        };

        CapRings {
            top,
            top_pts,
            cyl,
            flat,
            flat_pts,
            seam_mid,
        }
    };

    // For toroidal/spherical corner fillets, allocate meridian intermediates at segment junctions so adjacent segments and open caps share exact edge vertices!
    let mut corner_right_meridians: Vec<Vec<usize>> = Vec::new();
    let mut corner_left_meridians: Vec<Vec<usize>> = Vec::new();
    if matches!(
        prof.kind,
        ProfileCornerKind::Toroidal { .. } | ProfileCornerKind::Spherical
    ) {
        let r_c = match prof.kind {
            ProfileCornerKind::Toroidal { radius } => radius,
            ProfileCornerKind::Spherical => prof.radius,
            ProfileCornerKind::Flat | ProfileCornerKind::Conical => 0.0,
        };
        let mut acc = 0usize;
        for (si, &n_st) in seg_steps.iter().enumerate() {
            if si == 0 {
                let (xy, t) = path_stations[0];
                let nr = [t[1], -t[0]];
                let mut m_r = Vec::with_capacity(qs + 1);
                let mut m_l = Vec::with_capacity(qs + 1);
                m_r.push(right_flat[0]);
                m_l.push(left_flat[0]);
                for j in 1..qs {
                    let ph = phi_a + (phi_b - phi_a) * (j as f64) / (qs as f64);
                    let rr = prof.flat_r + r_c * ph.cos();
                    let zz = z_cyl_bot + r_c * ph.sin();
                    m_r.push(k.vertex([xy[0] + rr * nr[0], xy[1] + rr * nr[1], zz]));
                    m_l.push(k.vertex([xy[0] - rr * nr[0], xy[1] - rr * nr[1], zz]));
                }
                m_r.push(right_cyl[0]);
                m_l.push(left_cyl[0]);
                corner_right_meridians.push(m_r);
                corner_left_meridians.push(m_l);
            }
            acc += n_st;
            if si + 1 < seg_steps.len() || !is_closed {
                let idx = acc;
                let (xy, t) = path_stations[idx];
                let nr = [t[1], -t[0]];
                let mut m_r = Vec::with_capacity(qs + 1);
                let mut m_l = Vec::with_capacity(qs + 1);
                m_r.push(right_flat[idx]);
                m_l.push(left_flat[idx]);
                for j in 1..qs {
                    let ph = phi_a + (phi_b - phi_a) * (j as f64) / (qs as f64);
                    let rr = prof.flat_r + r_c * ph.cos();
                    let zz = z_cyl_bot + r_c * ph.sin();
                    m_r.push(k.vertex([xy[0] + rr * nr[0], xy[1] + rr * nr[1], zz]));
                    m_l.push(k.vertex([xy[0] - rr * nr[0], xy[1] - rr * nr[1], zz]));
                }
                m_r.push(right_cyl[idx]);
                m_l.push(left_cyl[idx]);
                corner_right_meridians.push(m_r);
                corner_left_meridians.push(m_l);
            } else {
                let clone_r = corner_right_meridians[0].clone();
                let clone_l = corner_left_meridians[0].clone();
                corner_right_meridians.push(clone_r);
                corner_left_meridians.push(clone_l);
            }
        }
    }

    let open_caps = if !is_closed {
        let (xy0, t0) = path_stations[0];
        let th_start0 = t0[1].atan2(t0[0]) + std::f64::consts::FRAC_PI_2; // N_L -> -T0 -> N_R
        let cap_start = build_open_cap(
            &mut k,
            xy0,
            th_start0,
            left_top[0],
            left_top_pts[0],
            right_top[0],
            right_top_pts[0],
            left_cyl[0],
            right_cyl[0],
            left_flat[0],
            left_flat_pts[0],
            right_flat[0],
            right_flat_pts[0],
        );
        let last_idx = n_path_verts - 1;
        let (xy1, t1) = path_stations[last_idx];
        let th_start1 = t1[1].atan2(t1[0]) - std::f64::consts::FRAC_PI_2; // N_R -> +T1 -> N_L
        let cap_end = build_open_cap(
            &mut k,
            xy1,
            th_start1,
            right_top[last_idx],
            right_top_pts[last_idx],
            left_top[last_idx],
            left_top_pts[last_idx],
            right_cyl[last_idx],
            left_cyl[last_idx],
            right_flat[last_idx],
            right_flat_pts[last_idx],
            left_flat[last_idx],
            left_flat_pts[last_idx],
        );
        Some((cap_start, cap_end, th_start0, th_start1))
    } else {
        None
    };

    // 1) Top Planar Face(s) and Bottom Planar Face(s)
    let mut seg_acc = 0usize;
    let mut right_fwd_verts = Vec::new();
    let mut right_fwd_pts = Vec::new();
    let mut right_fwd_geoms = Vec::new();
    let mut left_rev_verts = Vec::new();
    let mut left_rev_pts = Vec::new();
    let mut left_rev_geoms = Vec::new();

    for (si, &n_st) in seg_steps.iter().enumerate() {
        let g = segs[si].edge_geom();
        for j in 0..n_st {
            let idx = seg_acc + j;
            right_fwd_verts.push(right_top[idx]);
            right_fwd_pts.push(right_top_pts[idx]);
            right_fwd_geoms.push(g);
        }
        seg_acc += n_st;
    }
    for (si, &n_st) in seg_steps.iter().enumerate().rev() {
        let g = segs[si].edge_geom();
        seg_acc -= n_st;
        for j in (0..n_st).rev() {
            let idx = seg_acc + j + 1;
            let idx_m = if is_closed && idx == n_path_verts {
                0
            } else {
                idx
            };
            left_rev_verts.push(left_top[idx_m]);
            left_rev_pts.push(left_top_pts[idx_m]);
            left_rev_geoms.push(g);
        }
    }

    if let Some((ref cap_start, ref cap_end, _, _)) = open_caps {
        let mut top_v = Vec::new();
        let mut top_p = Vec::new();
        let mut top_g = Vec::new();
        top_v.extend_from_slice(&right_fwd_verts);
        top_p.extend_from_slice(&right_fwd_pts);
        top_g.extend_from_slice(&right_fwd_geoms);
        for s in 0..(2 * qs) {
            top_v.push(cap_end.top[s]);
            top_p.push(cap_end.top_pts[s]);
            top_g.push(EdgeGeom::Spline);
        }
        top_v.extend_from_slice(&left_rev_verts);
        top_p.extend_from_slice(&left_rev_pts);
        top_g.extend_from_slice(&left_rev_geoms);
        for s in 0..(2 * qs) {
            top_v.push(cap_start.top[s]);
            top_p.push(cap_start.top_pts[s]);
            top_g.push(EdgeGeom::Spline);
        }
        emit_planar_spline_face(&mut k, &top_v, &top_p, &top_g)?;

        if has_flat_bottom {
            let mut bot_v = Vec::new();
            let mut bot_p = Vec::new();
            let mut bot_g = Vec::new();
            // Opposite orientation (`-Z` normal): right backward, start_cap backward, left forward, end_cap backward.
            let mut sa = n_path_verts - 1;
            for (si, &n_st) in seg_steps.iter().enumerate().rev() {
                let g = segs[si].edge_geom();
                for _j in 0..n_st {
                    bot_v.push(right_flat[sa]);
                    bot_p.push(right_flat_pts[sa]);
                    bot_g.push(g);
                    sa -= 1;
                }
            }
            for s in (1..=2 * qs).rev() {
                bot_v.push(cap_start.flat[s]);
                bot_p.push(cap_start.flat_pts[s]);
                bot_g.push(EdgeGeom::Spline);
            }
            sa = 0;
            for (si, &n_st) in seg_steps.iter().enumerate() {
                let g = segs[si].edge_geom();
                for _j in 0..n_st {
                    bot_v.push(left_flat[sa]);
                    bot_p.push(left_flat_pts[sa]);
                    bot_g.push(g);
                    sa += 1;
                }
            }
            for s in (1..=2 * qs).rev() {
                bot_v.push(cap_end.flat[s]);
                bot_p.push(cap_end.flat_pts[s]);
                bot_g.push(EdgeGeom::Spline);
            }
            emit_planar_spline_face(&mut k, &bot_v, &bot_p, &bot_g)?;
        }
    } else {
        // Closed contour: emit exact per-segment `(1,1)` / `(2,1)` carried `RationalNet` strips
        // between left and right offset curves instead of `face_with_holes` (`net = None`),
        // so `has_spline` leaves always carry `RationalNet` + `EdgeGeom::Spline` on every face.
        let c_flat_z0 = z0;
        let has_spline = !matches!(prof.kind, ProfileCornerKind::Flat)
            || segs.iter().any(|s| matches!(s, Seg2D::Arc { .. }));
        let seam_g = if has_spline {
            EdgeGeom::Spline
        } else {
            EdgeGeom::Line
        };
        let mut idx_seg = 0usize;
        for &seg in segs {
            let n_st = match seg {
                Seg2D::Line { .. } => 1,
                Seg2D::Arc { .. } => qs,
            };
            let vslice = |ring: &[usize]| -> Vec<usize> {
                (0..=n_st)
                    .map(|j| {
                        let k_idx = idx_seg + j;
                        if k_idx == n_path_verts {
                            ring[0]
                        } else {
                            ring[k_idx]
                        }
                    })
                    .collect()
            };
            let rt_s = vslice(&right_top);
            let lt_s = vslice(&left_top);
            let rf_s = vslice(&right_flat);
            let lf_s = vslice(&left_flat);
            match seg {
                Seg2D::Line { p0, p1 } => {
                    let t_d = seg.tan(0.0);
                    let nr = [t_d[1], -t_d[0]];
                    let pt_r0 = [
                        p0[0] + prof.radius * nr[0],
                        p0[1] + prof.radius * nr[1],
                        z_top,
                    ];
                    let pt_r1 = [
                        p1[0] + prof.radius * nr[0],
                        p1[1] + prof.radius * nr[1],
                        z_top,
                    ];
                    let pt_l0 = [
                        p0[0] - prof.radius * nr[0],
                        p0[1] - prof.radius * nr[1],
                        z_top,
                    ];
                    let pt_l1 = [
                        p1[0] - prof.radius * nr[0],
                        p1[1] - prof.radius * nr[1],
                        z_top,
                    ];
                    let net_top = RationalNet::from_parts(
                        1,
                        1,
                        bezier_knots(1),
                        bezier_knots(1),
                        vec![pt_r0, pt_r1, pt_l0, pt_l1],
                        vec![1.0; 4],
                        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "closed line top net"))?;
                    k.face_with_net(
                        &[rt_s[0], rt_s[1], lt_s[1], lt_s[0]],
                        &[EdgeGeom::Line, seam_g, EdgeGeom::Line, seam_g],
                        Some(net_top),
                    );
                    if has_flat_bottom {
                        let w_b = prof.flat_r;
                        let pb_l0 = [p0[0] - w_b * nr[0], p0[1] - w_b * nr[1], c_flat_z0];
                        let pb_l1 = [p1[0] - w_b * nr[0], p1[1] - w_b * nr[1], c_flat_z0];
                        let pb_r0 = [p0[0] + w_b * nr[0], p0[1] + w_b * nr[1], c_flat_z0];
                        let pb_r1 = [p1[0] + w_b * nr[0], p1[1] + w_b * nr[1], c_flat_z0];
                        let net_bot = RationalNet::from_parts(
                            1,
                            1,
                            bezier_knots(1),
                            bezier_knots(1),
                            vec![pb_l0, pb_l1, pb_r0, pb_r1],
                            vec![1.0; 4],
                            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "closed line bot net"))?;
                        k.face_with_net(
                            &[lf_s[0], lf_s[1], rf_s[1], rf_s[0]],
                            &[EdgeGeom::Line, seam_g, EdgeGeom::Line, seam_g],
                            Some(net_bot),
                        );
                    }
                }
                Seg2D::Arc {
                    center,
                    radius: rho,
                    th0,
                    th1,
                } => {
                    let ccw = th1 >= th0;
                    let rt_r = if ccw {
                        rho + prof.radius
                    } else {
                        rho - prof.radius
                    };
                    let lt_r = if ccw {
                        rho - prof.radius
                    } else {
                        rho + prof.radius
                    };
                    let c_t = [center[0], center[1], z_top];
                    let r_params: Vec<f64> = (0..=qs)
                        .map(|j| {
                            conic_arc_u(th0 + (th1 - th0) * (j as f64) / (qs as f64), th0, th1)
                        })
                        .collect();
                    let net_top = conic_ruled_arc_net(
                        c_t, rt_r, rt_r, c_t, lt_r, lt_r, ax_x, ax_y, th0, th1, &r_params,
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "closed arc top net"))?;
                    let mut v_top = Vec::with_capacity(2 * (qs + 1));
                    let mut g_top = Vec::with_capacity(2 * (qs + 1));
                    for j in 0..=qs {
                        v_top.push(rt_s[j]);
                        g_top.push(if j < qs { EdgeGeom::Spline } else { seam_g });
                    }
                    for j in (0..=qs).rev() {
                        v_top.push(lt_s[j]);
                        g_top.push(if j > 0 { EdgeGeom::Spline } else { seam_g });
                    }
                    k.face_with_net(&v_top, &g_top, Some(net_top));

                    if has_flat_bottom {
                        let rf_r = if ccw {
                            rho + prof.flat_r
                        } else {
                            rho - prof.flat_r
                        };
                        let lf_r = if ccw {
                            rho - prof.flat_r
                        } else {
                            rho + prof.flat_r
                        };
                        let c_b = [center[0], center[1], c_flat_z0];
                        let net_bot = conic_ruled_arc_net(
                            c_b, lf_r, lf_r, c_b, rf_r, rf_r, ax_x, ax_y, th0, th1, &r_params,
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "closed arc bot net"))?;
                        let mut v_bot = Vec::with_capacity(2 * (qs + 1));
                        let mut g_bot = Vec::with_capacity(2 * (qs + 1));
                        for j in 0..=qs {
                            v_bot.push(lf_s[j]);
                            g_bot.push(if j < qs { EdgeGeom::Spline } else { seam_g });
                        }
                        for j in (0..=qs).rev() {
                            v_bot.push(rf_s[j]);
                            g_bot.push(if j > 0 { EdgeGeom::Spline } else { seam_g });
                        }
                        k.face_with_net(&v_bot, &g_bot, Some(net_bot));
                    }
                }
            }
            idx_seg += n_st;
        }
        let _ = (
            &right_fwd_verts,
            &right_fwd_geoms,
            &left_rev_verts,
            &left_rev_geoms,
        );
    }

    // 2) Vertical Cylindrical/Planar Side Walls & Bottom Corner Fillets/Bevels along segments
    let mut idx_base = 0usize;
    for (si, &seg) in segs.iter().enumerate() {
        let n_st = seg_steps[si];
        let seg_vids = |ring: &[usize]| -> Vec<usize> {
            (0..=n_st)
                .map(|j| {
                    let k_idx = idx_base + j;
                    if is_closed && k_idx == n_path_verts {
                        ring[0]
                    } else {
                        ring[k_idx]
                    }
                })
                .collect()
        };
        let rt = seg_vids(&right_top);
        let rc = seg_vids(&right_cyl);
        let rf = seg_vids(&right_flat);
        let lt = seg_vids(&left_top);
        let lc = seg_vids(&left_cyl);
        let lf = seg_vids(&left_flat);

        match seg {
            Seg2D::Line { p0, p1 } => {
                if has_cyl_wall {
                    let has_spline = !matches!(prof.kind, ProfileCornerKind::Flat)
                        || segs.iter().any(|s| matches!(s, Seg2D::Arc { .. }));
                    let vg = if has_spline {
                        EdgeGeom::Spline
                    } else {
                        EdgeGeom::Line
                    };
                    if has_spline {
                        let t_dir = seg.tan(0.0);
                        let nr = [t_dir[1], -t_dir[0]];
                        let rc0 = [
                            p0[0] + prof.radius * nr[0],
                            p0[1] + prof.radius * nr[1],
                            z_cyl_bot,
                        ];
                        let rc1 = [
                            p1[0] + prof.radius * nr[0],
                            p1[1] + prof.radius * nr[1],
                            z_cyl_bot,
                        ];
                        let rt0 = [rc0[0], rc0[1], z_top];
                        let rt1 = [rc1[0], rc1[1], z_top];
                        let lc0 = [
                            p0[0] - prof.radius * nr[0],
                            p0[1] - prof.radius * nr[1],
                            z_cyl_bot,
                        ];
                        let lc1 = [
                            p1[0] - prof.radius * nr[0],
                            p1[1] - prof.radius * nr[1],
                            z_cyl_bot,
                        ];
                        let lt0 = [lc0[0], lc0[1], z_top];
                        let lt1 = [lc1[0], lc1[1], z_top];
                        let net_r = RationalNet::from_parts(
                            1,
                            1,
                            bezier_knots(1),
                            bezier_knots(1),
                            vec![rc0, rc1, rt0, rt1],
                            vec![1.0; 4],
                            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        );
                        let net_l = RationalNet::from_parts(
                            1,
                            1,
                            bezier_knots(1),
                            bezier_knots(1),
                            vec![lc1, lc0, lt1, lt0],
                            vec![1.0; 4],
                            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        );
                        k.face_with_net(
                            &[rc[0], rc[1], rt[1], rt[0]],
                            &[EdgeGeom::Line, vg, EdgeGeom::Line, vg],
                            net_r,
                        );
                        k.face_with_net(
                            &[lc[1], lc[0], lt[0], lt[1]],
                            &[EdgeGeom::Line, vg, EdgeGeom::Line, vg],
                            net_l,
                        );
                    } else {
                        k.face(
                            &[rc[0], rc[1], rt[1], rt[0]],
                            &[EdgeGeom::Line, vg, EdgeGeom::Line, vg],
                        );
                        k.face(
                            &[lc[1], lc[0], lt[0], lt[1]],
                            &[EdgeGeom::Line, vg, EdgeGeom::Line, vg],
                        );
                    }
                }
                match prof.kind {
                    ProfileCornerKind::Flat => {}
                    ProfileCornerKind::Conical => {
                        if let Some(ref _keel) = keel_opt {
                            k.face(&[rf[0], rf[1], rc[1], rc[0]], &[EdgeGeom::Line; 4]);
                            k.face(&[lf[1], lf[0], lc[0], lc[1]], &[EdgeGeom::Line; 4]);
                        }
                    }
                    ProfileCornerKind::Toroidal { .. } | ProfileCornerKind::Spherical => {
                        let r_min = match prof.kind {
                            ProfileCornerKind::Toroidal { radius } => radius,
                            _ => prof.radius,
                        };
                        let t_dir = seg.tan(0.0);
                        let nr = [t_dir[1], -t_dir[0], 0.0];
                        let nl = [-nr[0], -nr[1], 0.0];
                        let q0 = [p0[0], p0[1], z_cyl_bot];
                        let q1 = [p1[0], p1[1], z_cyl_bot];
                        let c0_r = add(q0, scale(nr, prof.flat_r));
                        let c1_r = add(q1, scale(nr, prof.flat_r));
                        let c0_l = add(q0, scale(nl, prof.flat_r));
                        let c1_l = add(q1, scale(nl, prof.flat_r));

                        // Right fillet: meridian phi in [-pi/2, 0] in (nr, +Z) plane, swept along line c0_r -> c1_r!
                        // Wait: v = 0 -> phi_a (-pi/2), v = 1 -> phi_b (0). In conic_ruled_arc_net, `u` is angle along circle, `v` is 0..1 line!
                        // Check loop order of conic_ruled_arc_net(c0_r, r_min, r_min, c1_r, r_min, r_min, nr, Z, -pi/2, 0, v_phi_params)!
                        let mr0 = &corner_right_meridians[si];
                        let mr1 = &corner_right_meridians[si + 1];
                        let net_r = conic_ruled_arc_net(
                            c0_r,
                            r_min,
                            r_min,
                            c1_r,
                            r_min,
                            r_min,
                            nr,
                            ax_z,
                            phi_a,
                            phi_b,
                            &v_phi_params,
                        )
                        .ok_or_else(|| {
                            refuse(RefusalKind::Conditioning, "line right fillet net")
                        })?;
                        // Vertex loop for conic_ruled_arc_net:
                        // u=0..1 at v=0 (mr0[0..=qs]), v=0..1 at u=1 (rc[1]), u=1..0 at v=1 (mr1[qs..=0]), v=1..0 at u=0 (rf[0])!
                        let mut vr = Vec::with_capacity(2 * qs + 2);
                        let mut gr = Vec::with_capacity(2 * qs + 2);
                        for j in 0..=qs {
                            vr.push(mr0[j]);
                            gr.push(if j < qs {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        for j in (0..=qs).rev() {
                            vr.push(mr1[j]);
                            gr.push(if j > 0 {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        k.face_with_net(&vr, &gr, Some(net_r));

                        let ml0 = &corner_left_meridians[si];
                        let ml1 = &corner_left_meridians[si + 1];
                        let net_l = conic_ruled_arc_net(
                            c1_l,
                            r_min,
                            r_min,
                            c0_l,
                            r_min,
                            r_min,
                            nl,
                            ax_z,
                            phi_a,
                            phi_b,
                            &v_phi_params,
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "line left fillet net"))?;
                        let mut vl = Vec::with_capacity(2 * qs + 2);
                        let mut gl = Vec::with_capacity(2 * qs + 2);
                        for j in 0..=qs {
                            vl.push(ml1[j]);
                            gl.push(if j < qs {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        for j in (0..=qs).rev() {
                            vl.push(ml0[j]);
                            gl.push(if j > 0 {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        k.face_with_net(&vl, &gl, Some(net_l));
                    }
                }
            }
            Seg2D::Arc {
                center,
                radius: rho,
                th0,
                th1,
            } => {
                let ccw = th1 >= th0;
                // Wait: along `th0 -> th1`:
                // If ccw (th1 > th0), right normal N_R points OUTWARD (`+er`, radius = rho + w). Left normal N_L points INWARD (`-er`, radius = rho - w).
                // If !ccw (th1 < th0), right normal N_R points INWARD (`-er`, radius = rho - w). Left normal N_L points OUTWARD (`+er`, radius = rho + w).
                let r_right = if ccw {
                    rho + prof.radius
                } else {
                    rho - prof.radius
                };
                let r_left = if ccw {
                    rho - prof.radius
                } else {
                    rho + prof.radius
                };
                let c_bot = [center[0], center[1], z_cyl_bot];
                let c_top = [center[0], center[1], z_top];
                let r_params: Vec<f64> = (0..=qs)
                    .map(|j| conic_arc_u(th0 + (th1 - th0) * (j as f64) / (qs as f64), th0, th1))
                    .collect();

                if has_cyl_wall {
                    // Right wall (walked 0..qs at bot, qs..0 at top):
                    let net_rw = conic_ruled_arc_net(
                        c_bot, r_right, r_right, c_top, r_right, r_right, ax_x, ax_y, th0, th1,
                        &r_params,
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "arc right wall net"))?;
                    let mut vrw = Vec::with_capacity(2 * (qs + 1));
                    let mut grw = Vec::with_capacity(2 * (qs + 1));
                    for j in 0..=qs {
                        vrw.push(rc[j]);
                        grw.push(if j < qs {
                            EdgeGeom::Spline
                        } else {
                            EdgeGeom::Line
                        });
                    }
                    for j in (0..=qs).rev() {
                        vrw.push(rt[j]);
                        grw.push(if j > 0 {
                            EdgeGeom::Spline
                        } else {
                            EdgeGeom::Line
                        });
                    }
                    k.face_with_net(&vrw, &grw, Some(net_rw));

                    // Left wall (walked qs..0 at bot, 0..qs at top -> opposite th1 -> th0):
                    let net_lw = conic_ruled_arc_net(
                        c_bot,
                        r_left,
                        r_left,
                        c_top,
                        r_left,
                        r_left,
                        ax_x,
                        ax_y,
                        th1,
                        th0,
                        &r_params.iter().map(|&u| 1.0 - u).collect::<Vec<_>>(),
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "arc left wall net"))?;
                    let mut vlw = Vec::with_capacity(2 * (qs + 1));
                    let mut glw = Vec::with_capacity(2 * (qs + 1));
                    for j in (0..=qs).rev() {
                        vlw.push(lc[j]);
                        glw.push(if j > 0 {
                            EdgeGeom::Spline
                        } else {
                            EdgeGeom::Line
                        });
                    }
                    for j in 0..=qs {
                        vlw.push(lt[j]);
                        glw.push(if j < qs {
                            EdgeGeom::Spline
                        } else {
                            EdgeGeom::Line
                        });
                    }
                    k.face_with_net(&vlw, &glw, Some(net_lw));
                }

                match prof.kind {
                    ProfileCornerKind::Flat => {}
                    ProfileCornerKind::Conical => {
                        let c_tip = [center[0], center[1], z0];
                        let net_rb = conic_ruled_arc_net(
                            c_tip, rho, rho, c_bot, r_right, r_right, ax_x, ax_y, th0, th1,
                            &r_params,
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "arc right bevel"))?;
                        let mut vrb = Vec::with_capacity(2 * (qs + 1));
                        let mut grb = Vec::with_capacity(2 * (qs + 1));
                        for j in 0..=qs {
                            vrb.push(rf[j]);
                            grb.push(if j < qs {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        for j in (0..=qs).rev() {
                            vrb.push(rc[j]);
                            grb.push(if j > 0 {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        k.face_with_net(&vrb, &grb, Some(net_rb));

                        let net_lb = conic_ruled_arc_net(
                            c_tip,
                            rho,
                            rho,
                            c_bot,
                            r_left,
                            r_left,
                            ax_x,
                            ax_y,
                            th1,
                            th0,
                            &r_params.iter().map(|&u| 1.0 - u).collect::<Vec<_>>(),
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "arc left bevel"))?;
                        let mut vlb = Vec::with_capacity(2 * (qs + 1));
                        let mut glb = Vec::with_capacity(2 * (qs + 1));
                        for j in (0..=qs).rev() {
                            vlb.push(lf[j]);
                            glb.push(if j > 0 {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        for j in 0..=qs {
                            vlb.push(lc[j]);
                            glb.push(if j < qs {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        k.face_with_net(&vlb, &glb, Some(net_lb));
                    }
                    ProfileCornerKind::Toroidal { .. } | ProfileCornerKind::Spherical => {
                        let r_min = match prof.kind {
                            ProfileCornerKind::Toroidal { radius } => radius,
                            _ => prof.radius,
                        };
                        let r_flat_right = if ccw {
                            rho + prof.flat_r
                        } else {
                            rho - prof.flat_r
                        };
                        let r_flat_left = if ccw {
                            rho - prof.flat_r
                        } else {
                            rho + prof.flat_r
                        };
                        // For outer radius (rho + r): radial vector points OUT (`+e_r`), so r_maj = rho + r_flat and r_min > 0 (`+r_min`)!
                        // For inner radius (rho - r): radial vector in (c_bot) frame is STILL `+e_r`, with radius moving INWARD (`rho - r_flat` down to `rho - R`)!
                        // Wait: `r_maj + r_min * cos(phi)`: to go INWARD (`-r_min * cos(phi)`), negate `r_min` (`-r_min`) OR negate `(ax_x, ax_y)` with `th + pi`!
                        // Even cleaner: `r_signed = if outer { +r_min } else { -r_min }` with `ax_z` sign or `phi` negated!
                        // Wait: on outer, `r = r_flat + r_min * cos(phi)` (`phi in [-pi/2, 0] -> cos 0..1`), `z = z_cyl_bot + r_min * sin(phi)` (`sin -1..0`).
                        // On inner, `r = r_flat - r_min * cos(phi)` (`cos 0..1 -> rho - r_flat .. rho - R`), `z = z_cyl_bot + r_min * sin(phi)` (`-1..0`).
                        // With `ax_x_in = -ax_x, ax_y_in = -ax_y`, `r_maj_in = -(rho - r_flat)` wait no, keeping positive `r_min`:
                        // Just evaluate torus in frame `(e_r, Z)` vs `(-e_r, Z)`: if `s_in = -1.0`, use `(ax_x, ax_y)` with `r_min_signed` directly inside `exact_torus_or_sphere_quad_net`? No, check `rr = r_maj + r_min * rc_ctrl[j]`: that ALREADY works if we pass `r_min` for `outer` (`cos > 0`) vs negative `phi`? No, `sin(phi)` must still go `-1 -> 0` (bottom to cyl_z)! So only the **radial direction** flips: pass `-r_maj_neg`? Better: pass a signed radial `r_step_dir = if is_outer { r_min } else { -r_min }` — look! Let's support `radial_sign` or `r_maj_is_outer`: in `exact_torus_or_sphere_quad_net`, `rr = r_maj + r_rad_min * rc_ctrl[j]` and `zz = r_z_min * zs_ctrl[j]`! When `r_rad_min = -r_min` and `r_z_min = +r_min`, weights stay POSITIVE (`wu * wv > 0`) AND radius moves `r_flat -> r_flat - r_min` while `z` moves `z_cyl_bot - r_min -> z_cyl_bot`!!
                        let emit_torus_arc = |k: &mut AuthoredK,
                                              rf_v: &[usize],
                                              rc_v: &[usize],
                                              m_start: &[usize],
                                              m_end: &[usize],
                                              r_f: f64,
                                              r_rad: f64,
                                              t_a: f64,
                                              t_b: f64,
                                              u_p: &[f64],
                                              reverse_u: bool|
                         -> Result<(), Cause> {
                            // `u` along theta (t_a -> t_b), `v` along phi (-pi/2 -> 0: rf_v at v=0, rc_v at v=1).
                            let dth = t_b - t_a;
                            let wu_mid = (0.5 * dth.abs()).cos();
                            let wv_mid = (0.5 * (phi_b - phi_a).abs()).cos();
                            let th_m = 0.5 * (t_a + t_b);
                            let e_a = add(scale(ax_x, t_a.cos()), scale(ax_y, t_a.sin()));
                            let e_b = add(scale(ax_x, t_b.cos()), scale(ax_y, t_b.sin()));
                            let e_m = add(
                                scale(ax_x, th_m.cos() / wu_mid),
                                scale(ax_y, th_m.sin() / wu_mid),
                            );
                            let e_ctrl = [e_a, e_m, e_b];
                            let wu_ctrl = [1.0, wu_mid, 1.0];
                            let phi_m = 0.5 * (phi_a + phi_b);
                            let rc_ctrl = [phi_a.cos(), phi_m.cos() / wv_mid, phi_b.cos()];
                            let zs_ctrl = [phi_a.sin(), phi_m.sin() / wv_mid, phi_b.sin()];
                            let wv_ctrl = [1.0, wv_mid, 1.0];
                            let mut pts = Vec::with_capacity(9);
                            let mut wts = Vec::with_capacity(9);
                            for j in 0..3 {
                                let rr = r_f + r_rad * rc_ctrl[j];
                                let zz = r_min * zs_ctrl[j];
                                for i in 0..3 {
                                    pts.push(add(
                                        c_bot,
                                        add(scale(e_ctrl[i], rr), scale(ax_z, zz)),
                                    ));
                                    wts.push(wu_ctrl[i] * wv_ctrl[j]);
                                }
                            }
                            let nu = u_p.len();
                            let nv = v_phi_params.len();
                            let mut luv = Vec::with_capacity(2 * nu + 2 * (nv - 2));
                            for &u in u_p {
                                luv.push([u, 0.0]);
                            }
                            for &v in &v_phi_params[1..nv - 1] {
                                luv.push([1.0, v]);
                            }
                            for &u in u_p.iter().rev() {
                                luv.push([u, 1.0]);
                            }
                            for &v in v_phi_params[1..nv - 1].iter().rev() {
                                luv.push([0.0, v]);
                            }
                            let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
                            let net =
                                RationalNet::from_parts(2, 2, knots.clone(), knots, pts, wts, luv)
                                    .ok_or_else(|| {
                                        refuse(RefusalKind::Conditioning, "torus arc fillet net")
                                    })?;
                            let mut vs = Vec::with_capacity(2 * (qs + 1) + 2 * (qs - 1));
                            let mut gs = Vec::with_capacity(2 * (qs + 1) + 2 * (qs - 1));
                            if !reverse_u {
                                for s in 0..=qs {
                                    vs.push(rf_v[s]);
                                    gs.push(EdgeGeom::Spline);
                                }
                                for j in 1..qs {
                                    vs.push(m_end[j]);
                                    gs.push(EdgeGeom::Spline);
                                }
                                for s in (0..=qs).rev() {
                                    vs.push(rc_v[s]);
                                    gs.push(EdgeGeom::Spline);
                                }
                                for j in (1..qs).rev() {
                                    vs.push(m_start[j]);
                                    gs.push(EdgeGeom::Spline);
                                }
                            } else {
                                for s in (0..=qs).rev() {
                                    vs.push(rf_v[s]);
                                    gs.push(EdgeGeom::Spline);
                                }
                                for j in 1..qs {
                                    vs.push(m_start[j]);
                                    gs.push(EdgeGeom::Spline);
                                }
                                for s in 0..=qs {
                                    vs.push(rc_v[s]);
                                    gs.push(EdgeGeom::Spline);
                                }
                                for j in (1..qs).rev() {
                                    vs.push(m_end[j]);
                                    gs.push(EdgeGeom::Spline);
                                }
                            }
                            k.face_with_net(&vs, &gs, Some(net));
                            Ok(())
                        };

                        let mr0 = &corner_right_meridians[si];
                        let mr1 = &corner_right_meridians[si + 1];
                        emit_torus_arc(
                            &mut k,
                            &rf,
                            &rc,
                            mr0,
                            mr1,
                            r_flat_right,
                            if ccw { r_min } else { -r_min },
                            th0,
                            th1,
                            &r_params,
                            false,
                        )?;

                        let ml0 = &corner_left_meridians[si];
                        let ml1 = &corner_left_meridians[si + 1];
                        let r_params_rev: Vec<f64> = r_params.iter().map(|&u| 1.0 - u).collect();
                        emit_torus_arc(
                            &mut k,
                            &lf,
                            &lc,
                            ml0,
                            ml1,
                            r_flat_left,
                            if ccw { -r_min } else { r_min },
                            th1,
                            th0,
                            &r_params_rev,
                            true,
                        )?;
                    }
                }
            }
        }
        idx_base += n_st;
    }

    // 3) Open contour semicircular end caps (split into two 90-degree quadrants each!)
    if let Some((ref cap_start, ref cap_end, th_start0, th_start1)) = open_caps {
        let mut emit_half_cap = |cap: &CapRings,
                                 xy_ctr: [f64; 2],
                                 th0_cap: f64,
                                 m_left: Option<&[usize]>,
                                 m_right: Option<&[usize]>|
         -> Result<(), Cause> {
            let c_bot = [xy_ctr[0], xy_ctr[1], z_cyl_bot];
            let c_top = [xy_ctr[0], xy_ctr[1], z_top];
            let quarter = std::f64::consts::FRAC_PI_2;
            for q in 0..2usize {
                let qa = q * qs;
                let qb = (q + 1) * qs;
                let th_a = th0_cap + (q as f64) * quarter;
                let th_b = th_a + quarter;
                if has_cyl_wall {
                    let net_w = conic_ruled_arc_net(
                        c_bot,
                        prof.radius,
                        prof.radius,
                        c_top,
                        prof.radius,
                        prof.radius,
                        ax_x,
                        ax_y,
                        th_a,
                        th_b,
                        &u_arc_params,
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "end cap wall net"))?;
                    let mut vw = Vec::with_capacity(2 * (qs + 1));
                    let mut gw = Vec::with_capacity(2 * (qs + 1));
                    for s in qa..=qb {
                        vw.push(cap.cyl[s]);
                        gw.push(if s < qb {
                            EdgeGeom::Spline
                        } else {
                            EdgeGeom::Line
                        });
                    }
                    for s in (qa..=qb).rev() {
                        vw.push(cap.top[s]);
                        gw.push(if s > qa {
                            EdgeGeom::Spline
                        } else {
                            EdgeGeom::Line
                        });
                    }
                    k.face_with_net(&vw, &gw, Some(net_w));
                }

                match prof.kind {
                    ProfileCornerKind::Flat => {}
                    ProfileCornerKind::Conical => {
                        let net_c = conic_ruled_arc_pole_net(
                            z0,
                            z_cyl_bot,
                            prof.radius,
                            true,
                            ax_x,
                            ax_y,
                            th_b,
                            th_a,
                            &u_arc_params,
                        )
                        .and_then(|n| {
                            n.map_points(&|p: P3| [p[0] + xy_ctr[0], p[1] + xy_ctr[1], p[2]])
                        })
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "end cap cone net"))?;
                        let mut vc = Vec::with_capacity(qs + 2);
                        let mut gc = Vec::with_capacity(qs + 2);
                        vc.push(cap.flat[0]);
                        gc.push(EdgeGeom::Line);
                        for s in qa..=qb {
                            vc.push(cap.cyl[s]);
                            gc.push(if s < qb {
                                EdgeGeom::Spline
                            } else {
                                EdgeGeom::Line
                            });
                        }
                        k.face_with_net(&vc, &gc, Some(net_c));
                    }
                    ProfileCornerKind::Toroidal { radius: r_c } => {
                        let net_t = exact_torus_or_sphere_quad_net(
                            c_bot,
                            ax_x,
                            ax_y,
                            ax_z,
                            prof.flat_r,
                            r_c,
                            th_a,
                            th_b,
                            phi_a,
                            phi_b,
                            &u_arc_params,
                            &v_phi_params,
                            false,
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "end cap torus net"))?;
                        // `m_0` (at q=0 is m_left, at q=1 is seam_mid); `m_1` (at q=0 is seam_mid, at q=1 is m_right).
                        let m0_slice: &[usize] = if q == 0 {
                            m_left
                                .ok_or_else(|| refuse(RefusalKind::Conditioning, "left meridian"))?
                        } else {
                            &cap.seam_mid
                        };
                        let m1_slice: &[usize] = if q == 0 {
                            &cap.seam_mid
                        } else {
                            m_right.ok_or_else(|| {
                                refuse(RefusalKind::Conditioning, "right meridian")
                            })?
                        };
                        let mut vt = Vec::with_capacity(2 * (qs + 1) + 2 * (qs - 1));
                        let mut gt = Vec::with_capacity(2 * (qs + 1) + 2 * (qs - 1));
                        for s in qa..=qb {
                            vt.push(cap.flat[s]);
                            gt.push(EdgeGeom::Spline);
                        }
                        for j in 0..qs - 1 {
                            let mv = if q == 0 { m1_slice[j] } else { m1_slice[j + 1] };
                            vt.push(mv);
                            gt.push(EdgeGeom::Spline);
                        }
                        for s in (qa..=qb).rev() {
                            vt.push(cap.cyl[s]);
                            gt.push(EdgeGeom::Spline);
                        }
                        for j in (0..qs - 1).rev() {
                            let mv = if q == 0 { m0_slice[j + 1] } else { m0_slice[j] };
                            vt.push(mv);
                            gt.push(EdgeGeom::Spline);
                        }
                        k.face_with_net(&vt, &gt, Some(net_t));
                    }
                    ProfileCornerKind::Spherical => {
                        let net_s = exact_torus_or_sphere_quad_net(
                            c_bot,
                            ax_x,
                            ax_y,
                            ax_z,
                            0.0,
                            prof.radius,
                            th_a,
                            th_b,
                            phi_a,
                            phi_b,
                            &u_arc_params,
                            &v_phi_params,
                            true,
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "end cap sphere net"))?;
                        let m0_slice: &[usize] = if q == 0 {
                            m_left
                                .ok_or_else(|| refuse(RefusalKind::Conditioning, "left meridian"))?
                        } else {
                            &cap.seam_mid
                        };
                        let m1_slice: &[usize] = if q == 0 {
                            &cap.seam_mid
                        } else {
                            m_right.ok_or_else(|| {
                                refuse(RefusalKind::Conditioning, "right meridian")
                            })?
                        };
                        let mut vs = Vec::with_capacity(3 * qs);
                        let mut gs = Vec::with_capacity(3 * qs);
                        vs.push(cap.flat[0]);
                        gs.push(EdgeGeom::Spline);
                        for j in 0..qs - 1 {
                            let mv = if q == 0 { m1_slice[j] } else { m1_slice[j + 1] };
                            vs.push(mv);
                            gs.push(EdgeGeom::Spline);
                        }
                        for s in (qa..=qb).rev() {
                            vs.push(cap.cyl[s]);
                            gs.push(EdgeGeom::Spline);
                        }
                        for j in (0..qs - 1).rev() {
                            let mv = if q == 0 { m0_slice[j + 1] } else { m0_slice[j] };
                            vs.push(mv);
                            gs.push(EdgeGeom::Spline);
                        }
                        k.face_with_net(&vs, &gs, Some(net_s));
                    }
                }
            }
            Ok(())
        };

        let last_m = corner_right_meridians.len().saturating_sub(1);
        let (xy0, _) = path_stations[0];
        let (xy1, _) = path_stations[n_path_verts - 1];
        emit_half_cap(
            cap_start,
            xy0,
            th_start0,
            corner_left_meridians.first().map(Vec::as_slice),
            corner_right_meridians.first().map(Vec::as_slice),
        )?;
        emit_half_cap(
            cap_end,
            xy1,
            th_start1,
            corner_right_meridians.get(last_m).map(Vec::as_slice),
            corner_left_meridians.get(last_m).map(Vec::as_slice),
        )?;
    }

    finalize_authored_k(k)
}

// ---------------------------------------------------------------------------
// Path B: Slanted 3D Line BallEnd Single Watertight Minkowski Envelope
// ---------------------------------------------------------------------------

/// Builds a single watertight `LeafSolid` for a slanted 3D linear move `p0 -> p1`
/// of a vertical `BallEnd` cutter (`radius`, `height`).
fn build_ball_end_3d_line(
    p0: P3,
    p1: P3,
    radius: f64,
    height: f64,
) -> Result<(LeafSolid, f64), Cause> {
    let (lo, hi) = if p1[2] >= p0[2] { (p0, p1) } else { (p1, p0) };
    let d = sub(hi, lo);
    let l_xy = d[0].hypot(d[1]);
    let dz = d[2];
    if dz <= TOL_REL_12 * radius || l_xy <= TOL_REL_12 * radius {
        // Pure horizontal or pure vertical already handled upstream; guard here cleanly.
        if dz <= TOL_REL_12 * radius {
            let leaf = build_horizontal_contour_leaf(
                CutterProfile {
                    radius,
                    height,
                    flat_r: 0.0,
                    cyl_z: radius,
                    kind: ProfileCornerKind::Spherical,
                },
                lo[2],
                &[Seg2D::Line {
                    p0: [lo[0], lo[1]],
                    p1: [hi[0], hi[1]],
                }],
                false,
            )?;
            return Ok((leaf, 0.0));
        }
        let s0 = add(lo, [0.0, 0.0, radius]);
        let s1 = add(hi, [0.0, 0.0, radius]);
        if (height - radius).abs() <= TOL_REL_12 * radius {
            return Ok((build_capsule_authored(s0, s1, radius)?, 0.0));
        }
    }

    let u_xy = [d[0] / l_xy, d[1] / l_xy, 0.0];
    let w_xy = [-u_xy[1], u_xy[0], 0.0];
    let ax_z = [0.0, 0.0, 1.0];
    let s0 = add(lo, [0.0, 0.0, radius]);
    let s1 = add(hi, [0.0, 0.0, radius]);
    let t0 = add(lo, [0.0, 0.0, height]);
    let t1 = add(hi, [0.0, 0.0, height]);
    let has_shank = height > radius + TOL_REL_12 * radius;

    let qs = 4usize;
    let n_ang = 4 * qs; // 16 sectors of 22.5 deg starting at theta = -pi/2 (`-w_xy`)
    let mut thetas = Vec::with_capacity(n_ang);
    for i in 0..n_ang {
        thetas.push(
            -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * (i as f64) / (n_ang as f64),
        );
    }

    let alpha_g = |th: f64| -> f64 {
        let c = th.cos();
        if c >= 0.0 { (-l_xy * c).atan2(dz) } else { 0.0 }
    };
    let sph_pt = |c: P3, th: f64, ph: f64| -> P3 {
        let er = add(scale(u_xy, th.cos()), scale(w_xy, th.sin()));
        add(
            c,
            add(scale(er, radius * ph.cos()), scale(ax_z, radius * ph.sin())),
        )
    };

    let mut k = AuthoredK::default();
    let v_south = k.vertex(add(s0, [0.0, 0.0, -radius]));
    let n_bot_bands = 4usize;
    let n_front_bands = 4usize;
    let mut bot_rings: Vec<Vec<usize>> = (0..n_bot_bands - 1)
        .map(|_| Vec::with_capacity(n_ang))
        .collect();
    let mut front_int_rings: Vec<Vec<usize>> = (0..n_front_bands - 1)
        .map(|_| Vec::with_capacity(2 * qs + 1))
        .collect();
    let mut bound0 = Vec::with_capacity(n_ang);
    let mut g1_front = Vec::with_capacity(2 * qs + 1);
    let mut s1_eq = Vec::with_capacity(n_ang);
    let mut t0_rear = Vec::with_capacity(n_ang);
    let mut t1_ring = Vec::with_capacity(n_ang);

    for i in 0..n_ang {
        let th = thetas[i];
        let ag = alpha_g(th);
        for band in 1..n_bot_bands {
            let ph = -std::f64::consts::FRAC_PI_2
                + ((band as f64) / (n_bot_bands as f64)) * (ag + std::f64::consts::FRAC_PI_2);
            bot_rings[band - 1].push(k.vertex(sph_pt(s0, th, ph)));
        }
        let b0 = k.vertex(sph_pt(s0, th, ag));
        bound0.push(b0);
        let eq1 = k.vertex(sph_pt(s1, th, 0.0));
        s1_eq.push(eq1);
        let top1 = if has_shank {
            let er = add(scale(u_xy, th.cos()), scale(w_xy, th.sin()));
            k.vertex(add(t1, scale(er, radius)))
        } else {
            eq1
        };
        t1_ring.push(top1);

        if i <= 2 * qs {
            if i == 0 || i == 2 * qs {
                g1_front.push(eq1);
                for ring in &mut front_int_rings {
                    ring.push(eq1);
                }
            } else {
                g1_front.push(k.vertex(sph_pt(s1, th, ag)));
                for (band_idx, ring) in front_int_rings.iter_mut().enumerate() {
                    let frac = 1.0 - ((band_idx + 1) as f64) / (n_front_bands as f64);
                    ring.push(k.vertex(sph_pt(s1, th, frac * ag)));
                }
            }
        }
        let top0 = if i == 0 {
            if has_shank {
                let er = add(scale(u_xy, th.cos()), scale(w_xy, th.sin()));
                k.vertex(add(t0, scale(er, radius)))
            } else {
                b0
            }
        } else if i >= 2 * qs {
            if has_shank {
                let er = add(scale(u_xy, th.cos()), scale(w_xy, th.sin()));
                k.vertex(add(t0, scale(er, radius)))
            } else {
                b0
            }
        } else {
            usize::MAX
        };
        t0_rear.push(top0);
    }

    let mut worst_eta = 0.0_f64;

    // Adaptive degree-(5, 5) B-spline patch: single-span `6x6` when accurate, multispan otherwise.
    let fit_quad_patch =
        |eval: &dyn Fn(f64, f64) -> P3, pole_at_v0: bool| -> Option<(RationalNet, f64)> {
            let deg = 5usize;
            let loop_uv = if pole_at_v0 {
                vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
            } else {
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
            };
            let target_eta = 0.25 * TOL_REL_8 * radius;
            let mut nu = 1usize;
            let mut nv = 1usize;
            loop {
                let (ku, kv, pts, wts, _) = fit_cheb5_multispan_surface(eval, nu, nv);
                let mut eta = 0.0_f64;
                let chk = 3usize;
                for iv in 0..nv {
                    for j in 0..=chk {
                        let v = ((iv as f64) + (j as f64) / (chk as f64)) / (nv as f64);
                        for iu in 0..nu {
                            for i in 0..=chk {
                                let u = ((iu as f64) + (i as f64) / (chk as f64)) / (nu as f64);
                                let p_n = eval_cheb5_multi_u(&ku, &kv, &pts, nv, u, v);
                                eta = eta.max(norm(sub(p_n, eval(u, v))));
                            }
                        }
                    }
                }
                if eta <= target_eta || (nu >= 16 && nv >= 16) {
                    let net = if pole_at_v0 {
                        RationalNet::from_parts_with_pole(
                            deg,
                            deg,
                            ku,
                            kv,
                            pts,
                            wts,
                            loop_uv,
                            0,
                            [1.0, 0.0],
                        )?
                    } else {
                        RationalNet::from_parts(deg, deg, ku, kv, pts, wts, loop_uv)?
                    };
                    return Some((net, eta));
                }
                if nu < 16 {
                    nu *= 2;
                } else {
                    nv *= 2;
                }
            }
        };

    // 1) Bottom hemisphere at S0 around v_south (polar triangles + 3 upper 4-gon bands).
    for i in 0..n_ang {
        let inx = (i + 1) % n_ang;
        let th_a = thetas[i];
        let th_b = thetas[i] + std::f64::consts::TAU / (n_ang as f64);
        let eval_pole = |u: f64, v: f64| -> P3 {
            let th = th_a + u * (th_b - th_a);
            let ag = alpha_g(th);
            let ph_end = -std::f64::consts::FRAC_PI_2
                + (1.0 / (n_bot_bands as f64)) * (ag + std::f64::consts::FRAC_PI_2);
            let ph = -std::f64::consts::FRAC_PI_2 + v * (ph_end + std::f64::consts::FRAC_PI_2);
            sph_pt(s0, th, ph)
        };
        let (net_p, eta_p) = fit_quad_patch(&eval_pole, true)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d pole net"))?;
        worst_eta = worst_eta.max(eta_p);
        k.face_with_net(
            &[v_south, bot_rings[0][inx], bot_rings[0][i]],
            &[EdgeGeom::Spline; 3],
            Some(net_p),
        );

        for band in 1..n_bot_bands {
            let lo_ring = &bot_rings[band - 1];
            let hi_ring = if band + 1 == n_bot_bands {
                &bound0
            } else {
                &bot_rings[band]
            };
            let t0_b = (band as f64) / (n_bot_bands as f64);
            let t1_b = ((band + 1) as f64) / (n_bot_bands as f64);
            let eval_band = |u: f64, v: f64| -> P3 {
                let th = th_a + u * (th_b - th_a);
                let ag = alpha_g(th);
                let span = ag + std::f64::consts::FRAC_PI_2;
                let ph0 = -std::f64::consts::FRAC_PI_2 + t0_b * span;
                let ph1 = -std::f64::consts::FRAC_PI_2 + t1_b * span;
                let ph = ph0 + v * (ph1 - ph0);
                sph_pt(s0, th, ph)
            };
            let (net_b, eta_b) = fit_quad_patch(&eval_band, false)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d bot band net"))?;
            worst_eta = worst_eta.max(eta_b);
            k.face_with_net(
                &[lo_ring[i], lo_ring[inx], hi_ring[inx], hi_ring[i]],
                &[EdgeGeom::Spline; 4],
                Some(net_b),
            );
        }
    }

    // 2) Front Canal Strip & Front-Upper Ball Strip (`i = 0..2*qs`).
    for i in 0..2 * qs {
        let th_a = thetas[i];
        let th_b = thetas[i + 1];
        let eval_canal = |u: f64, v: f64| -> P3 {
            let th = th_a + u * (th_b - th_a);
            let ag = alpha_g(th);
            let p_a = sph_pt(s0, th, ag);
            let p_b = sph_pt(s1, th, ag);
            add(p_a, scale(sub(p_b, p_a), v))
        };
        let (net_c, eta_c) = fit_quad_patch(&eval_canal, false)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d canal net"))?;
        worst_eta = worst_eta.max(eta_c);
        k.face_with_net(
            &[bound0[i], bound0[i + 1], g1_front[i + 1], g1_front[i]],
            &[
                EdgeGeom::Spline,
                EdgeGeom::Line,
                EdgeGeom::Spline,
                EdgeGeom::Line,
            ],
            Some(net_c),
        );

        // Front-upper ball strip between g1_front and s1_eq, banded in latitude so every patch <= 11.25 deg:
        for band in 0..n_front_bands {
            let frac_hi = 1.0 - (band as f64) / (n_front_bands as f64);
            let frac_lo = 1.0 - ((band + 1) as f64) / (n_front_bands as f64);
            let hi_ring = if band == 0 {
                &g1_front
            } else {
                &front_int_rings[band - 1]
            };
            let lo_ring = if band + 1 == n_front_bands {
                &s1_eq
            } else {
                &front_int_rings[band]
            };
            if i == 0 {
                let eval_tri = |u: f64, v: f64| -> P3 {
                    let th = th_a + v * (th_b - th_a);
                    let ag = alpha_g(th);
                    let ph = (frac_lo + u * (frac_hi - frac_lo)) * ag;
                    sph_pt(s1, th, ph)
                };
                let (net_t, eta_t) = fit_quad_patch(&eval_tri, true)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d front-up pole0"))?;
                worst_eta = worst_eta.max(eta_t);
                k.face_with_net(
                    &[g1_front[0], hi_ring[1], lo_ring[1]],
                    &[EdgeGeom::Spline, EdgeGeom::Spline, EdgeGeom::Spline],
                    Some(net_t),
                );
            } else if i + 1 == 2 * qs {
                let eval_tri = |u: f64, v: f64| -> P3 {
                    let th = th_b - v * (th_b - th_a);
                    let ag = alpha_g(th);
                    let ph = (frac_hi + u * (frac_lo - frac_hi)) * ag;
                    sph_pt(s1, th, ph)
                };
                let (net_t, eta_t) = fit_quad_patch(&eval_tri, true)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d front-up pole1"))?;
                worst_eta = worst_eta.max(eta_t);
                k.face_with_net(
                    &[g1_front[i + 1], lo_ring[i], hi_ring[i]],
                    &[EdgeGeom::Spline, EdgeGeom::Spline, EdgeGeom::Spline],
                    Some(net_t),
                );
            } else {
                let eval_up = |u: f64, v: f64| -> P3 {
                    let th = th_a + u * (th_b - th_a);
                    let ag = alpha_g(th);
                    let ph = (frac_hi + v * (frac_lo - frac_hi)) * ag;
                    sph_pt(s1, th, ph)
                };
                let (net_u, eta_u) = fit_quad_patch(&eval_up, false)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d front-up quad"))?;
                worst_eta = worst_eta.max(eta_u);
                k.face_with_net(
                    &[hi_ring[i], hi_ring[i + 1], lo_ring[i + 1], lo_ring[i]],
                    &[
                        EdgeGeom::Spline,
                        EdgeGeom::Spline,
                        EdgeGeom::Spline,
                        EdgeGeom::Spline,
                    ],
                    Some(net_u),
                );
            }
        }
    }

    // 3) Shank cylinders, Side Parallelograms, and Rear Top-Rim Oblique Strip
    let u2 = vec![0.0, 1.0];
    if has_shank {
        // Two side parallelograms at `i = 0` (`-w_xy`) and `i = 2*qs` (`+w_xy`).
        let th_0 = thetas[0];
        let er_0 = add(scale(u_xy, th_0.cos()), scale(w_xy, th_0.sin()));
        emit_planar_spline_face(
            &mut k,
            &[bound0[0], g1_front[0], t1_ring[0], t0_rear[0]],
            &[
                sph_pt(s0, th_0, alpha_g(th_0)),
                sph_pt(s1, th_0, 0.0),
                add(t1, scale(er_0, radius)),
                add(t0, scale(er_0, radius)),
            ],
            &[
                EdgeGeom::Line,
                EdgeGeom::Spline,
                EdgeGeom::Line,
                EdgeGeom::Line,
            ],
        )?;
        let th_q = thetas[2 * qs];
        let er_q = add(scale(u_xy, th_q.cos()), scale(w_xy, th_q.sin()));
        emit_planar_spline_face(
            &mut k,
            &[
                bound0[2 * qs],
                t0_rear[2 * qs],
                t1_ring[2 * qs],
                g1_front[2 * qs],
            ],
            &[
                sph_pt(s0, th_q, alpha_g(th_q)),
                add(t0, scale(er_q, radius)),
                add(t1, scale(er_q, radius)),
                sph_pt(s1, th_q, 0.0),
            ],
            &[
                EdgeGeom::Line,
                EdgeGeom::Line,
                EdgeGeom::Spline,
                EdgeGeom::Line,
            ],
        )?;

        // Front shank at S1 (`i = 0..2*qs`)
        for i in 0..2 * qs {
            let net = conic_ruled_arc_net(
                s1,
                radius,
                radius,
                t1,
                radius,
                radius,
                u_xy,
                w_xy,
                thetas[i],
                thetas[i + 1],
                &u2,
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d front shank net"))?;
            let side_v = if i == 0 || i + 1 == 2 * qs {
                EdgeGeom::Spline
            } else {
                EdgeGeom::Line
            };
            k.face_with_net(
                &[s1_eq[i], s1_eq[i + 1], t1_ring[i + 1], t1_ring[i]],
                &[EdgeGeom::Spline, side_v, EdgeGeom::Spline, side_v],
                Some(net),
            );
        }

        // Rear shank at S0 (`i = 2*qs..n_ang`)
        for i in 2 * qs..n_ang {
            let inx = (i + 1) % n_ang;
            let th_a = thetas[i];
            let th_b = thetas[i] + std::f64::consts::TAU / (n_ang as f64);
            let net = conic_ruled_arc_net(
                s0, radius, radius, t0, radius, radius, u_xy, w_xy, th_a, th_b, &u2,
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d rear shank net"))?;
            k.face_with_net(
                &[bound0[i], bound0[inx], t0_rear[inx], t0_rear[i]],
                &[
                    EdgeGeom::Spline,
                    EdgeGeom::Line,
                    EdgeGeom::Spline,
                    EdgeGeom::Line,
                ],
                Some(net),
            );
        }
    }

    // Rear Top-Rim Oblique Strip (`i = 2*qs..n_ang`): from T0 to T1.
    for i in 2 * qs..n_ang {
        let inx = (i + 1) % n_ang;
        let th_a = thetas[i];
        let th_b = thetas[i] + std::f64::consts::TAU / (n_ang as f64);
        let net = conic_ruled_arc_net(
            t0, radius, radius, t1, radius, radius, u_xy, w_xy, th_a, th_b, &u2,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d top rim oblique net"))?;
        k.face_with_net(
            &[t0_rear[i], t0_rear[inx], t1_ring[inx], t1_ring[i]],
            &[
                EdgeGeom::Spline,
                EdgeGeom::Line,
                EdgeGeom::Spline,
                EdgeGeom::Line,
            ],
            Some(net),
        );
    }

    // Top Disk at T1: exact carried conic pole-fan sectors around `t1`.
    let v_t1 = k.vertex(t1);
    for i in 0..n_ang {
        let inx = (i + 1) % n_ang;
        let th_a = thetas[i];
        let th_b = thetas[i] + std::f64::consts::TAU / (n_ang as f64);
        let th_m = 0.5 * (th_a + th_b);
        let w_m = (0.5 * (th_b - th_a)).cos();
        let er_a = add(scale(u_xy, th_a.cos()), scale(w_xy, th_a.sin()));
        let er_m = add(scale(u_xy, th_m.cos()), scale(w_xy, th_m.sin()));
        let er_b = add(scale(u_xy, th_b.cos()), scale(w_xy, th_b.sin()));
        let r_a = add(t1, scale(er_a, radius));
        let r_m = add(t1, scale(er_m, radius / w_m));
        let r_b = add(t1, scale(er_b, radius));
        let net = RationalNet::from_parts_with_pole(
            2,
            1,
            bezier_knots(2),
            bezier_knots(1),
            vec![t1, t1, t1, r_a, r_m, r_b],
            vec![1.0, w_m, 1.0, 1.0, w_m, 1.0],
            vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
            0,
            [1.0, 0.0],
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball3d top disk pole net"))?;
        k.face_with_net(
            &[v_t1, t1_ring[i], t1_ring[inx]],
            &[EdgeGeom::Line, EdgeGeom::Spline, EdgeGeom::Line],
            Some(net),
        );
    }

    let leaf = finalize_authored_k(k)?;
    Ok((leaf, worst_eta))
}

// ---------------------------------------------------------------------------
// Path C: General Coalesced Multi-Move Dispatcher (with batch_tool_indices)
// ---------------------------------------------------------------------------

fn move_envelope(id: u32, prof: CutterProfile, mv: &CncMoveSpec) -> ToolEnvelope {
    let (mut mn, mut mx) = match *mv {
        CncMoveSpec::Line { from, to } => (
            [from[0].min(to[0]), from[1].min(to[1]), from[2].min(to[2])],
            [from[0].max(to[0]), from[1].max(to[1]), from[2].max(to[2])],
        ),
        CncMoveSpec::Arc {
            from,
            to,
            center,
            normal: _,
            ccw: _,
        } => {
            let r_arc = norm(sub(from, center)).max(norm(sub(to, center)));
            (
                [center[0] - r_arc, center[1] - r_arc, from[2].min(to[2])],
                [center[0] + r_arc, center[1] + r_arc, from[2].max(to[2])],
            )
        }
    };
    mn[0] -= prof.radius;
    mn[1] -= prof.radius;
    mx[0] += prof.radius;
    mx[1] += prof.radius;
    mx[2] += prof.height;
    ToolEnvelope {
        id,
        min: mn,
        max: mx,
    }
}

fn coalesce_moves(moves: &[CncMoveSpec], scale_ref: f64) -> Vec<CncMoveSpec> {
    let tol = TOL_REL_9 * scale_ref.max(f64::MIN_POSITIVE);
    let mut out: Vec<CncMoveSpec> = Vec::with_capacity(moves.len());
    for mv in moves {
        match (out.last_mut(), mv) {
            (
                Some(CncMoveSpec::Line {
                    from: prev_a,
                    to: prev_b,
                }),
                CncMoveSpec::Line {
                    from: cur_a,
                    to: cur_b,
                },
            ) => {
                if norm(sub(*prev_b, *cur_a)) <= tol {
                    let d1 = sub(*prev_b, *prev_a);
                    let d2 = sub(*cur_b, *cur_a);
                    if let (Some(u1), Some(u2)) = (unit(d1), unit(d2)) {
                        if dot(u1, u2) >= 1.0 - TOL_REL_10 {
                            *prev_b = *cur_b;
                            continue;
                        }
                    } else if norm(d2) <= tol {
                        continue;
                    }
                }
                out.push(mv.clone());
            }
            _ => out.push(mv.clone()),
        }
    }
    out
}

fn build_stationary_or_plunge_cutter(
    prof: CutterProfile,
    xy: [f64; 2],
    z_min: f64,
    z_max: f64,
) -> Result<LeafSolid, Cause> {
    let extra_z = (z_max - z_min).max(0.0);
    let total_prof = CutterProfile {
        height: prof.height + extra_z,
        ..prof
    };
    let segs = cutter_meridian_segs(total_prof);
    let ax_x = [1.0, 0.0, 0.0];
    let ax_y = [0.0, 1.0, 0.0];
    let ax_z = [0.0, 0.0, 1.0];
    build_lathe_revolve_local(
        [xy[0], xy[1], z_min],
        ax_x,
        ax_y,
        ax_z,
        &segs,
        std::f64::consts::TAU,
    )
}

fn build_single_3d_line_move(
    cutter: &CncCutterSpec,
    prof: CutterProfile,
    from: P3,
    to: P3,
) -> Result<SolidSweepOutput, Cause> {
    let d = sub(to, from);
    let len = norm(d);
    if len <= TOL_REL_12 * prof.radius {
        let leaf = build_stationary_or_plunge_cutter(prof, [from[0], from[1]], from[2], from[2])?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    let l_xy = d[0].hypot(d[1]);
    if l_xy <= TOL_REL_11 * len {
        // Pure vertical plunge/retract: exact axisymmetric solid over `[z_min, z_max + H]`.
        let leaf = build_stationary_or_plunge_cutter(
            prof,
            [from[0], from[1]],
            from[2].min(to[2]),
            from[2].max(to[2]),
        )?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    if d[2].abs() <= TOL_REL_11 * len {
        // Exact horizontal line move via Path A!
        let leaf = build_horizontal_contour_leaf(
            prof,
            from[2],
            &[Seg2D::Line {
                p0: [from[0], from[1]],
                p1: [to[0], to[1]],
            }],
            false,
        )?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    match *cutter {
        CncCutterSpec::FlatEnd { radius, height } => {
            build_cylinder_translation(from, [0.0, 0.0, 1.0], radius, height, d)
        }
        CncCutterSpec::BallEnd { radius, height } => {
            let (leaf, eta) = build_ball_end_3d_line(from, to, radius, height.max(radius))?;
            let mut grade = ConstructionGrade::CERTIFIED;
            let mut residuals = Vec::new();
            if eta > 0.0 {
                record_fitted_grade(
                    &mut grade,
                    &mut residuals,
                    "cnc_sweep.ball_3d_line",
                    eta,
                    radius,
                );
            }
            Ok(SolidSweepOutput {
                leaves: vec![leaf],
                grade,
                residuals,
            })
        }
        CncCutterSpec::BullNose { .. } | CncCutterSpec::Drill { .. } => {
            let segs = cutter_meridian_segs(prof);
            build_revolved_translation(from, [0.0, 0.0, 1.0], &segs, d)
        }
    }
}

/// Public entry point for realizing [`SolidSweepSpec::Cnc3Axis`].
pub(crate) fn build_cnc_3axis_with_grade(
    cutter: &CncCutterSpec,
    moves: &[CncMoveSpec],
) -> Result<SolidSweepOutput, Cause> {
    if moves.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "cnc sweep requires at least one move",
        ));
    }
    let prof = parse_cutter_profile(cutter)?;

    let mut scale_ref = prof.radius;
    for mv in moves {
        match *mv {
            CncMoveSpec::Line { from, to } => {
                scale_ref = scale_ref.max(norm(sub(to, from)));
            }
            CncMoveSpec::Arc { from, center, .. } => {
                scale_ref = scale_ref.max(norm(sub(from, center)));
            }
        }
    }
    let coalesced = coalesce_moves(moves, scale_ref);

    // Path A: single continuous non-self-intersecting G^1 horizontal contour -> single CERTIFIED AuthoredK!
    if let Some((z0, segs, is_closed)) = try_parse_horizontal_g1_contour(prof, &coalesced) {
        let leaf = build_horizontal_contour_leaf(prof, z0, &segs, is_closed)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    // Path C: deterministic envelope batching + per-move exact / bounded realization.
    let envelopes: Vec<ToolEnvelope> = coalesced
        .iter()
        .enumerate()
        .map(|(i, mv)| move_envelope(i as u32, prof, mv))
        .collect();
    let plan = batch_tool_indices(&envelopes);

    let mut leaves = Vec::new();
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();

    for group in plan.groups {
        for id in group {
            let mv = &coalesced[id as usize];
            match *mv {
                CncMoveSpec::Line { from, to } => {
                    let sub_out = build_single_3d_line_move(cutter, prof, from, to)?;
                    grade.join_grade(&sub_out.grade);
                    residuals.extend(sub_out.residuals);
                    leaves.extend(sub_out.leaves);
                }
                CncMoveSpec::Arc {
                    from,
                    to,
                    center,
                    normal,
                    ccw,
                } => {
                    let nu = unit(normal)
                        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "cnc arc normal"))?;
                    if nu[0].abs() <= TOL_REL_6
                        && nu[1].abs() <= TOL_REL_6
                        && (from[2] - to[2]).abs() <= TOL_REL_8 * scale_ref
                        && (from[2] - center[2]).abs() <= TOL_REL_8 * scale_ref
                    {
                        let eff_ccw = if nu[2] >= 0.0 { ccw } else { !ccw };
                        if let Some(segs) = decompose_arc_2d(
                            [from[0], from[1]],
                            [to[0], to[1]],
                            [center[0], center[1]],
                            eff_ccw,
                            prof.radius,
                            scale_ref,
                        ) {
                            let leaf = build_horizontal_contour_leaf(prof, from[2], &segs, false)?;
                            leaves.push(leaf);
                            continue;
                        }
                    }

                    // General tilted 3D arc or tight inner-radius arc: sample into exact small chords.
                    let (ax1, ax2) = orthonormal_basis(nu)
                        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "cnc arc frame"))?;
                    let r0_vec = sub(from, center);
                    let r_arc = norm(r0_vec);
                    if r_arc <= TOL_REL_12 * prof.radius {
                        return Err(refuse(RefusalKind::ProfileCollapse, "zero radius cnc arc"));
                    }
                    let a0 = dot(r0_vec, ax2).atan2(dot(r0_vec, ax1));
                    let r1_vec = sub(to, center);
                    let a1_raw = dot(r1_vec, ax2).atan2(dot(r1_vec, ax1));
                    let tau = std::f64::consts::TAU;
                    let mut dth = (a1_raw - a0).rem_euclid(tau);
                    if ccw {
                        if dth <= TOL_REL_9 {
                            dth = tau;
                        }
                    } else if dth >= tau - TOL_REL_9 {
                        dth = -tau;
                    } else if dth > TOL_REL_9 {
                        dth -= tau;
                    } else {
                        dth = -tau;
                    }
                    let n_chords = ((dth.abs() / (std::f64::consts::PI / 18.0)).ceil() as usize)
                        .max(4)
                        .min(64);
                    let chord_eta = r_arc * (1.0 - (0.5 * dth.abs() / (n_chords as f64)).cos());
                    record_fitted_grade(
                        &mut grade,
                        &mut residuals,
                        "cnc_sweep.3d_arc",
                        chord_eta,
                        r_arc,
                    );
                    for s in 0..n_chords {
                        let t0 = a0 + dth * (s as f64) / (n_chords as f64);
                        let t1 = a0 + dth * ((s + 1) as f64) / (n_chords as f64);
                        let q0 = add(
                            center,
                            add(scale(ax1, r_arc * t0.cos()), scale(ax2, r_arc * t0.sin())),
                        );
                        let q1 = add(
                            center,
                            add(scale(ax1, r_arc * t1.cos()), scale(ax2, r_arc * t1.sin())),
                        );
                        let sub_out = build_single_3d_line_move(cutter, prof, q0, q1)?;
                        grade.join_grade(&sub_out.grade);
                        residuals.extend(sub_out.residuals);
                        leaves.extend(sub_out.leaves);
                    }
                }
            }
        }
    }

    if leaves.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "cnc sweep produced zero leaves",
        ));
    }
    Ok(SolidSweepOutput {
        leaves,
        grade,
        residuals,
    })
}

/// Public entry point for realizing [`SolidSweepSpec::Cnc5Axis`].
pub(crate) fn build_cnc_5axis_with_grade(
    passes: &[Cnc5AxisPassSpec],
) -> Result<SolidSweepOutput, Cause> {
    if passes.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "5-axis cnc sweep requires at least one pass",
        ));
    }
    let mut leaves = Vec::with_capacity(passes.len());
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    for pass in passes {
        let ta_u = unit(pass.tool_axis)
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "5-axis tool axis"))?;
        let prof = parse_cutter_profile(&pass.cutter)?;
        let sub_out = match pass.cutter {
            CncCutterSpec::FlatEnd { radius, height } => build_motion_sweep(
                &SweepToolSpec::Cylinder {
                    origin: pass.tip,
                    axis: ta_u,
                    radius,
                    height,
                },
                &pass.motion,
            )?,
            CncCutterSpec::BallEnd { radius, height } => build_motion_sweep(
                &SweepToolSpec::BallStem {
                    ball_center: add(pass.tip, scale(ta_u, radius)),
                    ball_radius: radius,
                    stem_axis: ta_u,
                    stem_radius: radius,
                    stem_length: (height - radius).max(TOL_REL_9 * radius),
                },
                &pass.motion,
            )?,
            CncCutterSpec::BullNose { .. } | CncCutterSpec::Drill { .. } => {
                let segs = cutter_meridian_segs(prof);
                match &pass.motion {
                    SweepMotionSpec::Translation { delta } => {
                        build_revolved_translation(pass.tip, ta_u, &segs, *delta)?
                    }
                    SweepMotionSpec::Rotation {
                        origin,
                        axis,
                        angle_rad,
                    } => build_revolved_rot_or_screw(
                        pass.tip, ta_u, &segs, *origin, *axis, 0.0, *angle_rad, false,
                    )?,
                    SweepMotionSpec::Helical {
                        origin,
                        axis,
                        lead,
                        turn_rad,
                    } => build_revolved_rot_or_screw(
                        pass.tip, ta_u, &segs, *origin, *axis, *lead, *turn_rad, true,
                    )?,
                    _ => {
                        return Err(refuse(
                            RefusalKind::NotBuilt {
                                link: "M2-step5".into(),
                            },
                            "unsupported 5-axis motion for bull-nose/drill",
                        ));
                    }
                }
            }
        };
        grade.join_grade(&sub_out.grade);
        residuals.extend(sub_out.residuals);
        leaves.extend(sub_out.leaves);
    }
    if leaves.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "5-axis cnc sweep produced zero leaves",
        ));
    }
    Ok(SolidSweepOutput {
        leaves,
        grade,
        residuals,
    })
}
