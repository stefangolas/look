//! The pure-math regions of the drop-in executor binding (SPLIT-M2-SPLINE-MATH).
//!
//! The analytic volume/lathe/spline facts, the 3-D authoring-arm geometry, the
//! exact ruled-loft carrier math and the mirror placed-carrier math, split
//! verbatim out of `bd_bridge.rs`. The parent re-exports every root name this
//! region defined so no consumer path changes.

#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

use super::*;

// ---------------------------------------------------------------------------
// Facts: analytic volume and bounding box
// ---------------------------------------------------------------------------

fn spline_net_bbox(
    net: &crate::bd_bridge::SplineNet,
    min: &mut [f64; 3],
    max: &mut [f64; 3],
) -> Result<(), Refusal> {
    if net.control_points.is_empty()
        || net
            .control_points
            .iter()
            .flat_map(|p| p.iter())
            .any(|c| !c.is_finite())
    {
        return Err(Refusal::Empty);
    }
    for p in &net.control_points {
        for k in 0..3 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    Ok(())
}

fn solid_sweep_tool_bbox(tool: &crate::bd_bridge::SweepToolSpec) -> Result<[[f64; 3]; 2], Refusal> {
    use crate::bd_bridge::SweepToolSpec;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let expand_pt = |p: [f64; 3], pad: f64, lo: &mut [f64; 3], hi: &mut [f64; 3]| {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k] - pad);
            hi[k] = hi[k].max(p[k] + pad);
        }
    };
    let unit = |v: [f64; 3]| -> Option<[f64; 3]> {
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        (len.is_finite() && len > 0.0).then(|| [v[0] / len, v[1] / len, v[2] / len])
    };
    match tool {
        SweepToolSpec::Sphere { center, radius } => {
            if !radius.is_finite() || *radius <= 0.0 {
                return Err(Refusal::Empty);
            }
            expand_pt(*center, *radius, &mut min, &mut max);
        }
        SweepToolSpec::Ellipsoid {
            center,
            radii,
            x_dir,
            y_dir,
            z_dir,
        } => {
            if radii.iter().any(|r| !r.is_finite() || *r <= 0.0) {
                return Err(Refusal::Empty);
            }
            let r_max = radii[0].max(radii[1]).max(radii[2]);
            let _ = (x_dir, y_dir, z_dir);
            expand_pt(*center, r_max, &mut min, &mut max);
        }
        SweepToolSpec::Cylinder {
            origin,
            axis,
            radius,
            height,
        } => {
            let a = unit(*axis).ok_or(Refusal::Empty)?;
            if !radius.is_finite() || *radius <= 0.0 || !height.is_finite() {
                return Err(Refusal::Empty);
            }
            let p1 = [
                origin[0] + height * a[0],
                origin[1] + height * a[1],
                origin[2] + height * a[2],
            ];
            expand_pt(*origin, *radius, &mut min, &mut max);
            expand_pt(p1, *radius, &mut min, &mut max);
        }
        SweepToolSpec::Cone {
            origin,
            axis,
            r0,
            r1,
            height,
        } => {
            let a = unit(*axis).ok_or(Refusal::Empty)?;
            if !r0.is_finite() || !r1.is_finite() || *r0 < 0.0 || *r1 < 0.0 || !height.is_finite() {
                return Err(Refusal::Empty);
            }
            let p1 = [
                origin[0] + height * a[0],
                origin[1] + height * a[1],
                origin[2] + height * a[2],
            ];
            expand_pt(*origin, *r0, &mut min, &mut max);
            expand_pt(p1, *r1, &mut min, &mut max);
        }
        SweepToolSpec::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
        } => {
            let _ = unit(*axis).ok_or(Refusal::Empty)?;
            if !major_radius.is_finite()
                || !minor_radius.is_finite()
                || *major_radius <= 0.0
                || *minor_radius <= 0.0
            {
                return Err(Refusal::Empty);
            }
            expand_pt(*center, *major_radius + *minor_radius, &mut min, &mut max);
        }
        SweepToolSpec::Box {
            center,
            half_extents,
            x_dir,
            y_dir,
            z_dir,
        }
        | SweepToolSpec::RoundedBox {
            center,
            half_extents,
            x_dir,
            y_dir,
            z_dir,
            ..
        } => {
            let pad = match tool {
                SweepToolSpec::RoundedBox { radius, .. } => *radius,
                _ => 0.0,
            };
            for sx in [-1.0_f64, 1.0] {
                for sy in [-1.0_f64, 1.0] {
                    for sz in [-1.0_f64, 1.0] {
                        let p = [
                            center[0]
                                + sx * half_extents[0] * x_dir[0]
                                + sy * half_extents[1] * y_dir[0]
                                + sz * half_extents[2] * z_dir[0],
                            center[1]
                                + sx * half_extents[0] * x_dir[1]
                                + sy * half_extents[1] * y_dir[1]
                                + sz * half_extents[2] * z_dir[1],
                            center[2]
                                + sx * half_extents[0] * x_dir[2]
                                + sy * half_extents[1] * y_dir[2]
                                + sz * half_extents[2] * z_dir[2],
                        ];
                        expand_pt(p, pad, &mut min, &mut max);
                    }
                }
            }
        }
        SweepToolSpec::Polyhedron { vertices, .. } => {
            if vertices.is_empty() {
                return Err(Refusal::Empty);
            }
            for &v in vertices {
                expand_pt(v, 0.0, &mut min, &mut max);
            }
        }
        SweepToolSpec::Revolved {
            origin,
            axis,
            profile,
        } => {
            let a = unit(*axis).ok_or(Refusal::Empty)?;
            let ([_, r_max], [z_lo, z_hi]) = lathe_profile_extents(profile)?;
            let p0 = [
                origin[0] + z_lo * a[0],
                origin[1] + z_lo * a[1],
                origin[2] + z_lo * a[2],
            ];
            let p1 = [
                origin[0] + z_hi * a[0],
                origin[1] + z_hi * a[1],
                origin[2] + z_hi * a[2],
            ];
            expand_pt(p0, r_max, &mut min, &mut max);
            expand_pt(p1, r_max, &mut min, &mut max);
        }
        SweepToolSpec::SplinePrism {
            spline,
            origin,
            x_dir,
            y_dir,
            z_dir,
            y_min,
            y_max,
        } => {
            let mut smin = [f64::INFINITY; 3];
            let mut smax = [f64::NEG_INFINITY; 3];
            spline_net_bbox(spline, &mut smin, &mut smax)?;
            for &px in &[smin[0], smax[0]] {
                for &pz in &[smin[2], smax[2]] {
                    for &py in &[*y_min, *y_max] {
                        let p = [
                            origin[0] + px * x_dir[0] + py * y_dir[0] + pz * z_dir[0],
                            origin[1] + px * x_dir[1] + py * y_dir[1] + pz * z_dir[1],
                            origin[2] + px * x_dir[2] + py * y_dir[2] + pz * z_dir[2],
                        ];
                        expand_pt(p, 0.0, &mut min, &mut max);
                    }
                }
            }
        }
        SweepToolSpec::BallStem {
            ball_center,
            ball_radius,
            stem_axis,
            stem_radius,
            stem_length,
        } => {
            let a = unit(*stem_axis).ok_or(Refusal::Empty)?;
            expand_pt(*ball_center, *ball_radius, &mut min, &mut max);
            let p1 = [
                ball_center[0] + stem_length * a[0],
                ball_center[1] + stem_length * a[1],
                ball_center[2] + stem_length * a[2],
            ];
            expand_pt(p1, *stem_radius, &mut min, &mut max);
        }
        SweepToolSpec::HelicalCoil {
            origin,
            axis,
            helix_radius,
            tube_radius,
            pitch,
            turn_rad,
            ..
        } => {
            let a = unit(*axis).ok_or(Refusal::Empty)?;
            let adv = pitch * (turn_rad / std::f64::consts::TAU);
            let r_pad = *helix_radius + *tube_radius;
            for &z in &[
                0.0_f64.min(adv) - *tube_radius,
                0.0_f64.max(adv) + *tube_radius,
            ] {
                for k in 0..3 {
                    let c = origin[k] + z * a[k];
                    let rad_k =
                        r_pad * (1.0 - a[k] * a[k]).max(0.0).sqrt() + *tube_radius * a[k].abs();
                    min[k] = min[k].min(c - rad_k);
                    max[k] = max[k].max(c + rad_k);
                }
            }
        }
        SweepToolSpec::WormThread {
            axis_origin,
            axis_dir,
            x_min,
            x_max,
            r_at_x0,
            dr_dx,
            half_radial_height,
            ..
        } => {
            let a = unit(*axis_dir).ok_or(Refusal::Empty)?;
            let r_max = (r_at_x0 + dr_dx * x_min)
                .abs()
                .max((r_at_x0 + dr_dx * x_max).abs())
                + half_radial_height.abs();
            for &x in &[*x_min, *x_max] {
                let p = [
                    axis_origin[0] + x * a[0],
                    axis_origin[1] + x * a[1],
                    axis_origin[2] + x * a[2],
                ];
                expand_pt(p, r_max, &mut min, &mut max);
            }
        }
        SweepToolSpec::PlanarPolygonPrism {
            origin,
            x_dir,
            y_dir,
            z_dir,
            polygon,
            z_min,
            z_max,
        } => {
            if polygon.is_empty() {
                return Err(Refusal::Empty);
            }
            for &[px, py] in polygon {
                for &pz in &[*z_min, *z_max] {
                    let p = [
                        origin[0] + px * x_dir[0] + py * y_dir[0] + pz * z_dir[0],
                        origin[1] + px * x_dir[1] + py * y_dir[1] + pz * z_dir[1],
                        origin[2] + px * x_dir[2] + py * y_dir[2] + pz * z_dir[2],
                    ];
                    expand_pt(p, 0.0, &mut min, &mut max);
                }
            }
        }
    }
    if min.iter().chain(max.iter()).all(|c| c.is_finite()) {
        Ok([min, max])
    } else {
        Err(Refusal::Empty)
    }
}

fn rot_helical_aabb(
    t_min: [f64; 3],
    t_max: [f64; 3],
    origin: [f64; 3],
    axis: [f64; 3],
    z_adv_min: f64,
    z_adv_max: f64,
) -> Result<[[f64; 3]; 2], Refusal> {
    let len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if !(len.is_finite() && len > 0.0) {
        return Err(Refusal::Empty);
    }
    let a = [axis[0] / len, axis[1] / len, axis[2] / len];
    let mut z_lo = f64::INFINITY;
    let mut z_hi = f64::NEG_INFINITY;
    let mut r_max = 0.0_f64;
    for &x in &[t_min[0], t_max[0]] {
        for &y in &[t_min[1], t_max[1]] {
            for &z in &[t_min[2], t_max[2]] {
                let d = [x - origin[0], y - origin[1], z - origin[2]];
                let z_proj = d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
                let r2 = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2] - z_proj * z_proj).max(0.0);
                z_lo = z_lo.min(z_proj);
                z_hi = z_hi.max(z_proj);
                r_max = r_max.max(r2.sqrt());
            }
        }
    }
    let z0 = z_lo + z_adv_min;
    let z1 = z_hi + z_adv_max;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for &z in &[z0, z1] {
        for k in 0..3 {
            let c = origin[k] + z * a[k];
            let rad_k = r_max * (1.0 - a[k] * a[k]).max(0.0).sqrt();
            min[k] = min[k].min(c - rad_k);
            max[k] = max[k].max(c + rad_k);
        }
    }
    Ok([min, max])
}

fn sweep_motion_bbox(
    t_min: [f64; 3],
    t_max: [f64; 3],
    motion: &crate::bd_bridge::SweepMotionSpec,
) -> Result<[[f64; 3]; 2], Refusal> {
    use crate::bd_bridge::SweepMotionSpec;
    match motion {
        SweepMotionSpec::Translation { delta } => {
            if delta.iter().any(|c| !c.is_finite()) {
                return Err(Refusal::Empty);
            }
            let mut min = [0.0_f64; 3];
            let mut max = [0.0_f64; 3];
            for k in 0..3 {
                min[k] = t_min[k].min(t_min[k] + delta[k]);
                max[k] = t_max[k].max(t_max[k] + delta[k]);
            }
            Ok([min, max])
        }
        SweepMotionSpec::Rotation { origin, axis, .. } => {
            rot_helical_aabb(t_min, t_max, *origin, *axis, 0.0, 0.0)
        }
        SweepMotionSpec::Helical {
            origin,
            axis,
            lead,
            turn_rad,
        } => {
            let adv = lead * turn_rad;
            rot_helical_aabb(
                t_min,
                t_max,
                *origin,
                *axis,
                0.0_f64.min(adv),
                0.0_f64.max(adv),
            )
        }
        SweepMotionSpec::AlongPlanarBezier {
            ctrl,
            up,
            orient_with_tangent,
        } => {
            if ctrl.is_empty() {
                return Err(Refusal::Empty);
            }
            let ulen = (up[0] * up[0] + up[1] * up[1] + up[2] * up[2]).sqrt();
            if !(ulen.is_finite() && ulen > 0.0) {
                return Err(Refusal::Empty);
            }
            let u = [up[0] / ulen, up[1] / ulen, up[2] / ulen];
            let mut c_min = [f64::INFINITY; 3];
            let mut c_max = [f64::NEG_INFINITY; 3];
            for c in ctrl {
                for k in 0..3 {
                    c_min[k] = c_min[k].min(c[k]);
                    c_max[k] = c_max[k].max(c[k]);
                }
            }
            let c0 = ctrl[0];
            if !*orient_with_tangent {
                let mut min = [0.0_f64; 3];
                let mut max = [0.0_f64; 3];
                for k in 0..3 {
                    min[k] = c_min[k] + (t_min[k] - c0[k]);
                    max[k] = c_max[k] + (t_max[k] - c0[k]);
                }
                return Ok([min, max]);
            }
            let [r_lo, r_hi] = rot_helical_aabb(t_min, t_max, c0, u, 0.0, 0.0)?;
            let mut min = [0.0_f64; 3];
            let mut max = [0.0_f64; 3];
            for k in 0..3 {
                min[k] = c_min[k] + (r_lo[k] - c0[k]);
                max[k] = c_max[k] + (r_hi[k] - c0[k]);
            }
            Ok([min, max])
        }
        SweepMotionSpec::Trochoidal {
            origin,
            axis,
            delta,
            ..
        } => {
            if delta.iter().any(|c| !c.is_finite()) {
                return Err(Refusal::Empty);
            }
            let [r_lo, r_hi] = rot_helical_aabb(t_min, t_max, *origin, *axis, 0.0, 0.0)?;
            let mut min = [0.0_f64; 3];
            let mut max = [0.0_f64; 3];
            for k in 0..3 {
                min[k] = r_lo[k].min(r_lo[k] + delta[k]);
                max[k] = r_hi[k].max(r_hi[k] + delta[k]);
            }
            Ok([min, max])
        }
        SweepMotionSpec::GrowingLeadHelical {
            origin,
            axis,
            lead_a,
            lead_b,
            turn_rad,
        } => {
            let s1 = turn_rad / std::f64::consts::TAU;
            let z_end = lead_a * s1 + lead_b * s1 * s1;
            let mut z_lo = 0.0_f64.min(z_end);
            let mut z_hi = 0.0_f64.max(z_end);
            const ZERO_LEAD_B: f64 = 1.0e-18; // H-3
            if lead_b.abs() > ZERO_LEAD_B * (lead_a.abs() + 1.0) {
                let s_crit = -lead_a / (2.0 * lead_b);
                if s_crit > 0.0_f64.min(s1) && s_crit < 0.0_f64.max(s1) {
                    let z_crit = lead_a * s_crit + lead_b * s_crit * s_crit;
                    z_lo = z_lo.min(z_crit);
                    z_hi = z_hi.max(z_crit);
                }
            }
            rot_helical_aabb(t_min, t_max, *origin, *axis, z_lo, z_hi)
        }
        SweepMotionSpec::HelicalThenTranslation {
            origin,
            axis,
            lead,
            turn_rad,
            withdraw_delta,
        } => {
            if withdraw_delta.iter().any(|c| !c.is_finite()) {
                return Err(Refusal::Empty);
            }
            let adv = lead * turn_rad;
            let [r_lo, r_hi] = rot_helical_aabb(
                t_min,
                t_max,
                *origin,
                *axis,
                0.0_f64.min(adv),
                0.0_f64.max(adv),
            )?;
            let mut min = [0.0_f64; 3];
            let mut max = [0.0_f64; 3];
            for k in 0..3 {
                min[k] = r_lo[k].min(r_lo[k] + withdraw_delta[k]);
                max[k] = r_hi[k].max(r_hi[k] + withdraw_delta[k]);
            }
            Ok([min, max])
        }
        SweepMotionSpec::DualRotation {
            axis_a_origin,
            axis_a_dir,
            axis_b_origin,
            axis_b_dir,
            ..
        } => {
            let [a_lo, a_hi] =
                rot_helical_aabb(t_min, t_max, *axis_a_origin, *axis_a_dir, 0.0, 0.0)?;
            rot_helical_aabb(a_lo, a_hi, *axis_b_origin, *axis_b_dir, 0.0, 0.0)
        }
        SweepMotionSpec::RackRoll {
            axis_origin,
            axis_dir,
            slide_dir,
            pitch_radius,
            angle_min,
            angle_max,
        } => {
            let slen = (slide_dir[0] * slide_dir[0]
                + slide_dir[1] * slide_dir[1]
                + slide_dir[2] * slide_dir[2])
                .sqrt();
            if !(slen.is_finite() && slen > 0.0) {
                return Err(Refusal::Empty);
            }
            let su = [
                slide_dir[0] / slen,
                slide_dir[1] / slen,
                slide_dir[2] / slen,
            ];
            let d0 = pitch_radius * angle_min;
            let d1 = pitch_radius * angle_max;
            let mut s_lo = [f64::INFINITY; 3];
            let mut s_hi = [f64::NEG_INFINITY; 3];
            for &d in &[d0, d1] {
                for k in 0..3 {
                    s_lo[k] = s_lo[k].min(t_min[k] + d * su[k]);
                    s_hi[k] = s_hi[k].max(t_max[k] + d * su[k]);
                }
            }
            rot_helical_aabb(s_lo, s_hi, *axis_origin, *axis_dir, 0.0, 0.0)
        }
    }
}

fn solid_sweep_bbox(sweep: &crate::bd_bridge::SolidSweepSpec) -> Result<[[f64; 3]; 2], Refusal> {
    use crate::bd_bridge::{CncCutterSpec, CncMoveSpec, SolidSweepSpec};
    match sweep {
        SolidSweepSpec::Motion { tool, motion } => {
            let [t_min, t_max] = solid_sweep_tool_bbox(tool)?;
            sweep_motion_bbox(t_min, t_max, motion)
        }
        SolidSweepSpec::Cnc3Axis { cutter, moves } => {
            if moves.is_empty() {
                return Err(Refusal::Empty);
            }
            let (r, h) = match cutter {
                CncCutterSpec::FlatEnd { radius, height }
                | CncCutterSpec::BallEnd { radius, height }
                | CncCutterSpec::BullNose { radius, height, .. }
                | CncCutterSpec::Drill { radius, height, .. } => (*radius, *height),
            };
            if !(r.is_finite() && r > 0.0 && h.is_finite() && h > 0.0) {
                return Err(Refusal::Empty);
            }
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for mv in moves {
                match mv {
                    CncMoveSpec::Line { from, to } => {
                        for p in [from, to] {
                            for k in 0..3 {
                                min[k] = min[k].min(p[k]);
                                max[k] = max[k].max(p[k]);
                            }
                        }
                    }
                    CncMoveSpec::Arc {
                        from, to, center, ..
                    } => {
                        let rad = ((from[0] - center[0]).powi(2) + (from[1] - center[1]).powi(2))
                            .sqrt()
                            .max(
                                ((to[0] - center[0]).powi(2) + (to[1] - center[1]).powi(2)).sqrt(),
                            );
                        for k in 0..2 {
                            min[k] = min[k].min(center[k] - rad);
                            max[k] = max[k].max(center[k] + rad);
                        }
                        min[2] = min[2].min(from[2]).min(to[2]);
                        max[2] = max[2].max(from[2]).max(to[2]);
                    }
                }
            }
            min[0] -= r;
            max[0] += r;
            min[1] -= r;
            max[1] += r;
            max[2] += h;
            if min.iter().chain(max.iter()).all(|c| c.is_finite()) {
                Ok([min, max])
            } else {
                Err(Refusal::Empty)
            }
        }
        SolidSweepSpec::Cnc5Axis { passes } => {
            if passes.is_empty() {
                return Err(Refusal::Empty);
            }
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for pass in passes {
                let (r, h) = match pass.cutter {
                    CncCutterSpec::FlatEnd { radius, height }
                    | CncCutterSpec::BallEnd { radius, height }
                    | CncCutterSpec::BullNose { radius, height, .. }
                    | CncCutterSpec::Drill { radius, height, .. } => (radius, height),
                };
                let alen = (pass.tool_axis[0] * pass.tool_axis[0]
                    + pass.tool_axis[1] * pass.tool_axis[1]
                    + pass.tool_axis[2] * pass.tool_axis[2])
                    .sqrt();
                if !(r.is_finite()
                    && r > 0.0
                    && h.is_finite()
                    && h > 0.0
                    && alen.is_finite()
                    && alen > 0.0)
                {
                    return Err(Refusal::Empty);
                }
                let ax = [
                    pass.tool_axis[0] / alen,
                    pass.tool_axis[1] / alen,
                    pass.tool_axis[2] / alen,
                ];
                let top = [
                    pass.tip[0] + h * ax[0],
                    pass.tip[1] + h * ax[1],
                    pass.tip[2] + h * ax[2],
                ];
                let t_min = [
                    pass.tip[0].min(top[0]) - r,
                    pass.tip[1].min(top[1]) - r,
                    pass.tip[2].min(top[2]) - r,
                ];
                let t_max = [
                    pass.tip[0].max(top[0]) + r,
                    pass.tip[1].max(top[1]) + r,
                    pass.tip[2].max(top[2]) + r,
                ];
                let [p_lo, p_hi] = sweep_motion_bbox(t_min, t_max, &pass.motion)?;
                for k in 0..3 {
                    min[k] = min[k].min(p_lo[k]);
                    max[k] = max[k].max(p_hi[k]);
                }
            }
            if min.iter().chain(max.iter()).all(|c| c.is_finite()) {
                Ok([min, max])
            } else {
                Err(Refusal::Empty)
            }
        }
    }
}

/// The analytic volume of one unplaced solid.
pub fn solid_volume(solid: &SolidSpec) -> Result<f64, Refusal> {
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => {
            let (length, width, height) = (*length, *width, *height);
            Ok(length * width * height)
        }
        SolidSpec::Cylinder { radius, height, .. } => {
            let (radius, height) = (*radius, *height);
            Ok(std::f64::consts::PI * radius * radius * height)
        }
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => {
            let (r0, r1, height) = (*bottom_radius, *top_radius, *height);
            Ok(std::f64::consts::PI / 3.0 * height * (r0 * r0 + r0 * r1 + r1 * r1))
        }
        SolidSpec::Sphere { radius } => {
            let radius = *radius;
            Ok(4.0 / 3.0 * std::f64::consts::PI * radius.powi(3))
        }
        SolidSpec::Torus { major, minor } => {
            let (major, minor) = (*major, *minor);
            Ok(2.0 * std::f64::consts::PI * std::f64::consts::PI * major * minor * minor)
        }
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => {
            let arc = validate_lathe_arc(*arc_deg, *start_deg)?;
            let full = lathe_ring_volume(profile)?;
            if arc == 360.0 {
                Ok(full)
            } else {
                // The wedge is the full solid intersected with an angular
                // sector, so its volume is the full volume scaled by the
                // swept fraction Ã¢â‚¬â€ exact, never a sampled approximation.
                Ok(full * (arc / 360.0))
            }
        }
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            start_deg,
        } => {
            let arc = validate_lathe_arc(*arc_deg, *start_deg)?;
            // Each inner ring is the SAME per-patch machinery with the
            // opposite winding, so its revolved volume is subtracted (negative
            // flux); a net non-positive volume is not a section.
            let mut full = lathe_ring_volume(profile)?;
            for hole in holes {
                full -= lathe_ring_volume(hole)?;
            }
            if full <= 0.0 {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    ""
                ));
            }
            if arc == 360.0 {
                Ok(full)
            } else {
                Ok(full * (arc / 360.0))
            }
        }
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => {
            let geom = prism_geom(profile, *amount, *both)?;
            Ok(geom.volume)
        }
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => {
            let geom = prism_geom(profile, *amount, *both)?;
            // The planar cap is the outer region minus the hole regions, so
            // the volume is the net area times the swept height. The nesting
            // validation lives in `prism_section_rings` (the mesh arm); here
            // the net area must stay positive (a hole outside the outer ring
            // is not a section).
            let mut hole_area = 0.0;
            for hole in holes {
                hole_area += profile_loop(hole)?.area;
            }
            let volume = geom.volume - hole_area * (geom.t_hi - geom.t_lo);
            if volume <= 0.0 {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    ""
                ));
            }
            Ok(volume)
        }
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve,
            trim_net,
            tolerance,
        } => {
            if trim_net.is_empty() && !trim_curve.is_empty() {
                let spans = trim_prism_spans(profile, trim_curve, trim_net)?;
                return spline_prism_facts(&spans, *amount, *both).map(|(volume, _, _)| volume);
            }
            trim_amount_guard(*amount)?;
            crate::python::binding::trim_extrude_solid(
                profile, *amount, *both, trim_curve, trim_net, *tolerance,
            )
            .map(|facts| facts.volume)
            .map_err(trim_binding_error_to_refusal)
        }
        SolidSpec::Loft {
            sections,
            closed,
            reconcile,
        } if split_loft_apexes(sections).is_some() => {
            let (first, last, core) = split_loft_apexes(sections).ok_or(Refusal::Empty)?;
            if *closed || core.len() < 2 {
                return Err(Refusal::Empty);
            }
            let mut v = solid_volume(&SolidSpec::Loft {
                sections: core.clone(),
                closed: false,
                reconcile: *reconcile,
            })?;
            if let Some(apex) = first {
                v += loft_apex_cone_volume(&core[0], apex)?;
            }
            if let Some(apex) = last {
                v += loft_apex_cone_volume(&core[core.len() - 1], apex)?;
            }
            Ok(v)
        }
        SolidSpec::Loft {
            sections, closed, ..
        } => {
            // LP-TUBESHELL-READ-1: the tube-shell attribution seam (facts path).
            emit_tube_shell_diag(sections, None);
            // The landed analytic ruled arm stays the fast path for the class
            // it already certifies (V5: bit-identical). A spline-section
            // carrier falls to the certified smooth arm; a closed halo chain
            // has no smooth certificate.
            if let Ok(validated) = loft_sections(sections) {
                return loft_volume(&validated, *closed);
            }
            if *closed {
                return Err(open_smooth_loft());
            }
            certified_spline_loft_volume(sections).map(|(value, _, _)| value)
        }
        SolidSpec::Member {
            profile,
            stations,
            ruled,
        } => member_volume_bracket(profile, stations, *ruled).map(|(value, _, _)| value),
        SolidSpec::ScrewSweep {
            section,
            origin,
            axis,
            lead,
            turn,
        } => screw_sweep_volume(section, *origin, *axis, *lead, *turn),
        SolidSpec::Polyhedron {
            vertices,
            faces,
            face_nets,
            ..
        } => polyhedron_volume(vertices, faces, &curved_face_set(face_nets)),
        SolidSpec::Tube {
            radius,
            x_dir,
            y_dir,
            pieces,
        } => tube_volume(*radius, (*x_dir, *y_dir), pieces),
        SolidSpec::SolidSweep { sweep } => crate::realize::solid_sweep_volume(sweep),
    }
}

/// The closed `(x, z)` vertex loop of an all-line profile, in boundary order.
/// `None` when any profile edge is a spline (the spline arm then applies).
fn line_profile_vertices(profile: &[LatheEdge]) -> Option<Vec<[f64; 2]>> {
    let mut vertices = Vec::with_capacity(profile.len());
    for edge in profile {
        match edge {
            LatheEdge::Line { a, .. } => vertices.push(*a),
            LatheEdge::Spline { .. } | LatheEdge::Arc { .. } => return None,
        }
    }
    Some(vertices)
}

/// The volume enclosed by revolving a closed `(x, z)` polygon profile about
/// the z axis. Exact for a simple polygon lying at `x >= 0`: each boundary
/// edge sweeps a conical frustum and the signed sum telescopes to the
/// enclosed volume (the absolute value absorbs the profile winding direction,
/// which is not part of the row data).
pub(crate) fn lathe_volume(points: &[[f64; 2]]) -> Result<f64, Refusal> {
    if points.len() < 3 {
        return Err(Refusal::Empty);
    }
    let mut sum = 0.0;
    let mut previous: Option<&[f64; 2]> = None;
    for point in points.iter().chain(points.first().into_iter()) {
        if let Some(prev) = previous {
            let (x0, z0) = (prev[0], prev[1]);
            let (x1, z1) = (point[0], point[1]);
            if x0 < 0.0
                || x1 < 0.0
                || !x0.is_finite()
                || !z0.is_finite()
                || !x1.is_finite()
                || !z1.is_finite()
            {
                return Err(Refusal::Empty);
            }
            sum += std::f64::consts::PI / 3.0 * (z1 - z0) * (x0 * x0 + x0 * x1 + x1 * x1);
        }
        previous = Some(point);
    }
    if !sum.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(sum.abs())
}

// ---------------------------------------------------------------------------
// Spline-profile lathe facts
// ---------------------------------------------------------------------------
//
// A spline profile edge records the samples the corpus passed to
// `Edge.make_spline(points)`. The kernel reconstructs the interpolating curve
// the OCC reference revolved Ã¢â‚¬â€ chord-length parameters, a clamped cubic with
// a knot at every sample, C2 at the interior samples, and endpoint tangents
// equal to the derivative of the degree-3 Lagrange interpolant of the first
// (resp. last) four samples. This is exactly the curve `GeomAPI_Interpolate`
// builds for a non-periodic point list with no tangents (the convention
// `make_spline(points)` fixes); it is recoverable from the samples, so the
// arm integrates the TRUE spline and never a flattening polygon.
//
// Facts are exact polynomial arithmetic: over one span, `r` and `z` are
// cubic polynomials in the span parameter, and the segment's solid-of-
// revolution volume `pi * int r(u)^2 * z'(u) du` is a degree-8 polynomial
// integral evaluated in closed form (never sampled). The line-profile
// frustum telescoping in `lathe_volume` is the degree-1 special case and is
// preserved bit-identical for all-line profiles (see `solid_volume`).

/// One reconstructed spline span, in power basis on `u in [0, 1]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SpanPoly {
    /// Radius `r(u)`.
    pub(crate) r: [f64; 4],
    /// Axial coordinate `z(u)`.
    pub(crate) z: [f64; 4],
}

/// Whether every profile edge is a valid finite carrier at `x >= 0`.
pub(crate) fn check_profile_edges(profile: &[LatheEdge]) -> Result<(), Refusal> {
    for edge in profile {
        match edge {
            LatheEdge::Line { a, b } => {
                let (ax, az) = (a[0], a[1]);
                let (bx, bz) = (b[0], b[1]);
                if ax < 0.0
                    || bx < 0.0
                    || !ax.is_finite()
                    || !az.is_finite()
                    || !bx.is_finite()
                    || !bz.is_finite()
                {
                    return Err(Refusal::Empty);
                }
            }
            LatheEdge::Spline { points, .. } => {
                if points.len() < 2 {
                    return Err(Refusal::Empty);
                }
                for p in points {
                    let (x, z) = (p[0], p[1]);
                    if x < 0.0 || !x.is_finite() || !z.is_finite() {
                        return Err(Refusal::Empty);
                    }
                }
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
                if !finite || *radius <= 0.0 || start_angle == end_angle {
                    return Err(Refusal::Empty);
                }
                if lathe_arc_box(*center, *radius, *start_angle, *end_angle)[0] < 0.0 {
                    return Err(Refusal::Empty);
                }
            }
        }
    }
    // A profile carrying an arc closes with fewer than three edges (one full
    // circle is a whole section): it needs at least three chord vertices. A
    // profile without arcs keeps the edge-count rule.
    let has_arc = profile
        .iter()
        .any(|edge| matches!(edge, LatheEdge::Arc { .. }));
    let enough = if has_arc {
        profile
            .iter()
            .map(|edge| match edge {
                LatheEdge::Line { .. } => 1,
                LatheEdge::Spline { points, .. } => points.len().saturating_sub(1),
                LatheEdge::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => lathe_arc_samples(*center, *radius, *start_angle, *end_angle).len() - 1,
            })
            .sum::<usize>()
            >= 3
    } else {
        profile.len() >= 3
    };
    if !enough {
        return Err(Refusal::Empty);
    }
    Ok(())
}

/// The exact volume of one closed meridian ring: the line-profile frustum
/// telescoping when the ring is all lines (bit-identical to the landed
/// line-profile facts), the reconstructed-spline moment otherwise.
fn lathe_ring_volume(profile: &[LatheEdge]) -> Result<f64, Refusal> {
    if let Some(points) = line_profile_vertices(profile) {
        lathe_volume(&points)
    } else {
        lathe_profile_volume(profile)
    }
}

/// The volume of a spline-bearing lathe profile: the exact segment-moment sum
/// over the profile boundary (spline spans integrated by closed-form
/// polynomial arithmetic, line edges by the frustum formula), absolute value
/// absorbing the winding.
fn lathe_profile_volume(profile: &[LatheEdge]) -> Result<f64, Refusal> {
    check_profile_edges(profile)?;
    let mut sum = 0.0;
    for edge in profile {
        match edge {
            LatheEdge::Line { a, b } => {
                let (x0, z0) = (a[0], a[1]);
                let (x1, z1) = (b[0], b[1]);
                sum += std::f64::consts::PI / 3.0 * (z1 - z0) * (x0 * x0 + x0 * x1 + x1 * x1);
            }
            LatheEdge::Spline {
                points, tangents, ..
            } => {
                sum += spline_edge_volume(points, tangents.as_ref())?;
            }
            LatheEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                sum += lathe_arc_moment(*center, *radius, *start_angle, *end_angle);
            }
        }
    }
    if !sum.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(sum.abs())
}

/// The signed volume contribution of one spline profile edge: the exact
/// segment-moment integral `pi * int r(u)^2 z'(u) du` over the whole edge.
fn spline_edge_volume(
    points: &[[f64; 2]],
    tangents: Option<&[[f64; 2]; 2]>,
) -> Result<f64, Refusal> {
    let spans = spline_spans_t(points, tangents)?;
    let mut sum = 0.0;
    for span in &spans {
        sum += span_volume(span);
    }
    if !sum.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(sum)
}

/// The exact `pi * int_0^1 r(u)^2 z'(u) du` of one span. `r(u)` is a cubic
/// (degree 6 when squared), `z'(u)` a quadratic; the product is degree 8 and
/// integrates term-by-term (`int u^k = 1/(k+1)`) Ã¢â‚¬â€ no quadrature, no
/// sampling.
pub(crate) fn span_volume(span: &SpanPoly) -> f64 {
    // r(u)^2 in the power basis (degree 6).
    let mut r2 = [0.0f64; 7];
    for (i, ri) in span.r.iter().enumerate() {
        for (j, rj) in span.r.iter().enumerate() {
            r2[i + j] += ri * rj;
        }
    }
    // z'(u) in the power basis (degree 2).
    let dz = [span.z[1], 2.0 * span.z[2], 3.0 * span.z[3]];
    let mut integral = 0.0;
    for (k, ck) in r2.iter().enumerate() {
        for (l, dl) in dz.iter().enumerate() {
            integral += ck * dl / (k + l + 1) as f64;
        }
    }
    std::f64::consts::PI * integral
}

/// The reconstructed spans of the OCC interpolating curve through the samples.
/// The spans of a lathe profile spline: the landed Lagrange interpolant
/// (`spline_spans`) or, with recorded end tangents, the landed Hermite one --
/// the same chord-length clamped cubic (interior slopes from the C2
/// tridiagonal system) with the recorded end derivatives, as the door's
/// `_clamped_slopes(end_tangents)` reconstructs it.
pub(crate) fn spline_spans_t(
    points: &[[f64; 2]],
    tangents: Option<&[[f64; 2]; 2]>,
) -> Result<Vec<SpanPoly>, Refusal> {
    let Some(tangents) = tangents else {
        return spline_spans(points);
    };
    let n = points.len();
    if n < 2
        || points
            .iter()
            .any(|p| p[0] < 0.0 || !p[0].is_finite() || !p[1].is_finite())
        || tangents.iter().flatten().any(|c| !c.is_finite())
    {
        return Err(Refusal::Empty);
    }
    let params = chord_params(points);
    let h: Vec<f64> = params.windows(2).map(|w| w[1] - w[0]).collect();
    if h.iter().any(|d| !(*d > 0.0)) {
        return Err(Refusal::Empty);
    }
    let mut slopes = vec![[0.0f64; 2]; n];
    slopes[0] = tangents[0];
    slopes[n - 1] = tangents[1];
    let nk = n - 2;
    if nk > 0 {
        let delta: Vec<[f64; 2]> = (0..n - 1)
            .map(|i| {
                [
                    (points[i + 1][0] - points[i][0]) / h[i],
                    (points[i + 1][1] - points[i][1]) / h[i],
                ]
            })
            .collect();
        let (mut a, mut b, mut c) = (vec![0.0; nk], vec![0.0; nk], vec![0.0; nk]);
        let mut rhs = vec![[0.0f64; 2]; nk];
        for row in 0..nk {
            let i = row + 1;
            a[row] = h[i];
            b[row] = 2.0 * (h[i - 1] + h[i]);
            c[row] = h[i - 1];
            for k in 0..2 {
                let mut value = 3.0 * (h[i] * delta[i - 1][k] + h[i - 1] * delta[i][k]);
                if i == 1 {
                    value -= h[i] * slopes[0][k];
                }
                if i == n - 2 {
                    value -= h[i - 1] * slopes[n - 1][k];
                }
                rhs[row][k] = value;
            }
        }
        let mut cp = vec![0.0; nk];
        let mut dp = vec![[0.0f64; 2]; nk];
        for row in 0..nk {
            let denom = if row == 0 {
                b[0]
            } else {
                b[row] - a[row] * cp[row - 1]
            };
            if denom == 0.0 || !denom.is_finite() {
                return Err(Refusal::Empty);
            }
            cp[row] = c[row] / denom;
            for k in 0..2 {
                let prev = if row == 0 {
                    0.0
                } else {
                    a[row] * dp[row - 1][k]
                };
                dp[row][k] = (rhs[row][k] - prev) / denom;
            }
        }
        let mut x = vec![[0.0f64; 2]; nk];
        x[nk - 1] = dp[nk - 1];
        for row in (0..nk.saturating_sub(1)).rev() {
            for k in 0..2 {
                x[row][k] = dp[row][k] - cp[row] * x[row + 1][k];
            }
        }
        slopes[1..(nk + 1)].copy_from_slice(&x[..nk]);
    }
    let hermite = |y0: f64, y1: f64, d0: f64, d1: f64| {
        [
            y0,
            d0,
            -3.0 * y0 - 2.0 * d0 + 3.0 * y1 - d1,
            2.0 * y0 + d0 - 2.0 * y1 + d1,
        ]
    };
    Ok((0..n - 1)
        .map(|i| SpanPoly {
            r: hermite(
                points[i][0],
                points[i + 1][0],
                h[i] * slopes[i][0],
                h[i] * slopes[i + 1][0],
            ),
            z: hermite(
                points[i][1],
                points[i + 1][1],
                h[i] * slopes[i][1],
                h[i] * slopes[i + 1][1],
            ),
        })
        .collect())
}

pub(crate) fn spline_spans(points: &[[f64; 2]]) -> Result<Vec<SpanPoly>, Refusal> {
    let n = points.len();
    if n < 2 {
        return Err(Refusal::Empty);
    }
    for p in points {
        let (x, z) = (p[0], p[1]);
        if x < 0.0 || !x.is_finite() || !z.is_finite() {
            return Err(Refusal::Empty);
        }
    }
    let params = chord_params(points);
    if n == 2 {
        // A two-sample spline interpolates the chord itself.
        let (x0, z0) = (points[0][0], points[0][1]);
        let (x1, z1) = (points[1][0], points[1][1]);
        return Ok(vec![SpanPoly {
            r: [x0, x1 - x0, 0.0, 0.0],
            z: [z0, z1 - z0, 0.0, 0.0],
        }]);
    }
    if n == 3 {
        // A three-sample spline is the quadratic through the three points.
        let t0 = params[0];
        let t2 = params[2];
        let u1 = (params[1] - t0) / (t2 - t0);
        let (x0, z0) = (points[0][0], points[0][1]);
        let (x2, z2) = (points[2][0], points[2][1]);
        let (x1, z1) = (points[1][0], points[1][1]);
        let denom = 2.0 * u1 * (1.0 - u1);
        let qx1 = (x1 - (1.0 - u1) * (1.0 - u1) * x0 - u1 * u1 * x2) / denom;
        let qz1 = (z1 - (1.0 - u1) * (1.0 - u1) * z0 - u1 * u1 * z2) / denom;
        // Quadratic Bezier (x0, qx1, x2) in the power basis over u in [0, 1].
        let bx = [x0, 2.0 * (qx1 - x0), x0 - 2.0 * qx1 + x2, 0.0];
        let bz = [z0, 2.0 * (qz1 - z0), z0 - 2.0 * qz1 + z2, 0.0];
        return Ok(vec![SpanPoly { r: bx, z: bz }]);
    }
    let slopes = clamped_slopes(points, &params)?;
    let mut spans = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let h = params.get(i + 1).copied().ok_or(Refusal::Empty)?
            - params.get(i).copied().ok_or(Refusal::Empty)?;
        let (x0, z0) = {
            let p = points.get(i).ok_or(Refusal::Empty)?;
            (p[0], p[1])
        };
        let (x1, z1) = {
            let p = points.get(i + 1).ok_or(Refusal::Empty)?;
            (p[0], p[1])
        };
        let (s0x, s0z) = {
            let s = slopes.get(i).ok_or(Refusal::Empty)?;
            (s[0], s[1])
        };
        let (s1x, s1z) = {
            let s = slopes.get(i + 1).ok_or(Refusal::Empty)?;
            (s[0], s[1])
        };
        let span = SpanPoly {
            r: hermite_power(x0, x1, h * s0x, h * s1x),
            z: hermite_power(z0, z1, h * s0z, h * s1z),
        };
        spans.push(span);
    }
    Ok(spans)
}

/// The chord-length parameters of the samples.
pub(crate) fn chord_params(points: &[[f64; 2]]) -> Vec<f64> {
    let mut params = Vec::with_capacity(points.len());
    params.push(0.0);
    for pair in points.windows(2) {
        let (x0, z0) = (pair[0][0], pair[0][1]);
        let (x1, z1) = (pair[1][0], pair[1][1]);
        let dx = x1 - x0;
        let dz = z1 - z0;
        let next = params.last().copied().unwrap_or(0.0) + (dx * dx + dz * dz).sqrt();
        params.push(next);
    }
    params
}

/// The power-basis coefficients of the cubic Hermite interpolant over
/// `u in [0, 1]` with `C(0)=y0`, `C'(0)=d0`, `C(1)=y1`, `C'(1)=d1`.
fn hermite_power(y0: f64, y1: f64, d0: f64, d1: f64) -> [f64; 4] {
    [
        y0,
        d0,
        -3.0 * y0 - 2.0 * d0 + 3.0 * y1 - d1,
        2.0 * y0 + d0 - 2.0 * y1 + d1,
    ]
}

/// The derivative, at its first sample, of the degree-3 Lagrange polynomial
/// through the four given `(x, z)` samples at their chord parameters.
fn lagrange_first_tangent(points: &[[f64; 2]], params: &[f64]) -> [f64; 2] {
    // Closed form for evaluation at node 0 over nodes 0..3:
    //   L'(x0) = sum_i P_i * l_i'(x0)
    let l0prime = 1.0 / (params[0] - params[1])
        + 1.0 / (params[0] - params[2])
        + 1.0 / (params[0] - params[3]);
    let l1prime = 1.0 / (params[1] - params[0])
        * ((params[0] - params[2]) / (params[1] - params[2]))
        * ((params[0] - params[3]) / (params[1] - params[3]));
    let l2prime = 1.0 / (params[2] - params[0])
        * ((params[0] - params[1]) / (params[2] - params[1]))
        * ((params[0] - params[3]) / (params[2] - params[3]));
    let l3prime = 1.0 / (params[3] - params[0])
        * ((params[0] - params[1]) / (params[3] - params[1]))
        * ((params[0] - params[2]) / (params[3] - params[2]));
    let mut tx = 0.0;
    let mut tz = 0.0;
    let factors = [l0prime, l1prime, l2prime, l3prime];
    for i in 0..4 {
        tx += points[i][0] * factors[i];
        tz += points[i][1] * factors[i];
    }
    [tx, tz]
}

/// The derivative, at its last sample, of the degree-3 Lagrange polynomial
/// through the four given `(x, z)` samples at their chord parameters.
fn lagrange_last_tangent(points: &[[f64; 2]], params: &[f64]) -> [f64; 2] {
    // Closed form for evaluation at node 3 over nodes 0..3.
    let l0prime = 1.0 / (params[0] - params[3])
        * ((params[3] - params[1]) / (params[0] - params[1]))
        * ((params[3] - params[2]) / (params[0] - params[2]));
    let l1prime = 1.0 / (params[1] - params[3])
        * ((params[3] - params[0]) / (params[1] - params[0]))
        * ((params[3] - params[2]) / (params[1] - params[2]));
    let l2prime = 1.0 / (params[2] - params[3])
        * ((params[3] - params[0]) / (params[2] - params[0]))
        * ((params[3] - params[1]) / (params[2] - params[1]));
    let l3prime = 1.0 / (params[3] - params[0])
        + 1.0 / (params[3] - params[1])
        + 1.0 / (params[3] - params[2]);
    let mut tx = 0.0;
    let mut tz = 0.0;
    let factors = [l0prime, l1prime, l2prime, l3prime];
    for i in 0..4 {
        tx += points[i][0] * factors[i];
        tz += points[i][1] * factors[i];
    }
    [tx, tz]
}

/// The clamped cubic spline slopes (first derivatives `d/d(parameter)`) at
/// every sample: the interior slopes solve the C2 tridiagonal system, the
/// end slopes are the Lagrange end tangents of the first/last four samples.
fn clamped_slopes(points: &[[f64; 2]], params: &[f64]) -> Result<Vec<[f64; 2]>, Refusal> {
    let n = points.len();
    if n < 4 {
        return Err(Refusal::Empty);
    }
    let first4 = points.get(0..4).ok_or(Refusal::Empty)?;
    let last4 = points.get(n - 4..).ok_or(Refusal::Empty)?;
    let first_t = params.get(0..4).ok_or(Refusal::Empty)?;
    let last_t = params.get(n - 4..).ok_or(Refusal::Empty)?;
    let mut slopes = vec![[0.0, 0.0]; n];
    if let Some(first) = slopes.first_mut() {
        *first = lagrange_first_tangent(first4, first_t);
    }
    if let Some(last) = slopes.last_mut() {
        *last = lagrange_last_tangent(last4, last_t);
    }
    let nk = n - 2;
    let mut h = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let hi = params.get(i + 1).copied().ok_or(Refusal::Empty)?
            - params.get(i).copied().ok_or(Refusal::Empty)?;
        if hi <= 0.0 || !hi.is_finite() {
            return Err(Refusal::Empty);
        }
        h.push(hi);
    }
    let mut delta = Vec::with_capacity(n - 1);
    for pair in points.windows(2) {
        let (x0, z0) = (pair[0][0], pair[0][1]);
        let (x1, z1) = (pair[1][0], pair[1][1]);
        let len = delta.len();
        let hi = h.get(len).copied().unwrap_or(1.0);
        delta.push([(x1 - x0) / hi, (z1 - z0) / hi]);
    }
    let mut rhs = vec![[0.0, 0.0]; nk];
    let mut a = vec![0.0; nk];
    let mut b = vec![0.0; nk];
    let mut c = vec![0.0; nk];
    for row in 0..nk {
        let i = row + 1;
        let hi = h.get(i).copied().ok_or(Refusal::Empty)?;
        let hm = h.get(i - 1).copied().ok_or(Refusal::Empty)?;
        if let Some(av) = a.get_mut(row) {
            *av = hi;
        }
        if let Some(bv) = b.get_mut(row) {
            *bv = 2.0 * (hm + hi);
        }
        if let Some(cv) = c.get_mut(row) {
            *cv = hm;
        }
        let dprev = delta.get(i - 1).copied().ok_or(Refusal::Empty)?;
        let dcur = delta.get(i).copied().ok_or(Refusal::Empty)?;
        let mut r0 = 3.0 * (hi * dprev[0] + hm * dcur[0]);
        let mut r1 = 3.0 * (hi * dprev[1] + hm * dcur[1]);
        if i == 1 {
            let s0 = slopes.get(0).copied().unwrap_or([0.0, 0.0]);
            r0 -= hi * s0[0];
            r1 -= hi * s0[1];
        }
        if i == n - 2 {
            let sn = slopes.get(n - 1).copied().unwrap_or([0.0, 0.0]);
            r0 -= hm * sn[0];
            r1 -= hm * sn[1];
        }
        if let Some(r) = rhs.get_mut(row) {
            *r = [r0, r1];
        }
    }
    // Thomas algorithm.
    let mut cp = vec![0.0; nk];
    let mut dp = vec![[0.0, 0.0]; nk];
    {
        let b0 = b.get(0).copied().ok_or(Refusal::Empty)?;
        if b0 == 0.0 {
            return Err(Refusal::Empty);
        }
        let c0 = c.get(0).copied().unwrap_or(0.0);
        if let Some(v) = cp.first_mut() {
            *v = c0 / b0;
        }
        let r = rhs.get(0).copied().ok_or(Refusal::Empty)?;
        if let Some(v) = dp.first_mut() {
            *v = [r[0] / b0, r[1] / b0];
        }
    }
    for row in 1..nk {
        let ai = a.get(row).copied().unwrap_or(0.0);
        let bi = b.get(row).copied().unwrap_or(0.0);
        let ci = c.get(row).copied().unwrap_or(0.0);
        let cp_prev = cp.get(row - 1).copied().unwrap_or(0.0);
        let dp_prev = dp.get(row - 1).copied().unwrap_or([0.0, 0.0]);
        let r = rhs.get(row).copied().unwrap_or([0.0, 0.0]);
        let denom = bi - ai * cp_prev;
        if denom == 0.0 || !denom.is_finite() {
            return Err(Refusal::Empty);
        }
        if row < nk - 1 {
            if let Some(v) = cp.get_mut(row) {
                *v = ci / denom;
            }
        }
        let v0 = (r[0] - ai * dp_prev[0]) / denom;
        let v1 = (r[1] - ai * dp_prev[1]) / denom;
        if !v0.is_finite() || !v1.is_finite() {
            return Err(Refusal::Empty);
        }
        if let Some(v) = dp.get_mut(row) {
            *v = [v0, v1];
        }
    }
    let mut x = vec![[0.0, 0.0]; nk];
    if let Some(last) = x.last_mut() {
        *last = dp.get(nk - 1).copied().unwrap_or([0.0, 0.0]);
    }
    for row in (0..nk - 1).rev() {
        let dpv = dp.get(row).copied().unwrap_or([0.0, 0.0]);
        let cpv = cp.get(row).copied().unwrap_or(0.0);
        let xv = x.get(row + 1).copied().unwrap_or([0.0, 0.0]);
        if let Some(v) = x.get_mut(row) {
            *v = [dpv[0] - cpv * xv[0], dpv[1] - cpv * xv[1]];
        }
    }
    for row in 0..nk {
        let v = x.get(row).copied().unwrap_or([0.0, 0.0]);
        if let Some(s) = slopes.get_mut(row + 1) {
            *s = v;
        }
    }
    Ok(slopes)
}

/// The local bounding box (`[min, max]`) of one unplaced solid.
pub(crate) fn solid_local_bbox(solid: &SolidSpec) -> Result<[[f64; 3]; 2], Refusal> {
    match solid {
        SolidSpec::Box {
            length,
            width,
            height,
        } => {
            let (length, width, height) = (*length, *width, *height);
            Ok([
                [-length / 2.0, -width / 2.0, -height / 2.0],
                [length / 2.0, width / 2.0, height / 2.0],
            ])
        }
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => {
            let (radius, height) = (*radius, *height);
            match axis.as_str() {
                "x" => Ok([
                    [-height / 2.0, -radius, -radius],
                    [height / 2.0, radius, radius],
                ]),
                "y" => Ok([
                    [-radius, -height / 2.0, -radius],
                    [radius, height / 2.0, radius],
                ]),
                _ => Ok([
                    [-radius, -radius, -height / 2.0],
                    [radius, radius, height / 2.0],
                ]),
            }
        }
        SolidSpec::Sphere { radius } => {
            let radius = *radius;
            Ok([[-radius, -radius, -radius], [radius, radius, radius]])
        }
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => {
            let (r0, r1, height) = (*bottom_radius, *top_radius, *height);
            let radius = r0.max(r1);
            Ok([
                [-radius, -radius, -height / 2.0],
                [radius, radius, height / 2.0],
            ])
        }
        SolidSpec::Torus { major, minor } => {
            let (major, minor) = (*major, *minor);
            Ok([
                [-(major + minor), -(major + minor), -minor],
                [major + minor, major + minor, minor],
            ])
        }
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => lathe_wedge_bbox(profile, *arc_deg, *start_deg),
        SolidSpec::SectionLathe {
            profile,
            arc_deg,
            start_deg,
            ..
        } => lathe_wedge_bbox(profile, *arc_deg, *start_deg),
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => prism_bbox(profile, *amount, *both),
        SolidSpec::SectionPrism {
            profile,
            amount,
            both,
            ..
        } => prism_bbox(profile, *amount, *both),
        SolidSpec::TrimPrism {
            profile,
            amount,
            both,
            trim_curve,
            trim_net,
            tolerance,
        } => {
            if trim_net.is_empty() && !trim_curve.is_empty() {
                let spans = trim_prism_spans(profile, trim_curve, trim_net)?;
                return spline_prism_facts(&spans, *amount, *both).map(|(_, bbox, _)| bbox);
            }
            trim_amount_guard(*amount)?;
            crate::python::binding::trim_extrude_solid(
                profile, *amount, *both, trim_curve, trim_net, *tolerance,
            )
            .map(|facts| facts.bbox)
            .map_err(trim_binding_error_to_refusal)
        }
        SolidSpec::Loft {
            sections,
            closed,
            reconcile,
        } if split_loft_apexes(sections).is_some() => {
            // The cone over a section is the hull of the section and its
            // apex, so the box is the core's widened by the apexes.
            let (first, last, core) = split_loft_apexes(sections).ok_or(Refusal::Empty)?;
            let [mut min, mut max] = solid_local_bbox(&SolidSpec::Loft {
                sections: core,
                closed: *closed,
                reconcile: *reconcile,
            })?;
            for apex in first.into_iter().chain(last) {
                for k in 0..3 {
                    min[k] = min[k].min(apex[k]);
                    max[k] = max[k].max(apex[k]);
                }
            }
            Ok([min, max])
        }
        SolidSpec::Loft { sections, .. } => {
            if let Ok(validated) = loft_sections(sections) {
                let mut min = [f64::INFINITY; 3];
                let mut max = [f64::NEG_INFINITY; 3];
                for loop3 in &validated.loops {
                    let box3 = loop_bbox(loop3);
                    for axis in 0..3 {
                        min[axis] = min[axis].min(box3[0][axis]);
                        max[axis] = max[axis].max(box3[1][axis]);
                    }
                }
                if !min[0].is_finite() || !max[0].is_finite() {
                    return Err(Refusal::Empty);
                }
                return Ok([min, max]);
            }
            // WAVE-3-EXTRACTION-ARM: a rounded-section (line+arc) loft is
            // outside the polynomial span vocabulary. The ruled side surface
            // between two sections lies in the convex hull of their control
            // nets, so the union of the sections' rational control-point AABBs
            // is a sound enclosure of the extracted ruled carrier.
            if sections.iter().flatten().any(|edge| {
                matches!(
                    edge,
                    ProfileEdge::Circle { .. }
                        | ProfileEdge::Ellipse { .. }
                        | ProfileEdge::Arc { .. }
                )
            }) {
                let mut min = [f64::INFINITY; 3];
                let mut max = [f64::NEG_INFINITY; 3];
                for section in sections {
                    let box3 = conic_loop_enclosure(section)?;
                    for axis in 0..3 {
                        min[axis] = min[axis].min(box3[0][axis]);
                        max[axis] = max[axis].max(box3[1][axis]);
                    }
                }
                if !min[0].is_finite() || !max[0].is_finite() {
                    return Err(Refusal::Empty);
                }
                return Ok([min, max]);
            }
            // The ruled side surface is linear in the station axis, so the
            // exact AABB is the union of the section loops' exact AABBs; for
            // N > 2 the canonical v-interpolation can bulge past the sections,
            // so the surface's control-net AABB (the Bernstein convex-hull
            // enclosure) is unioned in.
            if sections.len() < 2 {
                return Err(open_smooth_loft());
            }
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for section in sections {
                let spans = spline_loop_spans(section)?;
                let box3 = spline_loop_bbox3(&spans)?;
                for axis in 0..3 {
                    min[axis] = min[axis].min(box3[0][axis]);
                    max[axis] = max[axis].max(box3[1][axis]);
                }
            }
            if sections.len() > 2 {
                let enclosure = nstation_control_enclosure(sections)?;
                for axis in 0..3 {
                    min[axis] = min[axis].min(enclosure[0][axis]);
                    max[axis] = max[axis].max(enclosure[1][axis]);
                }
            }
            if !min[0].is_finite() || !max[0].is_finite() {
                return Err(Refusal::Empty);
            }
            Ok([min, max])
        }
        SolidSpec::ScrewSweep {
            section,
            origin,
            axis,
            lead,
            turn,
        } => solid_local_bbox(&SolidSpec::Loft {
            sections: screw_stations(section, *origin, *axis, *lead, *turn),
            closed: false,
            reconcile: false,
        }),
        SolidSpec::Polyhedron { vertices, .. } => polyhedron_bbox(vertices),
        SolidSpec::Tube {
            radius,
            x_dir,
            y_dir,
            pieces,
        } => tube_bbox(*radius, (*x_dir, *y_dir), pieces),
        SolidSpec::SolidSweep { sweep } => solid_sweep_bbox(sweep),
        SolidSpec::Member {
            profile, stations, ..
        } => {
            let sections = member_sections(profile, stations)?;
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for section in &sections {
                let spans = spline_loop_spans(section)?;
                let box3 = spline_loop_bbox3(&spans)?;
                for ((min_axis, lo), (max_axis, hi)) in
                    min.iter_mut().zip(box3[0]).zip(max.iter_mut().zip(box3[1]))
                {
                    *min_axis = min_axis.min(lo);
                    *max_axis = max_axis.max(hi);
                }
            }
            if !min[0].is_finite() || !max[0].is_finite() {
                return Err(Refusal::Empty);
            }
            Ok([min, max])
        }
    }
}

/// The exact radial and axial extents of the closed profile region: the
/// radius interval `[r_min, r_max]` and the axial interval `[z_min, z_max]`.
/// For a spline edge the extrema are the cubic span extrema (solved from the
/// derivative roots), never a sampled bound.
fn lathe_profile_extents(profile: &[LatheEdge]) -> Result<([f64; 2], [f64; 2]), Refusal> {
    check_profile_edges(profile)?;
    let mut r_min = f64::INFINITY;
    let mut r_max = f64::NEG_INFINITY;
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    for edge in profile {
        match edge {
            LatheEdge::Line { a, b } => {
                for p in [a, b] {
                    r_min = r_min.min(p[0]);
                    r_max = r_max.max(p[0]);
                    z_min = z_min.min(p[1]);
                    z_max = z_max.max(p[1]);
                }
            }
            LatheEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                let [lo_r, hi_r, lo_z, hi_z] =
                    lathe_arc_box(*center, *radius, *start_angle, *end_angle);
                r_min = r_min.min(lo_r);
                r_max = r_max.max(hi_r);
                z_min = z_min.min(lo_z);
                z_max = z_max.max(hi_z);
            }
            LatheEdge::Spline {
                points, tangents, ..
            } => {
                let spans = spline_spans_t(points, tangents.as_ref())?;
                for span in &spans {
                    let r0 = span.r[0];
                    let r1 = span.r[0] + span.r[1] + span.r[2] + span.r[3];
                    r_min = r_min.min(r0).min(r1);
                    r_max = r_max.max(r0).max(r1);
                    for root in cubic_roots(&span.r) {
                        let vr =
                            span.r[0] + root * (span.r[1] + root * (span.r[2] + root * span.r[3]));
                        r_min = r_min.min(vr);
                        r_max = r_max.max(vr);
                    }
                    let z0 = span.z[0];
                    let z1 = span.z[0] + span.z[1] + span.z[2] + span.z[3];
                    z_min = z_min.min(z0).min(z1);
                    z_max = z_max.max(z0).max(z1);
                    for root in cubic_roots(&span.z) {
                        let vz =
                            span.z[0] + root * (span.z[1] + root * (span.z[2] + root * span.z[3]));
                        z_min = z_min.min(vz);
                        z_max = z_max.max(vz);
                    }
                }
            }
        }
    }
    if !r_min.is_finite() || !r_max.is_finite() || !z_min.is_finite() || !z_max.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(([r_min, r_max], [z_min, z_max]))
}

/// The exact local axis-aligned bbox of a lathe wedge swept over
/// `[start_deg, start_deg + arc_deg]`. The axial range is the profile's exact
/// axial extents; the transverse range is the support of `r cos` / `r sin`
/// over the swept sector, attained at the sector endpoints or at the cardinal
/// angles inside the sector. The full revolution reduces to the landed
/// symmetric `[-max_r, max_r]` box.
fn lathe_wedge_bbox(
    profile: &[LatheEdge],
    arc_deg: f64,
    start_deg: f64,
) -> Result<[[f64; 3]; 2], Refusal> {
    let arc = validate_lathe_arc(arc_deg, start_deg)?;
    let (r, z) = lathe_profile_extents(profile)?;
    if arc == 360.0 {
        return Ok([[-r[1], -r[1], z[0]], [r[1], r[1], z[1]]]);
    }
    let theta0 = start_deg.rem_euclid(360.0).to_radians();
    let theta1 = theta0 + arc.to_radians();
    let (min_x, max_x, min_y, max_y) = sector_extents(r[0], r[1], theta0, theta1);
    Ok([[min_x, min_y, z[0]], [max_x, max_y, z[1]]])
}

/// The support of `r cos(theta)` / `r sin(theta)` over `r in [r_min, r_max]`
/// and `theta in [theta0, theta1]`: the transverse AABB of the swept sector.
/// The extrema are attained at the sector endpoints or at the cardinal angles
/// inside the sector, so only those candidates are tested (exact, no sampling).
fn sector_extents(r_min: f64, r_max: f64, theta0: f64, theta1: f64) -> (f64, f64, f64, f64) {
    let half_pi = std::f64::consts::FRAC_PI_2;
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let first = (theta0 / half_pi).floor() as i64 - 1;
    let last = (theta1 / half_pi).ceil() as i64 + 1;
    let mut candidates: Vec<f64> = vec![theta0, theta1];
    let mut k = first;
    while k <= last {
        let angle = k as f64 * half_pi;
        if angle >= theta0 - 1e-12 && angle <= theta1 + 1e-12 {
            candidates.push(angle);
        }
        k += 1;
    }
    for theta in candidates {
        let (sin, cos) = theta.sin_cos();
        for radius in [r_min, r_max] {
            let x = radius * cos;
            let y = radius * sin;
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    (min_x, max_x, min_y, max_y)
}

/// Validates a lathe wedge's angular data: the arc is in `(0, 360]` and the
/// start is finite. An unanswerable angle is the typed envelope refusal, never
/// a silent full revolution or a clamped arc.
pub(crate) fn validate_lathe_arc(arc_deg: f64, start_deg: f64) -> Result<f64, Refusal> {
    if !arc_deg.is_finite() || arc_deg <= 0.0 || arc_deg > 360.0 || !start_deg.is_finite() {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    Ok(arc_deg)
}

/// The roots in `(0, 1)` of the derivative of the cubic with the given power
/// coefficients `c[0] + c[1] u + c[2] u^2 + c[3] u^3`.
fn cubic_roots(c: &[f64; 4]) -> Vec<f64> {
    let mut roots = Vec::with_capacity(2);
    let a = 3.0 * c[3];
    let b = 2.0 * c[2];
    let cc = c[1];
    if a == 0.0 {
        // Quadratic (or linear) derivative.
        if b != 0.0 {
            let root = -cc / b;
            if root > 0.0 && root < 1.0 {
                roots.push(root);
            }
        }
        return roots;
    }
    let disc = b * b - 4.0 * a * cc;
    if disc < 0.0 {
        return roots;
    }
    let sq = disc.sqrt();
    for root in [(-b + sq) / (2.0 * a), (-b - sq) / (2.0 * a)] {
        if root > 0.0 && root < 1.0 {
            roots.push(root);
        }
    }
    roots
}

// ---------------------------------------------------------------------------
// Spline-section loft facts: the certified smooth-volume arm
// (BRIDGE-LOFT-FACTS)
// ---------------------------------------------------------------------------
//
// A spline-section loft's exact volume is a kernel volume fact over the smooth
// surface's L1-extracted tensor-Bernstein patches (ADM-003). The bridge cannot
// name the kernel's `BSplineSurface<Vector4>` carrier directly (the one
// sanctioned crate edge exposes only the stabilized facade's plain-data
// entries), so it assembles the smooth surface's patches itself from the
// recorded section curves and submits every patch to the sanctioned
// `binding_volume_facts` entry, summing the certified brackets. The section
// curves are reconstructed exactly (chord-length parameters, clamped cubic,
// endpoint tangents from the degree-3 Lagrange interpolant Ã¢â‚¬â€ the same
// convention the landed lathe arm reconstructs `Edge.make_spline` with), never
// a flattening polygon.
//
// **The kernel-canonical N-station convention (MONO-2-NSTATION-LOFT).** The
// recorded section stack determines a canonical smooth surface exactly:
//
// * the station parameter `v_i` is the cumulative centroid-to-centroid chord
//   length of the section stack, normalized to `[0, 1]`;
// * the `u` direction is the landed per-section reconstruction (each recorded
//   span normalized to `[0, 1]`), unified across stations by span index only Ã¢â‚¬â€
//   the section curves are never approximated and a stack whose spans do not
//   match refuses typed;
// * the `v` direction is the unique global polynomial of degree `N - 1`
//   interpolating the section control rows for `N <= 9`, and the natural C2
//   cubic spline with knots AT the station parameters for `N >= 10`.
//
// This surface is certified as built; it is NOT claimed to reproduce OCC's
// tolerance-driven `GeomFill_AppSurf` approximant bit-for-bit. OCC's own
// smooth `ThruSections` is an approximation (chord-length parameters, C2,
// degree 2..8 fit-selected), so the recorded references adjudicate the
// canonical surface empirically at the census re-run, never by approximation
// inside this arm.

/// One reconstructed 3-D spline span in the power basis over `u in [0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpanPoly3 {
    /// The x component `x(u)`.
    pub(crate) x: [f64; 4],
    /// The y component `y(u)`.
    pub(crate) y: [f64; 4],
    /// The z component `z(u)`.
    pub(crate) z: [f64; 4],
}

/// The typed refusal of a loft carrier whose smooth surface the recorded data
/// does not determine (the open smooth carrier), never an approximation.
pub(crate) fn open_smooth_loft() -> Refusal {
    envelope_refuse!(
        Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
        ""
    )
}

/// The chord-length parameters of the 3-D samples.
fn chord_params3(points: &[[f64; 3]]) -> Vec<f64> {
    let mut params = Vec::with_capacity(points.len());
    params.push(0.0);
    for pair in points.windows(2) {
        let dx = pair[1][0] - pair[0][0];
        let dy = pair[1][1] - pair[0][1];
        let dz = pair[1][2] - pair[0][2];
        let next = params.last().copied().unwrap_or(0.0) + (dx * dx + dy * dy + dz * dz).sqrt();
        params.push(next);
    }
    params
}

/// The power-basis quadratic span through three samples at normalized
/// parameter `u1` (the 3-D specialization of the landed 2-D arm).
fn quadratic_span3(p0: f64, p1: f64, p2: f64, u1: f64, denom: f64) -> [f64; 4] {
    let q1 = (p1 - (1.0 - u1) * (1.0 - u1) * p0 - u1 * u1 * p2) / denom;
    [p0, 2.0 * (q1 - p0), p0 - 2.0 * q1 + p2, 0.0]
}

/// The reconstructed spans of the 3-D OCC interpolating curve through the
/// samples: the same fixed-order clamped cubic the landed lathe arm uses,
/// component-wise.
pub(crate) fn spline_spans3(points: &[[f64; 3]]) -> Result<Vec<SpanPoly3>, Refusal> {
    let n = points.len();
    if n < 2 {
        return Err(Refusal::Empty);
    }
    for p in points {
        if !p.iter().all(|c| c.is_finite()) {
            return Err(Refusal::Empty);
        }
    }
    let params = chord_params3(points);
    if n == 2 {
        let a = points[0];
        let b = points[1];
        return Ok(vec![SpanPoly3 {
            x: [a[0], b[0] - a[0], 0.0, 0.0],
            y: [a[1], b[1] - a[1], 0.0, 0.0],
            z: [a[2], b[2] - a[2], 0.0, 0.0],
        }]);
    }
    if n == 3 {
        let u1 = (params[1] - params[0]) / (params[2] - params[0]);
        let denom = 2.0 * u1 * (1.0 - u1);
        if denom == 0.0 || !denom.is_finite() {
            return Err(Refusal::Empty);
        }
        return Ok(vec![SpanPoly3 {
            x: quadratic_span3(points[0][0], points[1][0], points[2][0], u1, denom),
            y: quadratic_span3(points[0][1], points[1][1], points[2][1], u1, denom),
            z: quadratic_span3(points[0][2], points[1][2], points[2][2], u1, denom),
        }]);
    }
    let xy: Vec<[f64; 2]> = points.iter().map(|p| [p[0], p[1]]).collect();
    let xz: Vec<[f64; 2]> = points.iter().map(|p| [p[0], p[2]]).collect();
    let sxy = clamped_slopes(&xy, &params)?;
    let sxz = clamped_slopes(&xz, &params)?;
    let mut spans = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let h = params.get(i + 1).copied().ok_or(Refusal::Empty)?
            - params.get(i).copied().ok_or(Refusal::Empty)?;
        let p0 = points.get(i).ok_or(Refusal::Empty)?;
        let p1 = points.get(i + 1).ok_or(Refusal::Empty)?;
        let s0xy = sxy.get(i).ok_or(Refusal::Empty)?;
        let s1xy = sxy.get(i + 1).ok_or(Refusal::Empty)?;
        let s0xz = sxz.get(i).ok_or(Refusal::Empty)?;
        let s1xz = sxz.get(i + 1).ok_or(Refusal::Empty)?;
        spans.push(SpanPoly3 {
            x: hermite_power(p0[0], p1[0], h * s0xy[0], h * s1xy[0]),
            y: hermite_power(p0[1], p1[1], h * s0xy[1], h * s1xy[1]),
            z: hermite_power(p0[2], p1[2], h * s0xz[1], h * s1xz[1]),
        });
    }
    Ok(spans)
}

/// The degree-3 Bernstein controls of a power-basis cubic (exact degree
/// elevation is a no-op here: a lower-degree span carries zero high
/// coefficients).
fn cubic_bernstein(p: &[f64; 4]) -> [f64; 4] {
    [
        p[0],
        p[0] + p[1] / 3.0,
        p[0] + 2.0 * p[1] / 3.0 + p[2] / 3.0,
        p[0] + p[1] + p[2] + p[3],
    ]
}

/// The `4 x 3` Bernstein control row of one reconstructed span.
pub(crate) fn span3_bernstein(span: &SpanPoly3) -> [[f64; 3]; 4] {
    let bx = cubic_bernstein(&span.x);
    let by = cubic_bernstein(&span.y);
    let bz = cubic_bernstein(&span.z);
    [
        [bx[0], by[0], bz[0]],
        [bx[1], by[1], bz[1]],
        [bx[2], by[2], bz[2]],
        [bx[3], by[3], bz[3]],
    ]
}

/// The power-basis coefficients of a degree-3 Bernstein control row (the
/// exact inverse of [`cubic_bernstein`]).
fn bernstein_to_power3(b: &[f64; 4]) -> [f64; 4] {
    [
        b[0],
        3.0 * (b[1] - b[0]),
        3.0 * (b[2] - 2.0 * b[1] + b[0]),
        b[3] - 3.0 * b[2] + 3.0 * b[1] - b[0],
    ]
}

/// The exact de Casteljau subdivision of one scalar degree-3 Bernstein row at
/// the local parameter `a`: the two returned rows are the same polynomial
/// restricted to `[0, a]` and `[a, 1]`, each reparameterized to `[0, 1]`.
fn split_bernstein3(b: &[f64; 4], a: f64) -> ([f64; 4], [f64; 4]) {
    let b01 = b[0] + a * (b[1] - b[0]);
    let b12 = b[1] + a * (b[2] - b[1]);
    let b23 = b[2] + a * (b[3] - b[2]);
    let b012 = b01 + a * (b12 - b01);
    let b123 = b12 + a * (b23 - b12);
    let m = b012 + a * (b123 - b012);
    ([b[0], b01, b012, m], [m, b123, b23, b[3]])
}

/// The exact split of one reconstructed span at the local parameter `a`: the
/// two sub-spans are the same cubic restricted to `[0, a]` and `[a, 1]`,
/// reparameterized to `[0, 1]`. This is the landed exact-subdivision
/// discipline (MEM-1): the curve is unchanged at every parameter, never
/// resampled, never approximated.
fn split_span3(span: &SpanPoly3, a: f64) -> (SpanPoly3, SpanPoly3) {
    let (lx, rx) = split_bernstein3(&cubic_bernstein(&span.x), a);
    let (ly, ry) = split_bernstein3(&cubic_bernstein(&span.y), a);
    let (lz, rz) = split_bernstein3(&cubic_bernstein(&span.z), a);
    (
        SpanPoly3 {
            x: bernstein_to_power3(&lx),
            y: bernstein_to_power3(&ly),
            z: bernstein_to_power3(&lz),
        },
        SpanPoly3 {
            x: bernstein_to_power3(&rx),
            y: bernstein_to_power3(&ry),
            z: bernstein_to_power3(&rz),
        },
    )
}

/// The start point of one reconstructed span.
fn span_start3(span: &SpanPoly3) -> [f64; 3] {
    [span.x[0], span.y[0], span.z[0]]
}

/// The end point of one reconstructed span.
fn span_end3(span: &SpanPoly3) -> [f64; 3] {
    [
        span.x[0] + span.x[1] + span.x[2] + span.x[3],
        span.y[0] + span.y[1] + span.y[2] + span.y[3],
        span.z[0] + span.z[1] + span.z[2] + span.z[3],
    ]
}

/// The normalized chord-length breakpoints of one closed reconstructed loop:
/// `breaks[i]` is the cumulative chord length at the start of span `i` divided
/// by the loop's total chord length, so `breaks[0] == 0` and the closing
/// boundary is `1`. The clamped-cubic reconstruction is chord-length
/// parameterized, so these are exactly the loop's own u-knots.
fn loop_chord_breaks(loop3: &[SpanPoly3]) -> Result<Vec<f64>, Refusal> {
    if loop3.is_empty() {
        return Err(Refusal::Empty);
    }
    let mut cum = Vec::with_capacity(loop3.len() + 1);
    cum.push(0.0f64);
    let mut total = 0.0f64;
    let mut prev = span_start3(loop3.first().ok_or(Refusal::Empty)?);
    for span in loop3 {
        let end = span_end3(span);
        total += v3_norm(v3_sub(end, prev));
        cum.push(total);
        prev = end;
    }
    if !(total > 0.0) || !total.is_finite() {
        return Err(open_smooth_loft());
    }
    for c in &mut cum {
        *c /= total;
    }
    Ok(cum)
}

/// Splits one closed reconstructed loop so that its span boundaries include
/// every parameter of `targets` (sorted, deduplicated, strictly inside
/// `(0, 1)`). Existing span boundaries are kept; each added boundary is an
/// exact de Casteljau subdivision, so the loop is the same curve.
fn refine_loop_at(loop3: &[SpanPoly3], targets: &[f64]) -> Result<Vec<SpanPoly3>, Refusal> {
    let breaks = loop_chord_breaks(loop3)?;
    let mut out: Vec<SpanPoly3> = Vec::with_capacity(loop3.len() + targets.len());
    for (i, span) in loop3.iter().enumerate() {
        let lo = *breaks.get(i).ok_or(Refusal::Empty)?;
        let hi = *breaks.get(i + 1).ok_or(Refusal::Empty)?;
        if !(hi > lo) {
            return Err(open_smooth_loft());
        }
        let mut locals: Vec<f64> = Vec::new();
        for &t in targets {
            if t > lo && t < hi {
                locals.push((t - lo) / (hi - lo));
            }
        }
        if locals.is_empty() {
            out.push(*span);
            continue;
        }
        locals.sort_by(f64::total_cmp);
        locals.dedup();
        let mut cur = *span;
        let mut base = 0.0f64;
        let mut width = 1.0f64;
        for u in locals {
            let a = (u - base) / width;
            if !(a > 0.0) || !(a < 1.0) {
                continue;
            }
            let (left, right) = split_span3(&cur, a);
            out.push(left);
            let new_width = (base + width) - u;
            base = u;
            width = new_width;
            cur = right;
        }
        out.push(cur);
    }
    Ok(out)
}

/// The exact u-unification of a section stack: every section is refined at the
/// union of the sections' own normalized chord-length breakpoints, so after
/// refinement every section carries the same spans and the spans correspond
/// 1:1 across stations. Each section curve is unchanged by the refinement (a
/// split cubic is the same polynomial restricted); no resampling, no
/// tolerance.
///
/// The returned flag is `true` iff the union refinement actually engaged. The
/// gate is the landed arm's own refusal condition â€” the span counts differ â€”
/// so a stack the landed arm already constructs is returned unchanged and
/// every downstream fact keeps the landed positional path bit-for-bit. This is
/// deliberate: the union law changes the u-parameter correspondence, so
/// engaging it on an already-constructing stack would change that row's facts.
/// Measured on f1/cockpit (1378 loft nodes, all equal-span), the
/// breakpoint-difference criterion changes those facts and breaks the row's
/// construction; see RESULT.json `judgement_correction_1`. The bit-identity
/// promise is therefore scoped to equal-span stacks, and the exact
/// shared-breakpoint correspondence is used exactly where the landed arm
/// refused.
///
/// NOTE on the packet law: the recorded sections are chord-length clamped
/// cubics whose knots are their own samples. The recorded sample sets are NOT
/// nested across stations (the corpus densifies each station independently),
/// so the finest section's breakpoint set is NOT a superset of the others':
/// refining at the finest's set alone would leave the coarser sections'
/// interior knots in place and the span counts would still differ. The shared
/// breakpoint set that actually makes the spans correspond 1:1 is the union,
/// which is what this function builds. See RESULT.json.
pub(crate) fn unify_loft_loops(
    loops: &[Vec<SpanPoly3>],
) -> Result<(Vec<Vec<SpanPoly3>>, bool), Refusal> {
    let first = loops.first().ok_or(Refusal::Empty)?;
    if first.is_empty() {
        return Err(open_smooth_loft());
    }
    if loops.iter().all(|loop3| loop3.len() == first.len()) {
        return Ok((loops.to_vec(), false));
    }
    let mut targets: Vec<f64> = Vec::new();
    for loop3 in loops {
        for b in loop_chord_breaks(loop3)? {
            if b > 0.0 && b < 1.0 {
                targets.push(b);
            }
        }
    }
    targets.sort_by(f64::total_cmp);
    targets.dedup();
    let mut out = Vec::with_capacity(loops.len());
    for loop3 in loops {
        out.push(refine_loop_at(loop3, &targets)?);
    }
    Ok((out, true))
}

/// The 5-point Gauss-Legendre nodes on `[0, 1]`.
const GAUSS5_NODES01: [f64; 5] = [
    0.046_910_077_030_668_0,
    0.230_765_344_947_158_5,
    0.5,
    0.769_234_655_052_841_5,
    0.953_089_922_969_332_0,
];

/// The 5-point Gauss-Legendre weights on `[0, 1]`.
const GAUSS5_WEIGHTS01: [f64; 5] = [
    0.118_463_442_528_094_6,
    0.239_314_335_249_683_2,
    0.284_444_444_444_444_4,
    0.239_314_335_249_683_2,
    0.118_463_442_528_094_6,
];

/// The degree-`d` Bernstein basis values at `t`.
fn bernstein_basis(d: usize, t: f64) -> Vec<f64> {
    let s = 1.0 - t;
    let mut out = vec![0.0f64; d + 1];
    let mut ti = 1.0f64;
    for (i, value) in out.iter_mut().enumerate() {
        *value = binomial_f64(d, i) * ti * s.powi((d - i) as i32);
        ti *= t;
    }
    out
}

/// Evaluates a tensor-Bernstein control grid at `(u, v)`.
fn tensor_bernstein_eval3(grid: &[Vec<[f64; 3]>], u: f64, v: f64) -> [f64; 3] {
    let bu = bernstein_basis(grid.len().saturating_sub(1), u);
    let bv = bernstein_basis(grid.first().map(Vec::len).unwrap_or(0).saturating_sub(1), v);
    let mut out = [0.0f64; 3];
    for (i, row) in grid.iter().enumerate() {
        for (j, control) in row.iter().enumerate() {
            let w = bu.get(i).copied().unwrap_or(0.0) * bv.get(j).copied().unwrap_or(0.0);
            out[0] += w * control[0];
            out[1] += w * control[1];
            out[2] += w * control[2];
        }
    }
    out
}

/// The `u`-directional Bernstein derivative grid.
fn deriv_grid_u(grid: &[Vec<[f64; 3]>]) -> Vec<Vec<[f64; 3]>> {
    let rows = grid.len();
    if rows < 2 {
        return vec![vec![[0.0f64; 3]; grid.first().map(Vec::len).unwrap_or(0)]];
    }
    let d = (rows - 1) as f64;
    let mut out = Vec::with_capacity(rows - 1);
    for i in 0..(rows - 1) {
        let mut row = Vec::with_capacity(grid[i].len());
        for j in 0..grid[i].len() {
            row.push([
                d * (grid[i + 1][j][0] - grid[i][j][0]),
                d * (grid[i + 1][j][1] - grid[i][j][1]),
                d * (grid[i + 1][j][2] - grid[i][j][2]),
            ]);
        }
        out.push(row);
    }
    out
}

/// The `v`-directional Bernstein derivative grid.
fn deriv_grid_v(grid: &[Vec<[f64; 3]>]) -> Vec<Vec<[f64; 3]>> {
    let cols = grid.first().map(Vec::len).unwrap_or(0);
    if cols < 2 {
        return vec![vec![[0.0f64; 3]; 1]; grid.len()];
    }
    let d = (cols - 1) as f64;
    grid.iter()
        .map(|row| {
            let mut out = Vec::with_capacity(cols - 1);
            for j in 0..(cols - 1) {
                out.push([
                    d * (row[j + 1][0] - row[j][0]),
                    d * (row[j + 1][1] - row[j][1]),
                    d * (row[j + 1][2] - row[j][2]),
                ]);
            }
            out
        })
        .collect()
}

/// The exact divergence-form side flux of one unit-weight tensor-Bernstein
/// patch, by 5x5 Gauss-Legendre quadrature on the unit square. The integrand
/// `(1/3) X.(Xu x Xv)` is bidegree `(3 + (du + dv), 3 + (du + dv))`; for the
/// cubic `v` spans this arm produces (`dv = 3`) it is bidegree (8, 8), and
/// 5-point Gauss is exact through degree 9 per axis. This is the same exact
/// polynomial integral the sanctioned `volume_facts` binding certifies for a
/// unit-weight patch (its bracket is degenerate at the exact value); the
/// quadrature only avoids the binding's per-patch exact-`Expansion` arithmetic
/// when the exact u-unification inflates the patch count past the door budget.
pub(crate) fn gauss_patch_flux(grid: &[Vec<[f64; 3]>]) -> f64 {
    let gu = deriv_grid_u(grid);
    let gv = deriv_grid_v(grid);
    let mut total = 0.0f64;
    for (iu, &u) in GAUSS5_NODES01.iter().enumerate() {
        for (iv, &v) in GAUSS5_NODES01.iter().enumerate() {
            let s = tensor_bernstein_eval3(grid, u, v);
            let su = tensor_bernstein_eval3(&gu, u, v);
            let sv = tensor_bernstein_eval3(&gv, u, v);
            total +=
                GAUSS5_WEIGHTS01[iu] * GAUSS5_WEIGHTS01[iv] * v3_dot(s, v3_cross(su, sv)) / 3.0;
        }
    }
    total
}

/// The line spans of a deterministic closed vertex tessellation.
fn linear_spans(verts: &[[f64; 3]]) -> Vec<SpanPoly3> {
    let count = verts.len();
    let mut spans = Vec::with_capacity(count);
    for i in 0..count {
        let a = verts[i];
        let b = verts[(i + 1) % count];
        spans.push(SpanPoly3 {
            x: [a[0], b[0] - a[0], 0.0, 0.0],
            y: [a[1], b[1] - a[1], 0.0, 0.0],
            z: [a[2], b[2] - a[2], 0.0, 0.0],
        });
    }
    spans
}

/// The recorded start and end of one section edge (the curve's traversal).
/// `None` for a carrier the section loop does not consume as a span.
pub(crate) fn profile_edge_endpoints(edge: &ProfileEdge) -> Option<([f64; 3], [f64; 3])> {
    match edge {
        ProfileEdge::Line { a, b } => Some((*a, *b)),
        ProfileEdge::Spline { points, .. } => Some((*points.first()?, *points.last()?)),
        ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. } | ProfileEdge::Arc { .. } => None,
    }
}

/// The same recorded section edge traversed in the opposite direction: a line
/// swaps its endpoints and a spline reverses its defining samples. The
/// reconstruction of a reversed edge is the exact reverse curve (the clamped
/// cubic interpolation is symmetric in its data), never a re-approximation.
fn reverse_profile_edge(edge: &ProfileEdge) -> ProfileEdge {
    match edge {
        ProfileEdge::Line { a, b } => ProfileEdge::Line { a: *b, b: *a },
        ProfileEdge::Spline { points, net } => ProfileEdge::Spline {
            points: points.iter().rev().copied().collect(),
            net: net.as_ref().map(crate::bd_bridge::SplineNet::reversed),
        },
        other => other.clone(),
    }
}

/// Orients a recorded section boundary into one connected closed ring.
///
/// A section is a CLOSED loop of mixed line/spline edges, but the authoring
/// surface may record its edges without a consistent traversal: `top + tail +
/// bottom` records both spline surfaces from the same start vertex, so the
/// closing edge must be reversed before the ring connects. Starting from the
/// first recorded edge, each following edge is chosen as the first remaining
/// edge whose start meets the running end (kept) or whose end meets it
/// (reversed). A boundary already recorded as a connected loop keeps its
/// recorded order bit-for-bit; a boundary that cannot be connected refuses
/// typed naming the open carrier.
pub(crate) fn orient_profile_ring(profile: &[ProfileEdge]) -> Result<Vec<ProfileEdge>, Refusal> {
    let mut scale = 0.0f64;
    for edge in profile {
        let (a, b) = profile_edge_endpoints(edge).ok_or_else(open_smooth_loft)?;
        for p in [a, b] {
            for c in p {
                if !c.is_finite() {
                    return Err(Refusal::Empty);
                }
                scale = scale.max(c.abs());
            }
        }
    }
    let tol = 1e-9 * (1.0 + scale);
    let mut remaining: Vec<ProfileEdge> = profile.to_vec();
    let first = remaining.remove(0);
    let mut ring: Vec<ProfileEdge> = vec![first];
    let mut current_end = profile_edge_endpoints(ring.first().ok_or(Refusal::Empty)?)
        .ok_or(Refusal::Empty)?
        .1;
    while !remaining.is_empty() {
        let mut chosen: Option<(usize, bool)> = None;
        for (index, edge) in remaining.iter().enumerate() {
            let (start, end) = profile_edge_endpoints(edge).ok_or(Refusal::Empty)?;
            if v3_norm(v3_sub(current_end, start)) <= tol {
                chosen = Some((index, false));
                break;
            }
            if v3_norm(v3_sub(current_end, end)) <= tol {
                chosen = Some((index, true));
                break;
            }
        }
        let Some((index, reversed)) = chosen else {
            return Err(open_smooth_loft());
        };
        let mut edge = remaining.remove(index);
        if reversed {
            edge = reverse_profile_edge(&edge);
        }
        current_end = profile_edge_endpoints(&edge).ok_or(Refusal::Empty)?.1;
        ring.push(edge);
    }
    Ok(ring)
}

/// The reconstructed spans of a closed section loop (line and spline edges),
/// with the exact seam closure checked. Every edge's recorded end must meet the
/// next edge's recorded start and the last must return to the first. The
/// recorded edges are first oriented into one connected ring (see
/// [`orient_profile_ring`]); a single spline edge is a closed ring whose
/// defining samples close on the start vertex (the landed spline-profile
/// extrude convention).
pub(crate) fn spline_loop_spans(profile: &[ProfileEdge]) -> Result<Vec<SpanPoly3>, Refusal> {
    if profile.is_empty() {
        return Err(Refusal::Empty);
    }
    // A single circle or ellipse edge is tessellated deterministically into
    // line spans for the arms that consume a span loop (closure is exact by
    // construction).
    if let [
        ProfileEdge::Circle {
            center,
            radius,
            normal,
        },
    ] = profile
    {
        let (_circle, verts) = circle_from_edge(*center, *radius, *normal)?;
        return Ok(linear_spans(&verts));
    }
    if let [
        ProfileEdge::Ellipse {
            center,
            x_radius,
            y_radius,
            normal,
            x_dir,
        },
    ] = profile
    {
        let (_ellipse, verts) = ellipse_from_edge(*center, *x_radius, *y_radius, *normal, *x_dir)?;
        return Ok(linear_spans(&verts));
    }
    // A single spline edge is the corpus's periodic outline carrier: the
    // section is a closed ring through its defining samples, closed on the
    // start vertex (the landed spline-profile extrude convention).
    if let [ProfileEdge::Spline { points, .. }] = profile {
        return closed_spline_spans(points);
    }
    if profile.iter().any(|edge| {
        matches!(
            edge,
            ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. } | ProfileEdge::Arc { .. }
        )
    }) {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    let ring = orient_profile_ring(profile)?;
    let mut spans: Vec<SpanPoly3> = Vec::new();
    let mut starts: Vec<[f64; 3]> = Vec::new();
    let mut ends: Vec<[f64; 3]> = Vec::new();
    for edge in &ring {
        match edge {
            ProfileEdge::Line { a, b } => {
                if !a.iter().all(|c| c.is_finite()) || !b.iter().all(|c| c.is_finite()) {
                    return Err(Refusal::Empty);
                }
                starts.push(*a);
                ends.push(*b);
                spans.push(SpanPoly3 {
                    x: [a[0], b[0] - a[0], 0.0, 0.0],
                    y: [a[1], b[1] - a[1], 0.0, 0.0],
                    z: [a[2], b[2] - a[2], 0.0, 0.0],
                });
            }
            ProfileEdge::Spline { points, .. } => {
                if points.len() < 2 {
                    return Err(Refusal::Empty);
                }
                starts.push(*points.first().ok_or(Refusal::Empty)?);
                ends.push(*points.last().ok_or(Refusal::Empty)?);
                spans.extend(spline_spans3(points)?);
            }
            // Mixed conic/arc edges were rejected above; a lone circle or
            // ellipse returns early with its deterministic tessellation.
            ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. } | ProfileEdge::Arc { .. } => {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    ""
                ));
            }
        }
    }
    let count = starts.len();
    if count < 2 {
        return Err(open_smooth_loft());
    }
    let mut scale = 0.0f64;
    for p in starts.iter().chain(ends.iter()) {
        for c in p {
            scale = scale.max(c.abs());
        }
    }
    let tol = 1e-9 * (1.0 + scale);
    for i in 0..count {
        let next = starts.get((i + 1) % count).ok_or(Refusal::Empty)?;
        let gap = v3_norm(v3_sub(*ends.get(i).ok_or(Refusal::Empty)?, *next));
        if !(gap <= tol) {
            return Err(open_smooth_loft());
        }
    }
    Ok(spans)
}

/// The closed span loop of a single spline section edge. The defining samples
/// are closed on the start vertex (the landed spline-profile extrude
/// convention: a periodic outline records no duplicated closing sample, so the
/// first sample is appended before the clamped-cubic reconstruction). An open
/// carrier with fewer than three defining samples refuses typed.
fn closed_spline_spans(points: &[[f64; 3]]) -> Result<Vec<SpanPoly3>, Refusal> {
    if points.len() < 3 {
        return Err(Refusal::Empty);
    }
    let mut scale = 0.0f64;
    for p in points {
        for c in p {
            if !c.is_finite() {
                return Err(Refusal::Empty);
            }
            scale = scale.max(c.abs());
        }
    }
    let mut closed = points.to_vec();
    let first = *points.first().ok_or(Refusal::Empty)?;
    let last = *points.last().ok_or(Refusal::Empty)?;
    if v3_norm(v3_sub(last, first)) > 1e-9 * (1.0 + scale) {
        closed.push(first);
    }
    spline_spans3(&closed)
}

/// The exact `int_0^1 a(u) b(u) du` of two power-basis polynomials.
fn poly_integral(a: &[f64; 4], b: &[f64; 4]) -> f64 {
    let mut acc = 0.0;
    for (i, ai) in a.iter().enumerate() {
        for (j, bj) in b.iter().enumerate() {
            acc += ai * bj / ((i + j + 1) as f64);
        }
    }
    acc
}

/// The signed half area moment `(1/2) int_0^1 r(u) x r'(u) du` of one span.
fn span_area_moment(span: &SpanPoly3) -> [f64; 3] {
    let dx = [span.x[1], 2.0 * span.x[2], 3.0 * span.x[3], 0.0];
    let dy = [span.y[1], 2.0 * span.y[2], 3.0 * span.y[3], 0.0];
    let dz = [span.z[1], 2.0 * span.z[2], 3.0 * span.z[3], 0.0];
    [
        0.5 * (poly_integral(&span.y, &dz) - poly_integral(&span.z, &dy)),
        0.5 * (poly_integral(&span.z, &dx) - poly_integral(&span.x, &dz)),
        0.5 * (poly_integral(&span.x, &dy) - poly_integral(&span.y, &dx)),
    ]
}

/// The signed area vector of a closed reconstructed loop (Green's theorem).
pub(crate) fn spline_loop_area_vector(spans: &[SpanPoly3]) -> [f64; 3] {
    let mut area = [0.0f64; 3];
    for span in spans {
        let moment = span_area_moment(span);
        area[0] += moment[0];
        area[1] += moment[1];
        area[2] += moment[2];
    }
    area
}

/// The exact local AABB of a closed reconstructed loop: the span endpoints plus
/// every interior extremum of each cubic component.
pub(crate) fn spline_loop_bbox3(spans: &[SpanPoly3]) -> Result<[[f64; 3]; 2], Refusal> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for span in spans {
        for (axis, coeffs) in [&span.x, &span.y, &span.z].into_iter().enumerate() {
            let start = coeffs[0];
            let end = coeffs[0] + coeffs[1] + coeffs[2] + coeffs[3];
            min[axis] = min[axis].min(start).min(end);
            max[axis] = max[axis].max(start).max(end);
            for root in cubic_roots(coeffs) {
                let value = coeffs[0] + root * (coeffs[1] + root * (coeffs[2] + root * coeffs[3]));
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }
    }
    if !min[0].is_finite() || !max[0].is_finite() {
        return Err(Refusal::Empty);
    }
    Ok([min, max])
}

// LP-ENV-SPLINE-1: the exact planar polynomial-spline profile accumulator.
//
// `Edge.make_spline(points)` with no tangents/weights records a NON-RATIONAL
// (polynomial) interpolating B-spline; the landed clamped-cubic reconstruction
// (`spline_spans3`) decomposes it exactly into polynomial spans on `[0, 1]`.
// For a planar polynomial curve `(x(u), y(u))` the Green's-theorem area
// moment `0.5 int (x y' - y x') du` is exact in the power basis, so a
// line+spline prism loop extends the landed `area_vec` arm exactly -- no
// flattening, no samples-as-polygon. A weighted (rational) carrier or a
// decomposition beyond the recorded segment budget refuses the named
// `RationalProfileSpline` case instead of being approximated.

/// LP-ENV-SPLINE-1: the recorded segment budget of one profile spline edge's
/// exact polynomial decomposition (one cubic span per interpolation interval).
/// A carrier whose decomposition would exceed this refuses the named
/// `RationalProfileSpline` case rather than allocating an unbounded loop.
const PROFILE_SPLINE_SEGMENT_CAP: usize = 4096;

/// LP-ENV-SPLINE-1: the named refusal of an inexact-by-construction profile
/// spline carrier. Distinct from the generic `NonCanonicalCarrier`: a
/// polynomial spline edge is exactly decomposable, so a refusal here names a
/// genuinely non-polynomial (rational/weighted) carrier or a decomposition
/// that would exceed the recorded segment budget. Never approximated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileSplineRefusal {
    /// The spline edge arrived weighted (rational), or its decomposition
    /// exceeded the recorded segment budget.
    RationalProfileSpline,
}

/// LP-ENV-SPLINE-1: the guard over one recorded spline edge's defining data.
/// A weighted (rational) carrier (any weight differing from one) or an
/// out-of-budget decomposition refuses the named `RationalProfileSpline`
/// case; a polynomial carrier within budget is admitted.
pub fn profile_spline_guard(
    points: &[[f64; 3]],
    weights: Option<&[f64]>,
) -> Result<(), ProfileSplineRefusal> {
    if let Some(weights) = weights {
        if weights.len() != points.len()
            || weights
                .iter()
                .any(|w| !w.is_finite() || (*w - 1.0).abs() > 1.0e-12)
        {
            return Err(ProfileSplineRefusal::RationalProfileSpline);
        }
    }
    if points.len().saturating_sub(1) > PROFILE_SPLINE_SEGMENT_CAP {
        return Err(ProfileSplineRefusal::RationalProfileSpline);
    }
    Ok(())
}

/// LP-ENV-SPLINE-1: the exact Green's-theorem half-area vector of one
/// power-basis cubic span on `[0, 1]`. Exposed for the exactness fixture.
#[allow(dead_code)]
pub fn cubic_span_area_moment(x: [f64; 4], y: [f64; 4], z: [f64; 4]) -> [f64; 3] {
    span_area_moment(&SpanPoly3 { x, y, z })
}

/// LP-ENV-SPLINE-1: the reconstructed power-basis spans `[x, y, z]` of a
/// closed line+spline profile (the landed clamped-cubic convention). Exposed
/// for the independent quadrature fixture.
#[allow(dead_code)]
pub fn profile_spline_power_spans(profile: &[ProfileEdge]) -> Result<Vec<[[f64; 4]; 3]>, Refusal> {
    let spans = spline_loop_spans(profile)?;
    Ok(spans.iter().map(|span| [span.x, span.y, span.z]).collect())
}

/// LP-ENV-SPLINE-1: the exact signed area vector of a closed line+spline
/// profile.
#[allow(dead_code)]
pub fn profile_spline_area_vector(profile: &[ProfileEdge]) -> Result<[f64; 3], Refusal> {
    let spans = spline_loop_spans(profile)?;
    Ok(spline_loop_area_vector(&spans))
}

/// LP-ENV-SPLINE-1: the exact area of a closed line+spline profile.
#[allow(dead_code)]
pub fn profile_spline_area(profile: &[ProfileEdge]) -> Result<f64, Refusal> {
    let area_vec = profile_spline_area_vector(profile)?;
    let area = v3_norm(area_vec);
    if !(area > 0.0) || !area.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(area)
}

/// LP-ENV-SPLINE-1: the exact local AABB of a closed line+spline profile.
#[allow(dead_code)]
pub fn profile_spline_bbox(profile: &[ProfileEdge]) -> Result<[[f64; 3]; 2], Refusal> {
    let spans = spline_loop_spans(profile)?;
    spline_loop_bbox3(&spans)
}

/// LP-ENV-SPLINE-1: the exact prism volume over a closed profile (the landed
/// `prism_geom` arm), exposed so the fixture can exercise the un-refused gate.
#[allow(dead_code)]
pub fn profile_prism_volume(
    profile: &[ProfileEdge],
    amount: f64,
    both: bool,
) -> Result<f64, Refusal> {
    Ok(prism_geom(profile, amount, both)?.volume)
}

/// The binomial coefficient `C(n, k)` as an `f64` (exact for the small degrees
/// this arm uses; `0` when `k > n`).
fn binomial_f64(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut out = 1.0f64;
    for i in 0..k {
        out = out * (n - i) as f64 / (i + 1) as f64;
    }
    out
}

/// Solves the dense `n x n` system `a x = b` in place (Gaussian elimination
/// with partial pivoting); `a` is destroyed and `b` becomes the solution. A
/// singular system refuses typed. Deterministic, fixed pivot order.
fn solve_dense(a: &mut [Vec<f64>], b: &mut [f64]) -> Result<(), Refusal> {
    let n = b.len();
    if a.len() != n {
        return Err(Refusal::Empty);
    }
    for col in 0..n {
        let mut piv = col;
        let mut best = a
            .get(col)
            .and_then(|row| row.get(col))
            .copied()
            .unwrap_or(0.0)
            .abs();
        for row in (col + 1)..n {
            let value = a
                .get(row)
                .and_then(|r| r.get(col))
                .copied()
                .unwrap_or(0.0)
                .abs();
            if value > best {
                best = value;
                piv = row;
            }
        }
        if !(best > 0.0) {
            return Err(open_smooth_loft());
        }
        if piv != col {
            a.swap(piv, col);
            b.swap(piv, col);
        }
        let pivot = a
            .get(col)
            .and_then(|row| row.get(col))
            .copied()
            .ok_or(Refusal::Empty)?;
        let pivot_row = a.get(col).cloned().ok_or(Refusal::Empty)?;
        let rhs_col = *b.get(col).ok_or(Refusal::Empty)?;
        for row in (col + 1)..n {
            let factor = a.get(row).and_then(|r| r.get(col)).copied().unwrap_or(0.0) / pivot;
            if let Some(r) = a.get_mut(row) {
                for (cell, p) in r.iter_mut().zip(pivot_row.iter()) {
                    *cell -= factor * p;
                }
            }
            *b.get_mut(row).ok_or(Refusal::Empty)? -= factor * rhs_col;
        }
    }
    for row in (0..n).rev() {
        let mut sum = *b.get(row).ok_or(Refusal::Empty)?;
        let r = a.get(row).ok_or(Refusal::Empty)?;
        for col in (row + 1)..n {
            sum -= r.get(col).copied().unwrap_or(0.0) * *b.get(col).ok_or(Refusal::Empty)?;
        }
        let diag = r.get(row).copied().unwrap_or(0.0);
        if !(diag.abs() > 0.0) {
            return Err(open_smooth_loft());
        }
        *b.get_mut(row).ok_or(Refusal::Empty)? = sum / diag;
    }
    Ok(())
}

/// The Bernstein coefficients (degree `n - 1`) of the unique polynomial
/// interpolating `values` at the strictly increasing nodes `v`.
fn bernstein_interp_global(values: &[[f64; 3]], v: &[f64]) -> Result<Vec<[f64; 3]>, Refusal> {
    let n = values.len();
    if n == 0 || v.len() != n {
        return Err(Refusal::Empty);
    }
    // The Bernstein collocation matrix `B_j^{n-1}(v_i)`.
    let mut collocation = vec![vec![0.0f64; n]; n];
    for (i, node) in v.iter().enumerate() {
        let row = collocation.get_mut(i).ok_or(Refusal::Empty)?;
        for (j, cell) in row.iter_mut().enumerate() {
            let mut value = binomial_f64(n - 1, j);
            for _ in 0..j {
                value *= *node;
            }
            for _ in 0..(n - 1 - j) {
                value *= 1.0 - *node;
            }
            *cell = value;
        }
    }
    let mut out = vec![[0.0f64; 3]; n];
    for comp in 0..3 {
        let mut rhs: Vec<f64> = values
            .iter()
            .map(|p| match comp {
                0 => p[0],
                1 => p[1],
                _ => p[2],
            })
            .collect();
        let mut matrix = collocation.clone();
        solve_dense(&mut matrix, &mut rhs)?;
        for (slot, value) in out.iter_mut().zip(rhs.iter()) {
            match comp {
                0 => slot[0] = *value,
                1 => slot[1] = *value,
                _ => slot[2] = *value,
            }
        }
    }
    Ok(out)
}

/// The natural C2 cubic spline's second derivatives `M_i = y''(v_i)` at the
/// nodes: the standard banded second-derivative system with natural ends
/// (`M_0 = M_{n-1} = 0`), solved by the Thomas algorithm, one `R^3` value per
/// node.
fn natural_spline_second_derivs(values: &[[f64; 3]], h: &[f64]) -> Result<Vec<[f64; 3]>, Refusal> {
    let n = values.len();
    let mut m = vec![[0.0f64; 3]; n];
    if n <= 2 {
        return Ok(m);
    }
    let inner = n - 2;
    let mut lower = vec![0.0f64; inner];
    let mut diag = vec![0.0f64; inner];
    let mut upper = vec![0.0f64; inner];
    let mut rhs = vec![[0.0f64; 3]; inner];
    for i in 0..inner {
        let node = i + 1;
        let hm = *h.get(node - 1).ok_or(Refusal::Empty)?;
        let hp = *h.get(node).ok_or(Refusal::Empty)?;
        let ym = *values.get(node - 1).ok_or(Refusal::Empty)?;
        let y0 = *values.get(node).ok_or(Refusal::Empty)?;
        let yp = *values.get(node + 1).ok_or(Refusal::Empty)?;
        *lower.get_mut(i).ok_or(Refusal::Empty)? = hm;
        *diag.get_mut(i).ok_or(Refusal::Empty)? = 2.0 * (hm + hp);
        *upper.get_mut(i).ok_or(Refusal::Empty)? = hp;
        *rhs.get_mut(i).ok_or(Refusal::Empty)? = [
            6.0 * ((yp[0] - y0[0]) / hp - (y0[0] - ym[0]) / hm),
            6.0 * ((yp[1] - y0[1]) / hp - (y0[1] - ym[1]) / hm),
            6.0 * ((yp[2] - y0[2]) / hp - (y0[2] - ym[2]) / hm),
        ];
    }
    for i in 1..inner {
        let w = *lower.get(i).ok_or(Refusal::Empty)? / *diag.get(i - 1).ok_or(Refusal::Empty)?;
        let u = *upper.get(i - 1).ok_or(Refusal::Empty)?;
        *diag.get_mut(i).ok_or(Refusal::Empty)? -= w * u;
        let prev = *rhs.get(i - 1).ok_or(Refusal::Empty)?;
        let cur = rhs.get_mut(i).ok_or(Refusal::Empty)?;
        cur[0] -= w * prev[0];
        cur[1] -= w * prev[1];
        cur[2] -= w * prev[2];
    }
    let mut x = vec![[0.0f64; 3]; inner];
    let last = inner - 1;
    let d_last = *diag.get(last).ok_or(Refusal::Empty)?;
    if !(d_last.abs() > 0.0) {
        return Err(open_smooth_loft());
    }
    let r_last = *rhs.get(last).ok_or(Refusal::Empty)?;
    if let Some(slot) = x.get_mut(last) {
        *slot = [r_last[0] / d_last, r_last[1] / d_last, r_last[2] / d_last];
    }
    for i in (0..last).rev() {
        let d = *diag.get(i).ok_or(Refusal::Empty)?;
        let u = *upper.get(i).ok_or(Refusal::Empty)?;
        let next = *x.get(i + 1).ok_or(Refusal::Empty)?;
        let r = *rhs.get(i).ok_or(Refusal::Empty)?;
        if let Some(slot) = x.get_mut(i) {
            *slot = [
                (r[0] - u * next[0]) / d,
                (r[1] - u * next[1]) / d,
                (r[2] - u * next[2]) / d,
            ];
        }
    }
    for (i, value) in x.iter().enumerate() {
        if let Some(slot) = m.get_mut(i + 1) {
            *slot = *value;
        }
    }
    Ok(m)
}

/// The Bernstein controls of the natural C2 cubic spline interpolating
/// `values` at the strictly increasing nodes `v`, one four-control span per
/// interval (each span's local parameter is `[0, 1]`).
fn bernstein_interp_spline(values: &[[f64; 3]], v: &[f64]) -> Result<Vec<[[f64; 3]; 4]>, Refusal> {
    let n = values.len();
    if n < 2 || v.len() != n {
        return Err(Refusal::Empty);
    }
    let mut h = Vec::with_capacity(n - 1);
    for i in 0..(n - 1) {
        let hi = *v.get(i + 1).ok_or(Refusal::Empty)? - *v.get(i).ok_or(Refusal::Empty)?;
        if !(hi > 0.0) || !hi.is_finite() {
            return Err(open_smooth_loft());
        }
        h.push(hi);
    }
    let m = natural_spline_second_derivs(values, &h)?;
    let mut out = vec![[[0.0f64; 3]; 4]; n - 1];
    for i in 0..(n - 1) {
        let hi = *h.get(i).ok_or(Refusal::Empty)?;
        let mi = *m.get(i).ok_or(Refusal::Empty)?;
        let mi1 = *m.get(i + 1).ok_or(Refusal::Empty)?;
        let yi = *values.get(i).ok_or(Refusal::Empty)?;
        let yi1 = *values.get(i + 1).ok_or(Refusal::Empty)?;
        let c2 = [
            hi * hi * mi[0] / 2.0,
            hi * hi * mi[1] / 2.0,
            hi * hi * mi[2] / 2.0,
        ];
        let c3 = [
            hi * hi * (mi1[0] - mi[0]) / 6.0,
            hi * hi * (mi1[1] - mi[1]) / 6.0,
            hi * hi * (mi1[2] - mi[2]) / 6.0,
        ];
        let c1 = [
            (yi1[0] - yi[0]) - c2[0] - c3[0],
            (yi1[1] - yi[1]) - c2[1] - c3[1],
            (yi1[2] - yi[2]) - c2[2] - c3[2],
        ];
        let c0 = yi;
        let bx = cubic_bernstein(&[c0[0], c1[0], c2[0], c3[0]]);
        let by = cubic_bernstein(&[c0[1], c1[1], c2[1], c3[1]]);
        let bz = cubic_bernstein(&[c0[2], c1[2], c2[2], c3[2]]);
        let span = [
            [bx[0], by[0], bz[0]],
            [bx[1], by[1], bz[1]],
            [bx[2], by[2], bz[2]],
            [bx[3], by[3], bz[3]],
        ];
        if let Some(slot) = out.get_mut(i) {
            *slot = span;
        }
    }
    Ok(out)
}

/// The canonical v-segments (each a run of Bernstein controls) of the
/// interpolant of `values` at the station parameters `v`: one global segment
/// of degree `N - 1` for `N <= 9`, the natural C2 cubic spans otherwise.
pub(crate) fn v_segments(values: &[[f64; 3]], v: &[f64]) -> Result<Vec<Vec<[f64; 3]>>, Refusal> {
    if values.len() <= 9 {
        Ok(vec![bernstein_interp_global(values, v)?])
    } else {
        Ok(bernstein_interp_spline(values, v)?
            .into_iter()
            .map(|span| span.to_vec())
            .collect())
    }
}

/// The canonical station parameters of a section stack: the cumulative
/// centroid-to-centroid chord length, normalized to `[0, 1]`.
pub(crate) fn station_params(loops: &[Vec<SpanPoly3>]) -> Result<Vec<f64>, Refusal> {
    if loops.len() < 2 {
        return Err(Refusal::Empty);
    }
    let mut params = Vec::with_capacity(loops.len());
    let mut previous: Option<[f64; 3]> = None;
    let mut total = 0.0f64;
    for loop3 in loops {
        let samples = sample_loop3(loop3);
        if samples.is_empty() {
            return Err(Refusal::Empty);
        }
        let centroid = centroid3(&samples);
        if let Some(prev) = previous {
            let dx = centroid[0] - prev[0];
            let dy = centroid[1] - prev[1];
            let dz = centroid[2] - prev[2];
            total += (dx * dx + dy * dy + dz * dz).sqrt();
        }
        previous = Some(centroid);
        params.push(total);
    }
    if !(total > 0.0) || !total.is_finite() {
        return Err(open_smooth_loft());
    }
    for param in &mut params {
        *param /= total;
    }
    for pair in params.windows(2) {
        if !(pair[1] > pair[0]) {
            return Err(open_smooth_loft());
        }
    }
    Ok(params)
}

// ---------------------------------------------------------------------------
// Authoring arms: 3-D profile helpers (prism extrude / loft / sweep chain)
// ---------------------------------------------------------------------------
//
// The extrude and loft recording arms carry their profiles as closed planar
// line loops in the part's local 3-D frame. All facts are exact analytic
// arithmetic over those loops:
//
// * `Prism`: the volume is the profile area times the swept length along the
//   profile-plane normal (OCC's Face-normal extrusion convention: a single-
//   sided sweep runs +right-hand-normal, `both` sweeps symmetrically), the
//   bbox is the profile support widened along the normal and the mesh sweeps
//   the boundary deterministically.
// * `Loft`: the ruled matched-vertex interpolation. Over each pair of stations
//   the cross-section polygon area is a quadratic in the stack parameter, so a
//   chain of two-section lofts is the "segment-moment generalisation" of the
//   FH-SPLINE-LATHE line-profile revolution (whose frustum telescoping is the
//   degenerate two-section case). The volume is the exact divergence-form
//   boundary integral over the loft's faces: each planar cap contributes
//   `(1/3) n . int x dA` (exact shoelace moments over the cap polygon) and
//   every ruled side patch between matching edges contributes the exact
//   bilinear moment `(1/3) int int X.(Xu x Xv) du dv`, evaluated by two-point
//   Gauss-Legendre quadrature (exact: the integrand is a polynomial of degree
//   (2,2) in (u, v)). A closed halo row has no end caps; the seam is certified
//   by the exact aligned-meeting-edge identity on the stations that return to
//   the start.
// * `mirror`: a placed-carrier reflection; the solid spec is untouched and the
//   facts transform with the placement (no geometry recomputation).

/// The recorded kind of one validated closed section loop. Only `Polygon` and
/// `Circle` sections carry the exact ruled-loft arms; an `Ellipse` or `Curved`
/// (line + arc) section is answered by the prism arm but refuses typed in the
/// loft arm rather than being approximated by its chord polygon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopKind {
    /// An all-straight-edge closed loop.
    Polygon,
    /// A single exact circle edge.
    Circle,
    /// A single exact ellipse edge.
    Ellipse,
    /// A closed loop containing exact circular arc segments (and lines).
    Curved,
}

/// The exact curve kind of one matched segment of a curved loft section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SegKind {
    /// A straight edge.
    Line,
    /// A circular arc edge.
    Arc,
    /// A whole ellipse section (a single edge).
    Ellipse,
    /// A polynomial (non-rational) cubic Bezier edge (the LP-ENV-SPLINE-1
    /// interpolating-spline decomposition).
    Bezier,
}

/// One exact curve segment of a non-polygon loft section, parameterized by
/// `t in [0, 1]` over its recorded endpoint range. The ruled-loft side moment
/// between two matched segments is integrated in closed form from this data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoftSegment {
    /// A straight edge from `a` (`t = 0`) to `b` (`t = 1`).
    Line { a: [f64; 3], b: [f64; 3] },
    /// A circular arc `center + radius (cos(theta) u + sin(theta) v)` with
    /// `theta = a0 + t (a1 - a0)`.
    Arc {
        center: [f64; 3],
        radius: f64,
        u: [f64; 3],
        v: [f64; 3],
        a0: f64,
        a1: f64,
    },
    /// A whole ellipse `center + x_radius cos(theta) u + y_radius sin(theta) v`
    /// with `theta = 2 pi t` (a single closed section edge).
    Ellipse {
        center: [f64; 3],
        x_radius: f64,
        y_radius: f64,
        u: [f64; 3],
        v: [f64; 3],
    },
    /// A polynomial (non-rational) cubic Bezier
    /// `sum_k B_k(t) control[k]` on `t in [0, 1]`. This is the exact landed
    /// LP-ENV-SPLINE-1 clamped-cubic decomposition of an interpolating spline
    /// edge (one segment per reconstructed span); its atoms are the polynomial
    /// subset `t^p` (`w = 0`) of the same trig-atom algebra.
    Bezier {
        /// The four degree-3 Bernstein controls.
        control: [[f64; 3]; 4],
    },
}

impl LoftSegment {
    /// The segment's curve kind.
    fn kind(self) -> SegKind {
        match self {
            LoftSegment::Line { .. } => SegKind::Line,
            LoftSegment::Arc { .. } => SegKind::Arc,
            LoftSegment::Ellipse { .. } => SegKind::Ellipse,
            LoftSegment::Bezier { .. } => SegKind::Bezier,
        }
    }

    /// The orientation sign of an arc's angular span (`+1` CCW, `-1` CW); `0`
    /// for the non-arc kinds. Corresponding arcs of a matched stack must share
    /// this sign (the "matched parameter direction" check).
    fn arc_direction(self) -> f64 {
        match self {
            LoftSegment::Arc { a0, a1, .. } => {
                let span = a1 - a0;
                if span > 0.0 {
                    1.0
                } else if span < 0.0 {
                    -1.0
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    /// The segment start point (`t = 0`).
    fn start(self) -> [f64; 3] {
        match self {
            LoftSegment::Line { a, .. } => a,
            LoftSegment::Arc {
                center,
                radius,
                u,
                v,
                a0,
                ..
            } => arc_point(center, radius, u, v, a0),
            LoftSegment::Ellipse {
                center,
                x_radius,
                y_radius,
                u,
                v,
            } => ellipse_point(center, x_radius, y_radius, u, v, 0.0),
            LoftSegment::Bezier { control } => control[0],
        }
    }
}

/// The point of one ellipse at angle `theta`.
fn ellipse_point(
    center: [f64; 3],
    x_radius: f64,
    y_radius: f64,
    u: [f64; 3],
    v: [f64; 3],
    theta: f64,
) -> [f64; 3] {
    let c = theta.cos();
    let s = theta.sin();
    [
        center[0] + x_radius * c * u[0] + y_radius * s * v[0],
        center[1] + x_radius * c * u[1] + y_radius * s * v[1],
        center[2] + x_radius * c * u[2] + y_radius * s * v[2],
    ]
}

/// The point of one degree-3 polynomial Bezier at `t in [0, 1]`.
fn bezier_point3(control: &[[f64; 3]; 4], t: f64) -> [f64; 3] {
    let mt = 1.0 - t;
    let b0 = mt * mt * mt;
    let b1 = 3.0 * mt * mt * t;
    let b2 = 3.0 * mt * t * t;
    let b3 = t * t * t;
    [
        b0 * control[0][0] + b1 * control[1][0] + b2 * control[2][0] + b3 * control[3][0],
        b0 * control[0][1] + b1 * control[1][1] + b2 * control[2][1] + b3 * control[3][1],
        b0 * control[0][2] + b1 * control[1][2] + b2 * control[2][2] + b3 * control[3][2],
    ]
}

/// The exact de Casteljau subdivision of one vector degree-3 Bernstein row at
/// the local parameter `a`: the same polynomial restricted to `[0, a]` and
/// `[a, 1]`, each reparameterized to `[0, 1]`.
fn split_bezier3(control: &[[f64; 3]; 4], a: f64) -> ([[f64; 3]; 4], [[f64; 3]; 4]) {
    let mut left = [[0.0f64; 3]; 4];
    let mut right = [[0.0f64; 3]; 4];
    for axis in 0..3 {
        let row = [
            control[0][axis],
            control[1][axis],
            control[2][axis],
            control[3][axis],
        ];
        let (l, r) = split_bernstein3(&row, a);
        for k in 0..4 {
            left[k][axis] = l[k];
            right[k][axis] = r[k];
        }
    }
    (left, right)
}

/// The exact restriction of one Bezier segment to the local interval
/// `[t0, t1]` (clamped), reparameterized to `[0, 1]`: pure de Casteljau, never
/// resampled. A degenerate interval collapses to the constant point.
fn bezier_subsegment(control: &[[f64; 3]; 4], t0: f64, t1: f64) -> [[f64; 3]; 4] {
    let t0 = t0.clamp(0.0, 1.0);
    let t1 = t1.clamp(0.0, 1.0);
    if !(t1 > t0) {
        let p = bezier_point3(control, t0);
        return [p, p, p, p];
    }
    let right = if t0 > 0.0 {
        split_bezier3(control, t0).1
    } else {
        *control
    };
    if t1 >= 1.0 {
        return right;
    }
    let denom = 1.0 - t0;
    let s = if denom > 0.0 {
        ((t1 - t0) / denom).clamp(0.0, 1.0)
    } else {
        1.0
    };
    split_bezier3(&right, s).0
}

/// A closed planar profile extracted from a recorded profile edge list: an
/// all-line loop, an exact circle/ellipse section, or a line+arc loop.
pub struct ProfileLoop {
    /// The boundary vertices in order (no duplicated closing point). For a
    /// curved section this is the deterministic tessellation used by the mesh
    /// arm; the analytic arms use `circle`/`ellipse` or the exact edge data.
    pub verts: Vec<[f64; 3]>,
    /// `area_vec / |area_vec|`.
    pub normal: [f64; 3],
    /// The loop's exact signed area (`|area_vec|`; `pi r^2` for a circle
    /// section, `pi a b` for an ellipse section, the Green's-theorem sum for a
    /// line+arc loop).
    pub area: f64,
    /// The loop scale (max absolute coordinate), used for tolerances.
    pub scale: f64,
    /// The exact circle carrier when this section is a single recorded circle.
    pub circle: Option<CircleGeom>,
    /// The exact local AABB of the loop (analytic for conics and arcs).
    pub bbox: [[f64; 3]; 2],
    /// The recorded loop kind (gates the exact loft arms).
    pub kind: LoopKind,
    /// The exact per-edge curve segments of a curved (`line+arc`) section or
    /// the single whole-ellipse segment of an ellipse section. `None` for a
    /// polygon or circle section (whose exact carriers are already stored) and
    /// for a spline loop (whose exact carrier is the polynomial-span arm).
    pub segments: Option<Vec<LoftSegment>>,
}

/// The exact geometry of one recorded circle section: its centre, radius and
/// a deterministic right-handed in-plane basis `(u, v)` with `u x v == normal`.
#[derive(Debug, Clone, Copy)]
pub struct CircleGeom {
    /// The circle centre.
    pub center: [f64; 3],
    /// The circle radius.
    radius: f64,
    /// The first in-plane basis vector.
    u: [f64; 3],
    /// The second in-plane basis vector (`u x v` is the plane normal).
    v: [f64; 3],
}

impl CircleGeom {
    /// The unit plane normal (`u x v`).
    fn normal(self) -> [f64; 3] {
        v3_cross(self.u, self.v)
    }

    /// The circle point at angle `theta` with `c = cos(theta)`, `s = sin(theta)`.
    fn point(self, c: f64, s: f64) -> [f64; 3] {
        [
            self.center[0] + self.radius * (c * self.u[0] + s * self.v[0]),
            self.center[1] + self.radius * (c * self.u[1] + s * self.v[1]),
            self.center[2] + self.radius * (c * self.u[2] + s * self.v[2]),
        ]
    }

    /// The circle's tangent `d/dtheta` at `theta` (given `c`, `s`).
    fn tangent(self, c: f64, s: f64) -> [f64; 3] {
        [
            self.radius * (-s * self.u[0] + c * self.v[0]),
            self.radius * (-s * self.u[1] + c * self.v[1]),
            self.radius * (-s * self.u[2] + c * self.v[2]),
        ]
    }
}

/// The exact geometry of one recorded ellipse section: its centre, the two
/// semi-axes and a right-handed in-plane basis `(u, v)` with `u x v == normal`
/// and `u` the `x_radius` axis.
#[derive(Debug, Clone, Copy)]
struct EllipseGeom {
    /// The ellipse centre.
    center: [f64; 3],
    /// The semi-axis along `u`.
    x_radius: f64,
    /// The semi-axis along `v`.
    y_radius: f64,
    /// The `x_radius` in-plane basis vector.
    u: [f64; 3],
    /// The `y_radius` in-plane basis vector.
    v: [f64; 3],
}

impl EllipseGeom {
    /// The unit plane normal (`u x v`).
    fn normal(self) -> [f64; 3] {
        v3_cross(self.u, self.v)
    }

    /// The ellipse point at angle `theta` with `c = cos(theta)`, `s = sin(theta)`.
    fn point(self, c: f64, s: f64) -> [f64; 3] {
        [
            self.center[0] + self.x_radius * c * self.u[0] + self.y_radius * s * self.v[0],
            self.center[1] + self.x_radius * c * self.u[1] + self.y_radius * s * self.v[1],
            self.center[2] + self.x_radius * c * self.u[2] + self.y_radius * s * self.v[2],
        ]
    }
}

/// Validates one recorded ellipse edge and builds its exact geometry plus the
/// deterministic `MESH_SEGMENTS`-gon tessellation.
fn ellipse_from_edge(
    center: [f64; 3],
    x_radius: f64,
    y_radius: f64,
    normal: [f64; 3],
    x_dir: [f64; 3],
) -> Result<(EllipseGeom, Vec<[f64; 3]>), Refusal> {
    if !x_radius.is_finite() || !(x_radius > 0.0) || !y_radius.is_finite() || !(y_radius > 0.0) {
        return Err(Refusal::Empty);
    }
    if !center.iter().all(|c| c.is_finite())
        || !normal.iter().all(|c| c.is_finite())
        || !x_dir.iter().all(|c| c.is_finite())
    {
        return Err(Refusal::Empty);
    }
    let mag = v3_norm(normal);
    if !mag.is_finite() || !(mag > 0.0) {
        return Err(Refusal::Empty);
    }
    let n = [normal[0] / mag, normal[1] / mag, normal[2] / mag];
    let xmag = v3_norm(x_dir);
    if !xmag.is_finite() || !(xmag > 0.0) {
        return Err(Refusal::Empty);
    }
    let mut u = [x_dir[0] / xmag, x_dir[1] / xmag, x_dir[2] / xmag];
    // Project the recorded x direction into the plane and renormalize so the
    // recorded frame is exactly orthonormal even under small round-off.
    let d = v3_dot(u, n);
    u = [u[0] - d * n[0], u[1] - d * n[1], u[2] - d * n[2]];
    let umag = v3_norm(u);
    if !(umag > 1.0e-12) {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    u = [u[0] / umag, u[1] / umag, u[2] / umag];
    let v = v3_cross(n, u);
    let geom = EllipseGeom {
        center,
        x_radius,
        y_radius,
        u,
        v,
    };
    let mut verts = Vec::with_capacity(MESH_SEGMENTS);
    for k in 0..MESH_SEGMENTS {
        let theta = TAU * k as f64 / MESH_SEGMENTS as f64;
        verts.push(geom.point(theta.cos(), theta.sin()));
    }
    Ok((geom, verts))
}

/// The exact local AABB of one ellipse: along axis `e`, the support of
/// `c + a cos(theta) u + b sin(theta) v` is `c_e +- sqrt((a u_e)^2 + (b v_e)^2)`.
fn ellipse_bbox(geom: &EllipseGeom) -> [[f64; 3]; 2] {
    let mut min = [0.0f64; 3];
    let mut max = [0.0f64; 3];
    for axis in 0..3 {
        let extent = ((geom.x_radius * geom.u[axis]).powi(2)
            + (geom.y_radius * geom.v[axis]).powi(2))
        .sqrt();
        min[axis] = geom.center[axis] - extent;
        max[axis] = geom.center[axis] + extent;
    }
    [min, max]
}

/// A deterministic unit vector perpendicular to the unit vector `n` (the same
/// fixed-order choice the door's `Plane` makes: prefer world x, fall back to
/// world y when `n` is near the x axis).
pub(crate) fn perp_unit(n: [f64; 3]) -> [f64; 3] {
    let reference = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let d = v3_dot(reference, n);
    let p = [
        reference[0] - d * n[0],
        reference[1] - d * n[1],
        reference[2] - d * n[2],
    ];
    let mag = v3_norm(p);
    if mag > 1.0e-12 {
        [p[0] / mag, p[1] / mag, p[2] / mag]
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// Validates one recorded circle edge and builds its exact geometry plus the
/// deterministic `MESH_SEGMENTS`-gon tessellation.
fn circle_from_edge(
    center: [f64; 3],
    radius: f64,
    normal: [f64; 3],
) -> Result<(CircleGeom, Vec<[f64; 3]>), Refusal> {
    if !radius.is_finite() || !(radius > 0.0) {
        return Err(Refusal::Empty);
    }
    if !center.iter().all(|c| c.is_finite()) || !normal.iter().all(|c| c.is_finite()) {
        return Err(Refusal::Empty);
    }
    let mag = v3_norm(normal);
    if !mag.is_finite() || !(mag > 0.0) {
        return Err(Refusal::Empty);
    }
    let n = [normal[0] / mag, normal[1] / mag, normal[2] / mag];
    let u = perp_unit(n);
    let v = v3_cross(n, u);
    let geom = CircleGeom {
        center,
        radius,
        u,
        v,
    };
    let mut verts = Vec::with_capacity(MESH_SEGMENTS);
    for k in 0..MESH_SEGMENTS {
        let theta = TAU * k as f64 / MESH_SEGMENTS as f64;
        verts.push(geom.point(theta.cos(), theta.sin()));
    }
    Ok((geom, verts))
}

pub(crate) fn v3_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn v3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(crate) fn v3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The all-line vertex list of a recorded 3-D profile (one vertex per edge, in
/// order). `None` when any edge is a spline or a conic: such a carrier cannot
/// be flattened to its sample polygon, so the caller refuses typed rather than
/// approximate.
fn profile3_vertices(profile: &[ProfileEdge]) -> Option<Vec<[f64; 3]>> {
    let mut out = Vec::with_capacity(profile.len());
    for edge in profile {
        match edge {
            ProfileEdge::Line { a, .. } => out.push(*a),
            ProfileEdge::Spline { .. }
            | ProfileEdge::Circle { .. }
            | ProfileEdge::Ellipse { .. }
            | ProfileEdge::Arc { .. } => return None,
        }
    }
    if out.is_empty() {
        return None;
    }
    Some(out)
}

/// The closed loop vertex list of one all-line profile plus its exact AABB.
fn polygon_loop(profile: &[ProfileEdge]) -> Result<ProfileLoop, Refusal> {
    let verts = profile3_vertices(profile).ok_or_else(|| {
        // A spline profile edge is not flattenable to its sample polygon; the
        // recording arm keeps the samples and the fact arm refuses typed.
        envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        )
    })?;
    if verts.len() < 3 {
        return Err(Refusal::Empty);
    }
    let mut scale = 0.0f64;
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for v in &verts {
        for axis in 0..3 {
            let c = v[axis];
            if !c.is_finite() {
                return Err(Refusal::Empty);
            }
            scale = scale.max(c.abs());
            min[axis] = min[axis].min(c);
            max[axis] = max[axis].max(c);
        }
    }
    // The recorded edges must chain into a closed loop: consecutive edges share
    // their meeting point and the last edge returns to the first vertex. The
    // maximum gap is the seam mismatch evidence of the carrier.
    let seam_tol = 1e-9 * (1.0 + scale);
    let mut max_gap = 0.0f64;
    let n = verts.len();
    for i in 0..n {
        let b = match profile.get(i) {
            Some(ProfileEdge::Line { b, .. }) => *b,
            _ => verts[(i + 1) % n],
        };
        let next = verts[(i + 1) % n];
        let gap = if i + 1 < n {
            v3_norm(v3_sub(b, next))
        } else {
            v3_norm(v3_sub(b, verts[0]))
        };
        max_gap = max_gap.max(gap);
    }
    if max_gap > seam_tol {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    // Right-hand area vector (the exact shoelace, bit-identical to the landed
    // line-profile arm).
    let mut ax = 0.0f64;
    let mut ay = 0.0f64;
    let mut az = 0.0f64;
    for i in 0..n {
        let a = verts[i];
        let b = verts[(i + 1) % n];
        ax += a[1] * b[2] - a[2] * b[1];
        ay += a[2] * b[0] - a[0] * b[2];
        az += a[0] * b[1] - a[1] * b[0];
    }
    let area_vec = [ax * 0.5, ay * 0.5, az * 0.5];
    let mag = v3_norm(area_vec);
    if !(mag > 0.0) || !mag.is_finite() {
        return Err(Refusal::Empty);
    }
    let normal = [area_vec[0] / mag, area_vec[1] / mag, area_vec[2] / mag];
    // The loop must be planar (the recorded surface is elementary).
    let origin = verts[0];
    let planarity_tol = 1e-7 * (1.0 + scale);
    for a in &verts {
        let rel = v3_sub(*a, origin);
        if v3_dot(rel, normal).abs() > planarity_tol {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
    }
    Ok(ProfileLoop {
        verts,
        normal,
        area: mag,
        scale,
        circle: None,
        bbox: [min, max],
        kind: LoopKind::Polygon,
        segments: None,
    })
}

/// The sweep end angle of one recorded arc, normalized to be `>= start` (the
/// recorded CCW span).
pub(crate) fn arc_end_radians(start_deg: f64, end_deg: f64) -> f64 {
    let start = start_deg.to_radians();
    let mut end = end_deg.to_radians();
    while end < start {
        end += TAU;
    }
    end
}

/// The unit in-plane frame of a recorded arc/ellipse: `(u, v)` with `u` the
/// recorded `x_dir` projected into the plane and `v = normal x u`.
pub(crate) fn conic_frame(
    normal: [f64; 3],
    x_dir: [f64; 3],
) -> Result<([f64; 3], [f64; 3]), Refusal> {
    let mag = v3_norm(normal);
    if !mag.is_finite() || !(mag > 0.0) {
        return Err(Refusal::Empty);
    }
    let n = [normal[0] / mag, normal[1] / mag, normal[2] / mag];
    let xmag = v3_norm(x_dir);
    if !xmag.is_finite() || !(xmag > 0.0) {
        return Err(Refusal::Empty);
    }
    let u0 = [x_dir[0] / xmag, x_dir[1] / xmag, x_dir[2] / xmag];
    let d = v3_dot(u0, n);
    let u1 = [u0[0] - d * n[0], u0[1] - d * n[1], u0[2] - d * n[2]];
    let umag = v3_norm(u1);
    if !(umag > 1.0e-12) {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    let u = [u1[0] / umag, u1[1] / umag, u1[2] / umag];
    Ok((u, v3_cross(n, u)))
}

/// The point of one recorded arc at angle `theta` (radians).
fn arc_point(center: [f64; 3], radius: f64, u: [f64; 3], v: [f64; 3], theta: f64) -> [f64; 3] {
    let c = theta.cos();
    let s = theta.sin();
    [
        center[0] + radius * (c * u[0] + s * v[0]),
        center[1] + radius * (c * u[1] + s * v[1]),
        center[2] + radius * (c * u[2] + s * v[2]),
    ]
}

/// The exact Green's-theorem area-vector contribution of one circular arc:
/// `(1/2) int X x X' dtheta` over `[a, b]`.
fn arc_area_vector(
    center: [f64; 3],
    radius: f64,
    u: [f64; 3],
    v: [f64; 3],
    a: f64,
    b: f64,
) -> [f64; 3] {
    let cu = v3_cross(center, u);
    let cv = v3_cross(center, v);
    let uxv = v3_cross(u, v);
    let dc = b.cos() - a.cos();
    let ds = b.sin() - a.sin();
    let dt = b - a;
    let s = [
        radius * (dc * cu[0] + ds * cv[0]) + radius * radius * dt * uxv[0],
        radius * (dc * cu[1] + ds * cv[1]) + radius * radius * dt * uxv[1],
        radius * (dc * cu[2] + ds * cv[2]) + radius * radius * dt * uxv[2],
    ];
    [0.5 * s[0], 0.5 * s[1], 0.5 * s[2]]
}

/// The exact AABB of one circular arc: the endpoints plus the in-span critical
/// angles where the per-axis derivative vanishes.
fn arc_bbox(
    center: [f64; 3],
    radius: f64,
    u: [f64; 3],
    v: [f64; 3],
    a: f64,
    b: f64,
) -> [[f64; 3]; 2] {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for axis in 0..3 {
        let ue = u[axis];
        let ve = v[axis];
        let star = ve.atan2(ue);
        let mut candidates = [a, b, a, a, a, a, a, a, a, a];
        let mut count = 2usize;
        for k in -2..=2 {
            let t = star + k as f64 * std::f64::consts::PI;
            if t >= a - 1.0e-12 && t <= b + 1.0e-12 && count < candidates.len() {
                candidates[count] = t;
                count += 1;
            }
            let t2 = star + std::f64::consts::PI + k as f64 * std::f64::consts::PI;
            if t2 >= a - 1.0e-12 && t2 <= b + 1.0e-12 && count < candidates.len() {
                candidates[count] = t2;
                count += 1;
            }
        }
        for t in candidates.iter().take(count) {
            let value = center[axis] + radius * (t.cos() * ue + t.sin() * ve);
            min[axis] = min[axis].min(value);
            max[axis] = max[axis].max(value);
        }
    }
    [min, max]
}

/// Builds and validates one closed line+arc profile: the exact Green's-theorem
/// area vector, the analytic arc extrema and the deterministic tessellation.
fn curved_loop(profile: &[ProfileEdge]) -> Result<ProfileLoop, Refusal> {
    let mut verts: Vec<[f64; 3]> = Vec::new();
    let mut area_vec = [0.0f64; 3];
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut scale = 0.0f64;
    let mut starts: Vec<[f64; 3]> = Vec::new();
    let mut ends: Vec<[f64; 3]> = Vec::new();
    let mut loft_segments: Vec<LoftSegment> = Vec::new();
    for edge in profile {
        match edge {
            ProfileEdge::Line { a, b } => {
                if !a.iter().all(|c| c.is_finite()) || !b.iter().all(|c| c.is_finite()) {
                    return Err(Refusal::Empty);
                }
                starts.push(*a);
                ends.push(*b);
                verts.push(*a);
                loft_segments.push(LoftSegment::Line { a: *a, b: *b });
                let cross = v3_cross(*a, *b);
                for axis in 0..3 {
                    area_vec[axis] += 0.5 * cross[axis];
                    scale = scale.max(a[axis].abs()).max(b[axis].abs());
                    min[axis] = min[axis].min(a[axis]).min(b[axis]);
                    max[axis] = max[axis].max(a[axis]).max(b[axis]);
                }
            }
            ProfileEdge::Arc {
                center,
                radius,
                normal,
                x_dir,
                start_angle,
                end_angle,
            } => {
                if !radius.is_finite() || !(*radius > 0.0) || !center.iter().all(|c| c.is_finite())
                {
                    return Err(Refusal::Empty);
                }
                let (u, v) = conic_frame(*normal, *x_dir)?;
                let a = start_angle.to_radians();
                let b = arc_end_radians(*start_angle, *end_angle);
                if !(b > a) {
                    return Err(envelope_refuse!(
                        Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                        ""
                    ));
                }
                let start = arc_point(*center, *radius, u, v, a);
                let end = arc_point(*center, *radius, u, v, b);
                starts.push(start);
                ends.push(end);
                loft_segments.push(LoftSegment::Arc {
                    center: *center,
                    radius: *radius,
                    u,
                    v,
                    a0: a,
                    a1: b,
                });
                let contribution = arc_area_vector(*center, *radius, u, v, a, b);
                for axis in 0..3 {
                    area_vec[axis] += contribution[axis];
                }
                let [bmin, bmax] = arc_bbox(*center, *radius, u, v, a, b);
                for axis in 0..3 {
                    min[axis] = min[axis].min(bmin[axis]);
                    max[axis] = max[axis].max(bmax[axis]);
                }
                for c in center.iter() {
                    scale = scale.max(c.abs());
                }
                scale = scale.max(v3_norm(*center) + radius);
                // The deterministic tessellation: push the arc start and its
                // interior samples (the end is the next edge's start).
                let span = (b - a).abs();
                let segments = ((span / TAU * MESH_SEGMENTS as f64).round() as usize).max(1);
                for i in 0..segments {
                    let t = a + span * i as f64 / segments as f64;
                    verts.push(arc_point(*center, *radius, u, v, t));
                }
            }
            ProfileEdge::Spline { .. }
            | ProfileEdge::Circle { .. }
            | ProfileEdge::Ellipse { .. } => {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    ""
                ));
            }
        }
    }
    if verts.len() < 3 {
        return Err(Refusal::Empty);
    }
    // The recorded edges must chain into a closed loop.
    let seam_tol = 1e-9 * (1.0 + scale);
    let count = starts.len();
    for i in 0..count {
        let next = starts.get((i + 1) % count).ok_or(Refusal::Empty)?;
        let gap = v3_norm(v3_sub(*ends.get(i).ok_or(Refusal::Empty)?, *next));
        if !(gap <= seam_tol) {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
    }
    let mag = v3_norm(area_vec);
    if !(mag > 0.0) || !mag.is_finite() {
        return Err(Refusal::Empty);
    }
    let normal = [area_vec[0] / mag, area_vec[1] / mag, area_vec[2] / mag];
    let origin = verts[0];
    let planarity_tol = 1e-7 * (1.0 + scale);
    for a in &verts {
        let rel = v3_sub(*a, origin);
        if v3_dot(rel, normal).abs() > planarity_tol {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
    }
    Ok(ProfileLoop {
        verts,
        normal,
        area: mag,
        scale,
        circle: None,
        bbox: [min, max],
        kind: LoopKind::Curved,
        segments: Some(loft_segments),
    })
}

/// The exact closed planar loop of a line+spline profile (LP-ENV-SPLINE-1).
/// Every spline edge is reconstructed to its polynomial (clamped-cubic) spans
/// and the loop's Green's-theorem area vector, exact extrema and deterministic
/// tessellation are accumulated exactly -- never a samples-as-polygon
/// flattening. A weighted/rational spline edge or an out-of-budget
/// decomposition refuses the named `RationalProfileSpline` case.
fn spline_curved_loop(profile: &[ProfileEdge]) -> Result<ProfileLoop, Refusal> {
    for edge in profile {
        if let ProfileEdge::Spline { points, .. } = edge {
            if profile_spline_guard(points, None).is_err() {
                return Err(envelope_refuse!(
                    Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                    "RationalProfileSpline"
                ));
            }
        }
    }
    let spans = spline_loop_spans(profile)?;
    let area_vec = spline_loop_area_vector(&spans);
    let mag = v3_norm(area_vec);
    if !(mag > 0.0) || !mag.is_finite() {
        return Err(Refusal::Empty);
    }
    let normal = [area_vec[0] / mag, area_vec[1] / mag, area_vec[2] / mag];
    let bbox = spline_loop_bbox3(&spans)?;
    let verts = sample_loop3(&spans);
    if verts.len() < 3 {
        return Err(Refusal::Empty);
    }
    let mut scale = 0.0f64;
    for edge in profile {
        match edge {
            ProfileEdge::Line { a, b } => {
                scale = scale.max(a[0].abs()).max(a[1].abs()).max(a[2].abs());
                scale = scale.max(b[0].abs()).max(b[1].abs()).max(b[2].abs());
            }
            ProfileEdge::Spline { points, .. } => {
                for q in points {
                    scale = scale.max(q[0].abs()).max(q[1].abs()).max(q[2].abs());
                }
            }
            _ => {}
        }
    }
    // The recorded defining points must be coplanar with the loop plane (the
    // component-wise reconstruction stays in their affine hull).
    let origin = *verts.first().ok_or(Refusal::Empty)?;
    let planarity_tol = 1.0e-7 * (1.0 + scale);
    let planar = |q: [f64; 3]| -> Result<(), Refusal> {
        if v3_dot(v3_sub(q, origin), normal).abs() > planarity_tol {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
        Ok(())
    };
    for edge in profile {
        match edge {
            ProfileEdge::Line { a, b } => {
                planar(*a)?;
                planar(*b)?;
            }
            ProfileEdge::Spline { points, .. } => {
                for q in points {
                    planar(*q)?;
                }
            }
            _ => {}
        }
    }
    // LP-LOFT-SPLINE-STATIONS-1: the exact polynomial Bezier segment list of
    // the reconstructed spans (one cubic Bezier per span, the landed
    // LP-ENV-SPLINE-1 decomposition). This is the per-segment carrier the
    // ruled-loft atom engine integrates and the common-substation refinement
    // splits; the spline station now matches and refines like any landed
    // Curved station, so the loft x spline cell is wired through the same
    // closed-form algebra.
    let segments: Vec<LoftSegment> = spans
        .iter()
        .map(|span| LoftSegment::Bezier {
            control: span3_bernstein(span),
        })
        .collect();
    Ok(ProfileLoop {
        verts,
        normal,
        area: mag,
        scale,
        circle: None,
        bbox,
        kind: LoopKind::Curved,
        segments: Some(segments),
    })
}

/// Builds and validates one closed planar profile.
pub(crate) fn profile_loop(profile: &[ProfileEdge]) -> Result<ProfileLoop, Refusal> {
    // A single recorded circle edge is a whole section: build the exact conic
    // carrier (analytic area/extrema) plus its deterministic tessellation.
    if let [
        ProfileEdge::Circle {
            center,
            radius,
            normal,
        },
    ] = profile
    {
        let (circle, verts) = circle_from_edge(*center, *radius, *normal)?;
        let mut scale = 0.0f64;
        for c in center.iter().chain(normal.iter()) {
            scale = scale.max(c.abs());
        }
        scale = scale.max(v3_norm(*center) + radius);
        let mut min = [0.0f64; 3];
        let mut max = [0.0f64; 3];
        for axis in 0..3 {
            let extent =
                radius * (circle.u[axis] * circle.u[axis] + circle.v[axis] * circle.v[axis]).sqrt();
            min[axis] = center[axis] - extent;
            max[axis] = center[axis] + extent;
        }
        return Ok(ProfileLoop {
            verts,
            normal: circle.normal(),
            area: std::f64::consts::PI * radius * radius,
            scale,
            circle: Some(circle),
            bbox: [min, max],
            kind: LoopKind::Circle,
            segments: None,
        });
    }
    // A single recorded ellipse edge is a whole section: the exact analytic
    // ellipse carrier (area/extrema) plus its deterministic tessellation.
    if let [
        ProfileEdge::Ellipse {
            center,
            x_radius,
            y_radius,
            normal,
            x_dir,
        },
    ] = profile
    {
        let (ellipse, verts) = ellipse_from_edge(*center, *x_radius, *y_radius, *normal, *x_dir)?;
        let mut scale = 0.0f64;
        for c in center.iter().chain(normal.iter()).chain(x_dir.iter()) {
            scale = scale.max(c.abs());
        }
        scale = scale.max(v3_norm(*center) + x_radius.max(*y_radius));
        return Ok(ProfileLoop {
            verts,
            normal: ellipse.normal(),
            area: std::f64::consts::PI * x_radius * y_radius,
            scale,
            circle: None,
            bbox: ellipse_bbox(&ellipse),
            kind: LoopKind::Ellipse,
            segments: Some(vec![LoftSegment::Ellipse {
                center: ellipse.center,
                x_radius: ellipse.x_radius,
                y_radius: ellipse.y_radius,
                u: ellipse.u,
                v: ellipse.v,
            }]),
        });
    }
    if profile.iter().any(|edge| {
        matches!(
            edge,
            ProfileEdge::Circle { .. } | ProfileEdge::Ellipse { .. }
        )
    }) {
        // A circle/ellipse edge mixed with other edges is not a recorded
        // section.
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    if profile
        .iter()
        .any(|edge| matches!(edge, ProfileEdge::Spline { .. }))
    {
        // The exact planar polynomial-spline accumulator (LP-ENV-SPLINE-1):
        // the recording arm keeps the samples and the fact arm integrates the
        // true reconstructed curve exactly, never a samples-as-polygon
        // flattening.
        return spline_curved_loop(profile);
    }
    if profile
        .iter()
        .all(|edge| matches!(edge, ProfileEdge::Line { .. }))
    {
        return polygon_loop(profile);
    }
    curved_loop(profile)
}

/// The unit normal of a difference vector, or `None` when it is degenerate.
pub(crate) fn v3_norm(a: [f64; 3]) -> f64 {
    v3_dot(a, a).sqrt()
}

/// The local bounding box and volume of an exact prism extruded from a closed
/// planar line-loop profile along its plane normal.
pub(crate) struct PrismGeom {
    pub(crate) loop3: ProfileLoop,
    /// Signed start offset along the normal (0 or -amount).
    pub(crate) t_lo: f64,
    /// Signed end offset along the normal (amount, or amount when both).
    pub(crate) t_hi: f64,
    /// The exact prism volume.
    pub(crate) volume: f64,
}

pub(crate) fn prism_geom(
    profile: &[ProfileEdge],
    amount: f64,
    both: bool,
) -> Result<PrismGeom, Refusal> {
    if !amount.is_finite() || amount == 0.0 {
        return Err(Refusal::Empty);
    }
    let loop3 = profile_loop(profile)?;
    // A signed amount is the build123d extrude direction: a negative amount
    // sweeps along the profile's negative normal. `both` is symmetric, so its
    // sign is immaterial.
    let (t_lo, t_hi) = if both {
        (-amount.abs(), amount.abs())
    } else if amount > 0.0 {
        (0.0, amount)
    } else {
        (amount, 0.0)
    };
    let height = t_hi - t_lo;
    let volume = loop3.area * height;
    Ok(PrismGeom {
        loop3,
        t_lo,
        t_hi,
        volume,
    })
}

/// The exact local AABB of an extruded prism: the profile loop's support along
/// each axis, widened by the extrusion range along the plane normal.
pub(crate) fn prism_bbox(
    profile: &[ProfileEdge],
    amount: f64,
    both: bool,
) -> Result<[[f64; 3]; 2], Refusal> {
    let geom = prism_geom(profile, amount, both)?;
    let n = geom.loop3.normal;
    let box0 = loop_bbox(&geom.loop3);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for axis in 0..3 {
        // The t contribution is constant over the cross-section, so the prism
        // extent is the loop support plus the t range projected on the axis.
        let (d_min, d_max) = if n[axis] >= 0.0 {
            (geom.t_lo * n[axis], geom.t_hi * n[axis])
        } else {
            (geom.t_hi * n[axis], geom.t_lo * n[axis])
        };
        min[axis] = box0[0][axis] + d_min;
        max[axis] = box0[1][axis] + d_max;
    }
    if !min[0].is_finite() || !max[0].is_finite() {
        return Err(Refusal::Empty);
    }
    Ok([min, max])
}

/// The exact AABB of a profile loop. It is computed at validation time: the
/// vertex support for an all-line loop, the analytic extrema for a circle or
/// ellipse section, and the endpoint/critical-angle extrema for a line+arc
/// loop.
fn loop_bbox(loop3: &ProfileLoop) -> [[f64; 3]; 2] {
    loop3.bbox
}

/// The exact volume of a ruled two-section loft between two matched parallel
/// planar line-loop sections (the "segment moment" of one loft pair). The
/// cross-section polygon's area is quadratic in the stack parameter, so the
/// segment volume is the exact Simpson value over the end and mid sections.
/// (Test-side independent machine check of the divergence-form volume arm.)
#[cfg(test)]
pub(crate) fn loft_segment_volume(a: &ProfileLoop, b: &ProfileLoop) -> f64 {
    let n = a.verts.len();
    // Mid-section vertices (matched linear interpolation at u = 1/2).
    let mut mid = Vec::with_capacity(n);
    for i in 0..n {
        let p = a.verts[i];
        let q = b.verts[i];
        mid.push([
            0.5 * (p[0] + q[0]),
            0.5 * (p[1] + q[1]),
            0.5 * (p[2] + q[2]),
        ]);
    }
    // The mid polygon lies in a plane halfway between the (parallel) section
    // planes; its right-hand area along the shared normal.
    let mut cross = 0.0f64;
    let normal = a.normal;
    for i in 0..n {
        let p = mid[i];
        let q = mid[(i + 1) % n];
        cross += v3_dot(v3_cross(p, q), normal);
    }
    let area_mid = cross * 0.5;
    // The perpendicular separation of the two section planes.
    let d = v3_sub(b.verts[0], a.verts[0]);
    let h = v3_dot(d, normal).abs();
    // Simpson over the quadratic cross-section area: exact.
    (h / 6.0) * (a.area + 4.0 * area_mid + b.area)
}

/// The signed side-patch moment `(1/3) int int X.(Xu x Xv) du dv` of one ruled
/// patch between the matching edges `(a0 -> a1)` of one section and
/// `(b0 -> b1)` of the next, evaluated by two-point Gauss-Legendre quadrature
/// (exact for the polynomial integrand).
fn side_patch_moment(a0: [f64; 3], a1: [f64; 3], b0: [f64; 3], b1: [f64; 3]) -> f64 {
    let inv_sqrt3 = 1.0 / 3.0f64.sqrt();
    let nodes = [0.5 - 0.5 * inv_sqrt3, 0.5 + 0.5 * inv_sqrt3];
    let da = v3_sub(a1, a0);
    let db = v3_sub(b1, b0);
    let ga = v3_sub(b0, a0);
    let gb = v3_sub(b1, a1);
    let mut acc = 0.0f64;
    for ui in nodes {
        for vi in nodes {
            // A(u) and B(u).
            let a = [a0[0] + ui * da[0], a0[1] + ui * da[1], a0[2] + ui * da[2]];
            let b = [b0[0] + ui * db[0], b0[1] + ui * db[1], b0[2] + ui * db[2]];
            // X = A + v (B - A); Xu = (1-v) da + v db; Xv = (1-u) ga + u gb.
            let ab = v3_sub(b, a);
            let x = [a[0] + vi * ab[0], a[1] + vi * ab[1], a[2] + vi * ab[2]];
            let xu = [
                (1.0 - vi) * da[0] + vi * db[0],
                (1.0 - vi) * da[1] + vi * db[1],
                (1.0 - vi) * da[2] + vi * db[2],
            ];
            let xv = [
                (1.0 - ui) * ga[0] + ui * gb[0],
                (1.0 - ui) * ga[1] + ui * gb[1],
                (1.0 - ui) * ga[2] + ui * gb[2],
            ];
            acc += v3_dot(x, v3_cross(xu, xv));
        }
    }
    // 2x2 Gauss: each node weight is 1/4 on [0,1]^2.
    acc / 12.0
}

// ---------------------------------------------------------------------------
// LP-LOFT-CARRIER-1: the exact ruled-loft side moment for conic segments.
//
// The ruled patch between corresponding segments c0(t), c1(t) (t in [0, 1]) is
// X(s, t) = (1 - s) c0(t) + s c1(t). With D = c1 - c0 its divergence-form side
// moment is
//   M = (1/3) int_0^1 [ c0.(c0' x D) + (1/2) c0.(D' x D) ] dt
// (the D.(c0' x D) term vanishes identically). A line/arc/ellipse segment is a
// finite sum of atoms `t^p cos(w t + phi)`, `t^p sin(w t + phi)` and `t^p`, so
// the integrand is a finite sum of the same atoms with summed frequencies and
// the integral is elementary. The engine expands and integrates those atoms in
// closed form: no quadrature, no approximation.
// ---------------------------------------------------------------------------

/// One atom of the exact conic ruled-side integrand: `t^tp` (when `One`), or
/// `t^tp` times `cos`/`sin` of `freq * t + phase`.
#[derive(Clone, Copy)]
enum TrigAtom {
    One { tp: u32 },
    Cos { tp: u32, freq: f64, phase: f64 },
    Sin { tp: u32, freq: f64, phase: f64 },
}

impl TrigAtom {
    fn tp(self) -> u32 {
        match self {
            TrigAtom::One { tp } | TrigAtom::Cos { tp, .. } | TrigAtom::Sin { tp, .. } => tp,
        }
    }
}

/// A scalar expression as a weighted sum of trig atoms.
type TrigExpr = Vec<(f64, TrigAtom)>;

/// A vector-valued expression (three scalar expressions).
type VecExpr = [TrigExpr; 3];

/// The product of two atoms, expanded by the product-to-sum identities.
fn atom_mul(a: TrigAtom, b: TrigAtom) -> Vec<(f64, TrigAtom)> {
    use TrigAtom::{Cos, One, Sin};
    let tp = a.tp() + b.tp();
    match (a, b) {
        (One { .. }, One { .. }) => vec![(1.0, One { tp })],
        (One { .. }, Cos { freq, phase, .. }) | (Cos { freq, phase, .. }, One { .. }) => {
            vec![(1.0, Cos { tp, freq, phase })]
        }
        (One { .. }, Sin { freq, phase, .. }) | (Sin { freq, phase, .. }, One { .. }) => {
            vec![(1.0, Sin { tp, freq, phase })]
        }
        (
            Cos {
                freq: w1,
                phase: p1,
                ..
            },
            Cos {
                freq: w2,
                phase: p2,
                ..
            },
        ) => vec![
            (
                0.5,
                Cos {
                    tp,
                    freq: w1 - w2,
                    phase: p1 - p2,
                },
            ),
            (
                0.5,
                Cos {
                    tp,
                    freq: w1 + w2,
                    phase: p1 + p2,
                },
            ),
        ],
        (
            Sin {
                freq: w1,
                phase: p1,
                ..
            },
            Sin {
                freq: w2,
                phase: p2,
                ..
            },
        ) => vec![
            (
                0.5,
                Cos {
                    tp,
                    freq: w1 - w2,
                    phase: p1 - p2,
                },
            ),
            (
                -0.5,
                Cos {
                    tp,
                    freq: w1 + w2,
                    phase: p1 + p2,
                },
            ),
        ],
        // sin(A) cos(B) = (1/2)[sin(A + B) + sin(A - B)].
        (
            Sin {
                freq: w1,
                phase: p1,
                ..
            },
            Cos {
                freq: w2,
                phase: p2,
                ..
            },
        ) => vec![
            (
                0.5,
                Sin {
                    tp,
                    freq: w1 + w2,
                    phase: p1 + p2,
                },
            ),
            (
                0.5,
                Sin {
                    tp,
                    freq: w1 - w2,
                    phase: p1 - p2,
                },
            ),
        ],
        // cos(A) sin(B) = (1/2)[sin(A + B) - sin(A - B)].
        (
            Cos {
                freq: w1,
                phase: p1,
                ..
            },
            Sin {
                freq: w2,
                phase: p2,
                ..
            },
        ) => vec![
            (
                0.5,
                Sin {
                    tp,
                    freq: w1 + w2,
                    phase: p1 + p2,
                },
            ),
            (
                -0.5,
                Sin {
                    tp,
                    freq: w1 - w2,
                    phase: p1 - p2,
                },
            ),
        ],
    }
}

fn expr_add(mut a: TrigExpr, b: TrigExpr) -> TrigExpr {
    a.extend(b);
    a
}

fn expr_neg(a: &TrigExpr) -> TrigExpr {
    a.iter().map(|(c, at)| (-*c, *at)).collect()
}

fn expr_sub(a: &TrigExpr, b: &TrigExpr) -> TrigExpr {
    expr_add(a.clone(), expr_neg(b))
}

fn expr_mul(a: &TrigExpr, b: &TrigExpr) -> TrigExpr {
    let mut out = Vec::new();
    for (ca, aa) in a {
        for (cb, ab) in b {
            for (c, at) in atom_mul(*aa, *ab) {
                out.push((ca * cb * c, at));
            }
        }
    }
    out
}

fn vec_dot(a: &VecExpr, b: &VecExpr) -> TrigExpr {
    let mut out: TrigExpr = Vec::new();
    for i in 0..3 {
        out = expr_add(out, expr_mul(&a[i], &b[i]));
    }
    out
}

fn vec_sub(a: &VecExpr, b: &VecExpr) -> VecExpr {
    [
        expr_sub(&a[0], &b[0]),
        expr_sub(&a[1], &b[1]),
        expr_sub(&a[2], &b[2]),
    ]
}

fn vec_cross(a: &VecExpr, b: &VecExpr) -> VecExpr {
    [
        expr_sub(&expr_mul(&a[1], &b[2]), &expr_mul(&a[2], &b[1])),
        expr_sub(&expr_mul(&a[2], &b[0]), &expr_mul(&a[0], &b[2])),
        expr_sub(&expr_mul(&a[0], &b[1]), &expr_mul(&a[1], &b[0])),
    ]
}

fn expr_push(e: &mut TrigExpr, c: f64, at: TrigAtom) {
    if c != 0.0 {
        e.push((c, at));
    }
}

/// The antiderivative `int t^tp cos(w t + phi) dt` at `t`, by the exact
/// integration-by-parts recurrence (`w != 0`).
fn cos_antiderivative(tp: u32, w: f64, phi: f64, t: f64) -> f64 {
    let th = w * t + phi;
    let mut i_prev = th.sin() / w; // I_0
    if tp == 0 {
        return i_prev;
    }
    let mut j_prev = -th.cos() / w; // J_0 = int sin
    for n in 1..=tp {
        let tn = t.powi(n as i32);
        let i_n = tn * th.sin() / w - (n as f64 / w) * j_prev;
        let j_n = -tn * th.cos() / w + (n as f64 / w) * i_prev;
        i_prev = i_n;
        j_prev = j_n;
    }
    i_prev
}

/// The antiderivative `int t^tp sin(w t + phi) dt` at `t`, by the exact
/// integration-by-parts recurrence (`w != 0`).
fn sin_antiderivative(tp: u32, w: f64, phi: f64, t: f64) -> f64 {
    let th = w * t + phi;
    let mut j_prev = -th.cos() / w; // J_0
    if tp == 0 {
        return j_prev;
    }
    let mut i_prev = th.sin() / w; // I_0
    for n in 1..=tp {
        let tn = t.powi(n as i32);
        let j_n = -tn * th.cos() / w + (n as f64 / w) * i_prev;
        let i_n = tn * th.sin() / w - (n as f64 / w) * j_prev;
        i_prev = i_n;
        j_prev = j_n;
    }
    j_prev
}

fn integrate_atom(at: TrigAtom, t0: f64, t1: f64) -> f64 {
    let poly = |tp: u32| (t1.powi(tp as i32 + 1) - t0.powi(tp as i32 + 1)) / (tp as f64 + 1.0);
    match at {
        TrigAtom::One { tp } => poly(tp),
        TrigAtom::Cos { tp, freq, phase } => {
            if freq.abs() < 1.0e-12 {
                phase.cos() * poly(tp)
            } else {
                cos_antiderivative(tp, freq, phase, t1) - cos_antiderivative(tp, freq, phase, t0)
            }
        }
        TrigAtom::Sin { tp, freq, phase } => {
            if freq.abs() < 1.0e-12 {
                phase.sin() * poly(tp)
            } else {
                sin_antiderivative(tp, freq, phase, t1) - sin_antiderivative(tp, freq, phase, t0)
            }
        }
    }
}

fn integrate_expr(e: &TrigExpr, t0: f64, t1: f64) -> f64 {
    e.iter()
        .map(|(c, at)| c * integrate_atom(*at, t0, t1))
        .sum()
}

/// The vector expression of one segment's point and its t-derivative.
fn segment_exprs(seg: LoftSegment) -> (VecExpr, VecExpr) {
    match seg {
        LoftSegment::Line { a, b } => {
            let mut p: VecExpr = [Vec::new(), Vec::new(), Vec::new()];
            let mut d: VecExpr = [Vec::new(), Vec::new(), Vec::new()];
            for i in 0..3 {
                expr_push(&mut p[i], a[i], TrigAtom::One { tp: 0 });
                expr_push(&mut p[i], b[i] - a[i], TrigAtom::One { tp: 1 });
                expr_push(&mut d[i], b[i] - a[i], TrigAtom::One { tp: 0 });
            }
            (p, d)
        }
        LoftSegment::Arc {
            center,
            radius,
            u,
            v,
            a0,
            a1,
        } => {
            let freq = a1 - a0;
            let ax = [radius * u[0], radius * u[1], radius * u[2]];
            let bx = [radius * v[0], radius * v[1], radius * v[2]];
            conic_exprs(center, ax, bx, freq, a0)
        }
        LoftSegment::Ellipse {
            center,
            x_radius,
            y_radius,
            u,
            v,
        } => {
            let ax = [x_radius * u[0], x_radius * u[1], x_radius * u[2]];
            let bx = [y_radius * v[0], y_radius * v[1], y_radius * v[2]];
            conic_exprs(center, ax, bx, TAU, 0.0)
        }
        LoftSegment::Bezier { control } => {
            // The polynomial atoms `t^p` (`w = 0`): the power-basis coefficients
            // of the cubic and the linear derivative.
            let mut p: VecExpr = [Vec::new(), Vec::new(), Vec::new()];
            let mut d: VecExpr = [Vec::new(), Vec::new(), Vec::new()];
            for i in 0..3 {
                let coeff = bernstein_to_power3(&[
                    control[0][i],
                    control[1][i],
                    control[2][i],
                    control[3][i],
                ]);
                for (k, c) in coeff.iter().enumerate() {
                    expr_push(&mut p[i], *c, TrigAtom::One { tp: k as u32 });
                }
                for (k, c) in coeff.iter().enumerate().skip(1) {
                    expr_push(
                        &mut d[i],
                        (k as f64) * *c,
                        TrigAtom::One { tp: (k - 1) as u32 },
                    );
                }
            }
            (p, d)
        }
    }
}

/// The point/derivative expressions of `center + cos(theta) ax + sin(theta) bx`
/// with `theta = freq * t + phase`.
fn conic_exprs(
    center: [f64; 3],
    ax: [f64; 3],
    bx: [f64; 3],
    freq: f64,
    phase: f64,
) -> (VecExpr, VecExpr) {
    let mut p: VecExpr = [Vec::new(), Vec::new(), Vec::new()];
    let mut d: VecExpr = [Vec::new(), Vec::new(), Vec::new()];
    for i in 0..3 {
        expr_push(&mut p[i], center[i], TrigAtom::One { tp: 0 });
        expr_push(&mut p[i], ax[i], TrigAtom::Cos { tp: 0, freq, phase });
        expr_push(&mut p[i], bx[i], TrigAtom::Sin { tp: 0, freq, phase });
        expr_push(
            &mut d[i],
            -freq * ax[i],
            TrigAtom::Sin { tp: 0, freq, phase },
        );
        expr_push(
            &mut d[i],
            freq * bx[i],
            TrigAtom::Cos { tp: 0, freq, phase },
        );
    }
    (p, d)
}

/// The exact ruled side moment of one matched segment pair, integrated in
/// closed form (the LP-LOFT-CARRIER-1 integral).
fn exact_segment_side_moment(s0: LoftSegment, s1: LoftSegment) -> f64 {
    let (c0, c0p) = segment_exprs(s0);
    let (c1, c1p) = segment_exprs(s1);
    let d = vec_sub(&c1, &c0);
    let dp = vec_sub(&c1p, &c0p);
    let t1 = vec_dot(&c0, &vec_cross(&c0p, &d));
    let t3 = vec_dot(&c0, &vec_cross(&dp, &d));
    let i1 = integrate_expr(&t1, 0.0, 1.0);
    let i3 = integrate_expr(&t3, 0.0, 1.0);
    (1.0 / 3.0) * (i1 + 0.5 * i3)
}

/// The side moment of one matched segment pair: the landed bilinear quad moment
/// for a straight pair, the exact conic integral otherwise.
fn segment_pair_side_moment(s0: LoftSegment, s1: LoftSegment) -> f64 {
    match (s0, s1) {
        (LoftSegment::Line { a: a0, b: a1 }, LoftSegment::Line { a: b0, b: b1 }) => {
            side_patch_moment(a0, a1, b0, b1)
        }
        _ => exact_segment_side_moment(s0, s1),
    }
}

/// The point of one segment at `t in [0, 1]`.
pub fn segment_point(seg: LoftSegment, t: f64) -> [f64; 3] {
    match seg {
        LoftSegment::Line { a, b } => [
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
        ],
        LoftSegment::Arc {
            center,
            radius,
            u,
            v,
            a0,
            a1,
        } => arc_point(center, radius, u, v, a0 + t * (a1 - a0)),
        LoftSegment::Ellipse {
            center,
            x_radius,
            y_radius,
            u,
            v,
        } => ellipse_point(center, x_radius, y_radius, u, v, TAU * t),
        LoftSegment::Bezier { control } => bezier_point3(&control, t),
    }
}

/// LP-LOFT-MATCH-1: one exact segment split at the segment-local parameters
/// `t0 <= t1` (both clamped to `[0, 1]`). A line split stays the same line; an
/// arc split is the same circle swept over the sub-interval. Exact by
/// construction: the split trajectory is the recorded trajectory restricted to
/// a parameter sub-interval, never an approximation.
fn split_segment(seg: LoftSegment, t0: f64, t1: f64) -> LoftSegment {
    let t0 = t0.clamp(0.0, 1.0);
    let t1 = t1.clamp(0.0, 1.0);
    match seg {
        LoftSegment::Line { a, b } => {
            let point = |t: f64| -> [f64; 3] {
                if t <= 0.0 {
                    a
                } else if t >= 1.0 {
                    b
                } else {
                    [
                        a[0] + t * (b[0] - a[0]),
                        a[1] + t * (b[1] - a[1]),
                        a[2] + t * (b[2] - a[2]),
                    ]
                }
            };
            LoftSegment::Line {
                a: point(t0),
                b: point(t1),
            }
        }
        LoftSegment::Arc {
            center,
            radius,
            u,
            v,
            a0,
            a1,
        } => {
            let angle = |t: f64| -> f64 {
                if t <= 0.0 {
                    a0
                } else if t >= 1.0 {
                    a1
                } else {
                    a0 + t * (a1 - a0)
                }
            };
            LoftSegment::Arc {
                center,
                radius,
                u,
                v,
                a0: angle(t0),
                a1: angle(t1),
            }
        }
        LoftSegment::Ellipse { .. } => seg,
        LoftSegment::Bezier { control } => LoftSegment::Bezier {
            control: bezier_subsegment(&control, t0, t1),
        },
    }
}

/// LP-LOFT-CARRIER-1: the named refusal of a loft stack whose sections cannot
/// be matched into the exact per-segment ruled carrier (differing section
/// kinds, an unequal or mismatched edge-kind sequence, or unmatched arc
/// parameter directions). The frozen `EnvelopeCase` vocabulary has no distinct
/// case, so the boundary keeps `NonCanonicalCarrier` and carries this name as
/// the recorded detail. Never approximated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoftRefusal {
    /// The section stack's curvature structure does not match.
    LoftSectionMismatch,
}

/// The kind sequence of one section's exact segments.
fn segment_kinds(segs: &[LoftSegment]) -> Vec<SegKind> {
    segs.iter().map(|s| s.kind()).collect()
}

/// The exact intrinsic length of one segment: `radius * |span|` for an arc,
/// the endpoint chord for a line or a Bezier spline span (the landed
/// LP-ENV-SPLINE-1 clamped-cubic reconstruction is chord-length parameterized,
/// so its span's own knot measure is exactly its endpoint chord).
fn segment_arc_length(seg: LoftSegment) -> f64 {
    match seg {
        LoftSegment::Line { a, b } => v3_norm(v3_sub(b, a)),
        LoftSegment::Arc { radius, a0, a1, .. } => radius * (a1 - a0).abs(),
        LoftSegment::Ellipse { .. } => 0.0,
        LoftSegment::Bezier { control } => v3_norm(v3_sub(control[3], control[0])),
    }
}

/// The normalized arc-length join parameters of one closed loop: the cumulative
/// length fractions at every segment boundary, with exact `0` and `1` endpoints.
/// `None` when the loop has no positive length.
fn loop_join_fractions(segs: &[LoftSegment]) -> Option<Vec<f64>> {
    let mut total = 0.0f64;
    let mut fractions = Vec::with_capacity(segs.len() + 1);
    fractions.push(0.0);
    for seg in segs {
        let length = segment_arc_length(*seg);
        if !length.is_finite() || length < 0.0 {
            return None;
        }
        total += length;
        fractions.push(total);
    }
    if !(total > 0.0) || !total.is_finite() {
        return None;
    }
    for fraction in fractions.iter_mut() {
        *fraction /= total;
    }
    if let Some(last) = fractions.last_mut() {
        *last = 1.0;
    }
    Some(fractions)
}

/// The index of the segment of a loop whose join interval contains `g`
/// (the last boundary at or before `g`, with a small tolerance).
fn segment_index_at(fractions: &[f64], g: f64) -> usize {
    let n = fractions.len().saturating_sub(1);
    let mut index = 0;
    while index + 1 < n && fractions[index + 1] <= g + 1.0e-12 {
        index += 1;
    }
    index
}

/// LP-REFINE-ATTRIB-1: the recorded shape of one loft stack, for the
/// `loft_refuse_diag` line: the per-station kind token (`P` polygon, `C`
/// circle, `E` ellipse, `U` curved) followed by the per-station exact segment
/// count (`-` when the station carries no per-segment carrier list). One line
/// therefore names the failing stack's shape.
fn loft_stack_shape(loops: &[ProfileLoop]) -> String {
    let kinds: String = loops
        .iter()
        .map(|loop3| match loop3.kind {
            LoopKind::Polygon => 'P',
            LoopKind::Circle => 'C',
            LoopKind::Ellipse => 'E',
            LoopKind::Curved => 'U',
        })
        .collect();
    let counts: Vec<String> = loops
        .iter()
        .map(|loop3| match loop3.segments.as_ref() {
            Some(segs) => segs.len().to_string(),
            None => "-".to_string(),
        })
        .collect();
    format!("kinds={kinds} counts=[{}]", counts.join(","))
}

/// LP-REFINE-ATTRIB-1: emits one `loft_refuse_diag` line ADJACENT to a refusal
/// path of `refine_curved_loops` / `loft_sections`, naming the failure class
/// (`reason`), the per-site evidence (`detail`) and the failing stack's
/// recorded shape. `LOOK_TRACE`-gated: with the trace off this returns before
/// building any string, so the production path allocates nothing (the landed
/// `emit_net_memo_summary` pattern).
pub(crate) fn emit_loft_refuse_diag(reason: &str, detail: &str, loops: &[ProfileLoop]) {
    if std::env::var_os("LOOK_TRACE").is_none() {
        return;
    }
    let shape = loft_stack_shape(loops);
    LOFT_REFUSE_CENSUS.with(|cell| {
        let mut census = cell.borrow_mut();
        *census.reasons.entry(reason.to_string()).or_insert(0) += 1;
        *census.shapes.entry(shape.clone()).or_insert(0) += 1;
    });
    let line = if detail.is_empty() {
        format!("loft_refuse_diag reason={reason} {shape}")
    } else {
        format!("loft_refuse_diag reason={reason} {detail} {shape}")
    };
    look_trace(&line);
}

/// LP-LOFT-MATCH-1: the exact common substation of a stack of matched line+arc
/// sections. Every station loop is parameterized by its normalized arc length
/// from the recorded seam (the landed `loft_seam_mismatch` alignment): the
/// join parameters are the cumulative arc-length fractions of the segment
/// boundaries. The cross-station join set is the union of every station's join
/// parameters and every station is split there. Splitting an arc at a
/// parameter is exact (the same circle over a sub-interval) and splitting a
/// line is exact, so every station then carries the SAME refined segment count
/// and consecutive stations correspond 1:1. An already-matched stack (equal
/// segment counts) is returned unchanged, which is the identity refinement.
pub fn refine_curved_loops(loops: &[ProfileLoop]) -> Result<Vec<Vec<LoftSegment>>, Refusal> {
    let mut counts = Vec::with_capacity(loops.len());
    let mut fraction_sets: Vec<Vec<f64>> = Vec::with_capacity(loops.len());
    for loop3 in loops {
        let segs = match loop3.segments.as_ref() {
            Some(segs) => segs,
            None => {
                emit_loft_refuse_diag("segments_missing", "", loops);
                return Err(Refusal::Empty);
            }
        };
        if segs.is_empty() {
            emit_loft_refuse_diag("empty", "", loops);
            return Err(Refusal::Empty);
        }
        counts.push(segs.len());
        match loop_join_fractions(segs) {
            Some(fractions) => fraction_sets.push(fractions),
            None => {
                emit_loft_refuse_diag("join_fractions_none", "", loops);
                return Err(Refusal::Empty);
            }
        }
    }
    // Refinement of an already-matched stack is the identity (bit-identical).
    if counts.windows(2).all(|window| window[0] == window[1]) {
        return loops
            .iter()
            .map(|loop3| loop3.segments.as_ref().cloned().ok_or(Refusal::Empty))
            .collect();
    }
    let mut joins: Vec<f64> = Vec::new();
    for fractions in &fraction_sets {
        joins.extend_from_slice(fractions);
    }
    joins.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // Deduplicate the join parameters within a relative tolerance so a join
    // shared by two stations appears once.
    let tol = 1.0e-12;
    let mut unique: Vec<f64> = Vec::with_capacity(joins.len());
    for g in joins {
        let duplicate = match unique.last() {
            Some(last) => (g - *last).abs() <= tol,
            None => false,
        };
        if !duplicate {
            unique.push(g);
        }
    }
    if unique.len() < 2 || unique[0] != 0.0 || unique[unique.len() - 1] != 1.0 {
        let detail = format!(
            "unique_len={} unique_first={} unique_last={}",
            unique.len(),
            unique.first().copied().unwrap_or(f64::NAN),
            unique.last().copied().unwrap_or(f64::NAN)
        );
        emit_loft_refuse_diag("join_span_degenerate", &detail, loops);
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "LoftSectionMismatch"
        ));
    }
    let mut out = Vec::with_capacity(loops.len());
    for (loop3, fractions) in loops.iter().zip(fraction_sets.iter()) {
        let segs = loop3.segments.as_ref().ok_or(Refusal::Empty)?;
        let mut refined = Vec::with_capacity(unique.len() - 1);
        for window in unique.windows(2) {
            let g0 = window[0];
            let g1 = window[1];
            let index = segment_index_at(fractions, g0);
            let span = fractions[index + 1] - fractions[index];
            // LP-REFINE-ATTRIB-1 H3: name (but do not yet alter) a fraction that
            // lands at/after the station's final join fraction or before its
            // indexed start, i.e. the class that indexes the wrong segment.
            let station_last = fractions.last().copied().unwrap_or(1.0);
            if g0 > station_last + tol || g1 < fractions[index] - tol {
                let detail = format!(
                    "fraction={g0} next_fraction={g1} station_index={index} station_last={station_last}"
                );
                emit_loft_refuse_diag("index_out_of_range", &detail, loops);
            }
            let (t0, t1) = if span > 0.0 {
                (
                    (g0 - fractions[index]) / span,
                    (g1 - fractions[index]) / span,
                )
            } else {
                (0.0, 1.0)
            };
            refined.push(split_segment(segs[index], t0, t1));
        }
        out.push(refined);
    }
    Ok(out)
}

/// The structural match guard of a loft stack. Polygon/circle stacks keep the
/// landed equal-vertex-count rule; ellipse stacks must be single-ellipse
/// sections. A curved (line+arc or polynomial-spline) stack is admitted in two
/// cases:
///
/// * equal segment counts: the landed rule, where the edge-kind sequence and
///   the arc parameter directions must match exactly (the landed 1:1
///   correspondence); this keeps every already-matched stack bit-identical;
/// * unequal segment counts: LP-LOFT-MATCH-1, where the exact common
///   substation (the union of the station join parameters) subdivides every
///   station so the refined segments correspond 1:1. The landed atom engine
///   integrates any line/arc/Bezier pair exactly (polynomial `t^p` and trig
///   `cos/sin` atoms), so the edge kinds need not match after refinement.
///
/// A stack mixing a polygon or ellipse station with line+arc/spline stations
/// still refuses typed. Anything else is `LoftSectionMismatch`.
fn loft_match_guard(loops: &[ProfileLoop]) -> Result<(), LoftRefusal> {
    loft_match_guard_impl(loops, None)
}

/// LP-LOFT-MATCH-2: the match guard re-run on the REFINED line+arc structure.
/// The recorded equal-count decision is supplied by the caller (it is a
/// property of the *recorded* sections, which refinement can change), so the
/// landed kind-sequence rule still fires exactly where it always did. When the
/// recorded counts differ the substation has already produced the 1:1
/// correspondence, so the refined edge-kind sequence need not match (the landed
/// trig-atom engine integrates any line/arc pair); the family and winding
/// checks run on the refined loops exactly as they ran on the raw ones.
fn loft_match_guard_refined(
    loops: &[ProfileLoop],
    recorded_equal_counts: bool,
) -> Result<(), LoftRefusal> {
    loft_match_guard_impl(loops, Some(recorded_equal_counts))
}

fn loft_match_guard_impl(
    loops: &[ProfileLoop],
    kind_rule: Option<bool>,
) -> Result<(), LoftRefusal> {
    if loops.is_empty() {
        return Err(LoftRefusal::LoftSectionMismatch);
    }
    match loops[0].kind {
        LoopKind::Polygon | LoopKind::Circle => {
            let kind = loops[0].kind;
            let count = loops[0].verts.len();
            for loop3 in loops {
                if loop3.kind != kind || loop3.verts.len() != count {
                    return Err(LoftRefusal::LoftSectionMismatch);
                }
            }
        }
        LoopKind::Ellipse => {
            for loop3 in loops {
                let segs = loop3
                    .segments
                    .as_ref()
                    .ok_or(LoftRefusal::LoftSectionMismatch)?;
                if loop3.kind != LoopKind::Ellipse
                    || segs.len() != 1
                    || segs[0].kind() != SegKind::Ellipse
                {
                    return Err(LoftRefusal::LoftSectionMismatch);
                }
            }
        }
        LoopKind::Curved => {
            // Every station must carry an exact per-segment carrier list: the
            // landed line+arc decomposition, or the LP-LOFT-SPLINE-STATIONS-1
            // polynomial Bezier decomposition of an interpolating spline
            // station, or a refined mix of the two. The trig-atom engine
            // integrates any pair (polynomial `t^p` and trig `cos/sin` atoms),
            // so mixed polynomial-vs-trig pairs are admitted; a whole-ellipse
            // segment never belongs to a Curved station and refuses here.
            let counts: Vec<usize> = loops
                .iter()
                .map(|loop3| {
                    if loop3.kind != LoopKind::Curved {
                        return Err(LoftRefusal::LoftSectionMismatch);
                    }
                    let segs = loop3
                        .segments
                        .as_ref()
                        .ok_or(LoftRefusal::LoftSectionMismatch)?;
                    if segs.is_empty() || segs.iter().any(|seg| seg.kind() == SegKind::Ellipse) {
                        return Err(LoftRefusal::LoftSectionMismatch);
                    }
                    Ok(segs.len())
                })
                .collect::<Result<_, _>>()?;
            let first = loops[0]
                .segments
                .as_ref()
                .ok_or(LoftRefusal::LoftSectionMismatch)?;
            // The landed equal-count rule (the 1:1 correspondence is by segment
            // index, so the edge-kind sequence must match) applies when the
            // recorded sections already shared a segment count. LP-LOFT-MATCH-2:
            // when the caller has refined an unequal recorded stack the
            // substation itself supplies the 1:1 correspondence, so the refined
            // edge-kind sequence need not match. The winding check (paired arcs
            // must share their recorded parameter direction) runs on the loops
            // exactly as it ran on the raw ones.
            let require_kind_sequence =
                kind_rule.unwrap_or_else(|| counts.iter().all(|&count| count == counts[0]));
            let first_kinds = if require_kind_sequence {
                Some(segment_kinds(first))
            } else {
                None
            };
            for loop3 in loops {
                let segs = loop3
                    .segments
                    .as_ref()
                    .ok_or(LoftRefusal::LoftSectionMismatch)?;
                if let Some(kinds) = first_kinds.as_ref() {
                    if segment_kinds(segs) != *kinds {
                        return Err(LoftRefusal::LoftSectionMismatch);
                    }
                }
                for (sa, sb) in first.iter().zip(segs.iter()) {
                    if sa.kind() == SegKind::Arc
                        && sb.kind() == SegKind::Arc
                        && sa.arc_direction() != sb.arc_direction()
                    {
                        return Err(LoftRefusal::LoftSectionMismatch);
                    }
                }
            }
        }
    }
    Ok(())
}

/// A loft arm's per-section data validated for the exact ruled carrier.
pub(crate) struct LoftSections {
    pub(crate) loops: Vec<ProfileLoop>,
}

/// Validates a loft section stack for the exact ruled carrier: every section
/// must be a closed planar loop of a matched structure (line polygon, exact
/// circle, whole ellipse, or matched line+arc), all sections must carry the
/// same matched structure, and consecutive sections must stack with their
/// recorded winding normals (the gate refuses a non-uniform or folded frame
/// instead of approximating it). A stack whose curvature structure does not
/// match refuses typed with the named `LoftSectionMismatch` detail.
pub(crate) fn loft_sections(sections: &[Vec<ProfileEdge>]) -> Result<LoftSections, Refusal> {
    if sections.len() < 2 {
        return Err(Refusal::Empty);
    }
    let mut loops: Vec<ProfileLoop> = sections
        .iter()
        .map(|s| profile_loop(s))
        .collect::<Result<_, _>>()?;
    // LP-LOFT-MATCH-2: refine FIRST, so the exact substation gets its chance
    // before the match guard is asked whether the stack can be matched. The
    // recorded equal-count decision is captured here: it is a property of the
    // recorded sections (refinement changes the segment count), and the landed
    // kind-sequence rule only makes sense when the recorded stations already
    // shared their segment count. An already-matched (equal-count) stack is
    // returned by the substation unchanged (identity refinement, bit-identical).
    let recorded_equal_counts = loops
        .iter()
        .map(|loop3| loop3.segments.as_ref().map(Vec::len))
        .collect::<Option<Vec<usize>>>()
        .map(|counts| !counts.is_empty() && counts.windows(2).all(|w| w[0] == w[1]))
        .unwrap_or(false);
    let kind0_curved = loops[0].kind == LoopKind::Curved;
    let any_curved = loops.iter().any(|loop3| loop3.kind == LoopKind::Curved);
    if kind0_curved {
        let refined = refine_curved_loops(&loops).map_err(|_| {
            envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                "LoftSectionMismatch"
            )
        })?;
        for (loop3, segments) in loops.iter_mut().zip(refined) {
            loop3.segments = Some(segments);
        }
    }
    // Guard the REFINED structure: the family and winding checks run on the
    // refined loops, and the landed kind-sequence rule fires on the recorded
    // equal-count stacks exactly as it did pre-refinement.
    if loft_match_guard_refined(&loops, recorded_equal_counts).is_err() {
        // LP-REFINE-ATTRIB-1: name which gate produced the refusal. When station
        // 0 is not curved the substation was skipped even though a later station
        // is curved (H1: the station-0-only gate); when station 0 is curved the
        // guard refused the refined structure (H1 mixed / H2 seam / H3 index).
        if !kind0_curved && any_curved {
            emit_loft_refuse_diag("refine_skipped_kind0_not_curved", "", &loops);
        } else if kind0_curved {
            emit_loft_refuse_diag("guard_refused_after_refine", "", &loops);
        }
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "LoftSectionMismatch"
        ));
    }
    Ok(LoftSections { loops })
}

/// The seam certificate of a closed halo loft row (the `closed_loop`
/// certificate): the last station is the exact return to the first station, so
/// the aligned meeting edges across the chain closure satisfy
/// `A0 W1 - A1 W0 == 0` (weights 1 for the recorded line carrier). Returns the
/// maximum mismatch over the aligned station vertices; a station list that
/// does not close returns `Err` with the mismatch evidence.
pub(crate) fn loft_seam_mismatch(sections: &LoftSections, closed: bool) -> Result<f64, Refusal> {
    if !closed {
        return Ok(f64::INFINITY); // no seam to certify on an open chain
    }
    let first = &sections.loops[0];
    let last = sections.loops.last().ok_or(Refusal::Empty)?;
    let scale = (first.scale).max(last.scale);
    let tol = 1e-7 * (1.0 + scale);
    let n = match first.segments.as_ref() {
        Some(segs) => segs.len(),
        None => first.verts.len(),
    };
    let mut max_gap = 0.0f64;
    for i in 0..n {
        // The matched structure stores one correspondence per segment (its
        // start junction) for a conic/curved section and one per tessellated
        // vertex for the landed polygon/circle sections.
        let (pa, pb) = match (first.segments.as_ref(), last.segments.as_ref()) {
            (Some(sa), Some(sb)) => (sa[i].start(), sb[i].start()),
            _ => (first.verts[i], last.verts[i]),
        };
        let gap = v3_norm(v3_sub(pa, pb));
        max_gap = max_gap.max(gap);
    }
    if max_gap > tol {
        return Err(envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            ""
        ));
    }
    Ok(max_gap)
}

/// The exact divergence-form side moment of one ruled patch between two exact
/// circle sections. With `A(t) = c0 + r0 (cos t u0 + sin t v0)` and
/// `D(t) = B(t) - A(t)`, the side integrand
/// `X.(X_t x X_theta)` is a trigonometric polynomial of degree at most three,
/// so the fixed `CIRCLE_QUAD`-node equal-spaced rule integrates it exactly.
fn circle_pair_side_moment(a: &CircleGeom, b: &CircleGeom) -> f64 {
    let mut acc = 0.0f64;
    for k in 0..CIRCLE_QUAD {
        let theta = TAU * k as f64 / CIRCLE_QUAD as f64;
        let c = theta.cos();
        let s = theta.sin();
        let ap = a.point(c, s);
        let adir = a.tangent(c, s);
        let bp = b.point(c, s);
        let d = v3_sub(bp, ap);
        let ddir = v3_sub(b.tangent(c, s), adir);
        // int_0^1 X.(X_theta x X_t) dt =
        //   A.(A' x D) + (1/2)( D.(A' x D) + A.(D' x D) )
        let term = v3_dot(ap, v3_cross(adir, d))
            + 0.5 * (v3_dot(d, v3_cross(adir, d)) + v3_dot(ap, v3_cross(ddir, d)));
        acc += term;
    }
    (1.0 / 3.0) * (TAU / CIRCLE_QUAD as f64) * acc
}

/// The exact volume of a loft chain whose sections are all exact circles. The
/// ruled side surface between consecutive sections is integrated exactly by
/// the trigonometric quadrature and the two planar end caps contribute the
/// same `(1/3) n . c A` divergence moment the polygon arm uses.
///
/// LP-SWEEP-RESAMPLE-1: the recorded circle stations of a `bd.sweep(Circle(r),
/// spline)` carrier are the spline path's DEFINING stations, so the ruled side
/// surface is the chord approximation of the true swept tube along the path.
/// The carrier is resampled along the exact reconstructed spline (ENV-SPLINE-1
/// polynomial spans) at the adaptive sagitta-bound density before the
/// integration (see [`resample_sweep_circles`]); a straight or unsupported path
/// keeps the recorded stations bit-for-bit.
fn circle_loft_volume(sections: &LoftSections, closed: bool) -> Result<f64, Refusal> {
    let recorded: Vec<CircleGeom> = sections
        .loops
        .iter()
        .map(|loop3| loop3.circle.ok_or(Refusal::Empty))
        .collect::<Result<_, _>>()?;
    let circles = resample_sweep_circles(&recorded, closed)?;
    let n_sec = circles.len();
    let mut total = 0.0f64;
    for j in 0..(n_sec - 1) {
        total += circle_pair_side_moment(&circles[j], &circles[j + 1]);
    }
    if !closed {
        let first = &circles[0];
        let last = &circles[n_sec - 1];
        total += -(1.0 / 3.0) * circle_area(first) * v3_dot(first.normal(), first.center);
        total += (1.0 / 3.0) * circle_area(last) * v3_dot(last.normal(), last.center);
    }
    if !total.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(total.abs())
}

/// LP-SWEEP-RESAMPLE-1: the sane cap on the total number of adaptively
/// resampled path stations one swept carrier may emit. A path whose
/// sagitta-bound subdivision would exceed this is trimmed deterministically to
/// the cap (the residual along-path deviation is then part of the carrier's
/// comparison band).
const SWEEP_RESAMPLE_MAX: usize = 16384;

/// LP-SWEEP-RESAMPLE-1: the certified sagitta tolerance of the adaptive path
/// resampling, as a fraction of the swept section's radius. The deviation bound
/// of a ruled sub-segment is the sagitta `|c''| h^2 / 8` computed from the
/// path's second derivative over the sample interval; the station density is
/// chosen so that bound stays within
/// `SWEEP_RESAMPLE_TOLERANCE_FRACTION * radius`. This is the declared
/// approximation parameter of the resampled sweep carrier, exactly as
/// `sweep_segments(radius, deflection)` declares the ring approximation.
const SWEEP_RESAMPLE_TOLERANCE_FRACTION: f64 = 1.0e-6;

/// The area of one exact circle section (`pi r^2`).
fn circle_area(circle: &CircleGeom) -> f64 {
    std::f64::consts::PI * circle.radius * circle.radius
}

/// The unit vector of `a`, or `None` when it is degenerate.
fn unit3(a: [f64; 3]) -> Option<[f64; 3]> {
    let mag = v3_norm(a);
    if mag.is_finite() && mag > 1.0e-12 {
        Some([a[0] / mag, a[1] / mag, a[2] / mag])
    } else {
        None
    }
}

/// The power-basis derivative `c'(u)` of one reconstructed 3-D span.
fn span3_derivative(span: &SpanPoly3, u: f64) -> [f64; 3] {
    [
        span.x[1] + u * (2.0 * span.x[2] + 3.0 * u * span.x[3]),
        span.y[1] + u * (2.0 * span.y[2] + 3.0 * u * span.y[3]),
        span.z[1] + u * (2.0 * span.z[2] + 3.0 * u * span.z[3]),
    ]
}

/// The power-basis second derivative `c''(u)` of one reconstructed 3-D span.
fn span3_second_derivative(span: &SpanPoly3, u: f64) -> [f64; 3] {
    [
        2.0 * span.x[2] + 6.0 * u * span.x[3],
        2.0 * span.y[2] + 6.0 * u * span.y[3],
        2.0 * span.z[2] + 6.0 * u * span.z[3],
    ]
}

/// LP-SWEEP-RESAMPLE-1: the adaptive subdivision count of one reconstructed
/// span. The sub-segment sagitta of a curve with curvature `kappa` and
/// sub-segment arc length `h` is bounded by `kappa h^2 / 8`; with `h = L / n`
/// over the span's arc length `L`, `n = L sqrt(kappa / (8 tol))` keeps the
/// bound within `tol`. The span length and the maximum curvature are estimated
/// by fixed-order sampling (deterministic).
fn sweep_span_subdivisions(span: &SpanPoly3, tolerance: f64) -> usize {
    const SAMPLES: usize = 16;
    if !tolerance.is_finite() || !(tolerance > 0.0) {
        return 1;
    }
    let mut length = 0.0f64;
    let mut previous = eval_span3(span, 0.0);
    for k in 1..=SAMPLES {
        let u = k as f64 / SAMPLES as f64;
        let point = eval_span3(span, u);
        length += v3_norm(v3_sub(point, previous));
        previous = point;
    }
    let mut max_curvature = 0.0f64;
    for k in 0..=SAMPLES {
        let u = k as f64 / SAMPLES as f64;
        let d1 = span3_derivative(span, u);
        let d2 = span3_second_derivative(span, u);
        let speed = v3_norm(d1);
        if speed > 1.0e-12 {
            let curvature = v3_norm(v3_cross(d1, d2)) / (speed * speed * speed);
            if curvature.is_finite() {
                max_curvature = max_curvature.max(curvature);
            }
        }
    }
    if !(length > 0.0) || !(max_curvature > 0.0) {
        return 1;
    }
    let count = length * (max_curvature / (8.0 * tolerance)).sqrt();
    if !count.is_finite() {
        return 1;
    }
    (count.ceil() as usize).clamp(1, SWEEP_RESAMPLE_MAX)
}

/// LP-SWEEP-RESAMPLE-1: the per-interval adaptive subdivision counts of the
/// reconstructed path through `samples`, trimmed deterministically (largest
/// count first) so the total station count stays within
/// [`SWEEP_RESAMPLE_MAX`].
fn sweep_path_counts(samples: &[[f64; 3]], tolerance: f64) -> Result<Vec<usize>, Refusal> {
    let spans = spline_spans3(samples)?;
    let mut counts: Vec<usize> = spans
        .iter()
        .map(|span| sweep_span_subdivisions(span, tolerance))
        .collect();
    let mut total: usize = 1 + counts.iter().sum::<usize>();
    while total > SWEEP_RESAMPLE_MAX {
        let mut largest = 0usize;
        for (index, &count) in counts.iter().enumerate() {
            if count > counts[largest] {
                largest = index;
            }
        }
        if counts[largest] <= 1 {
            break;
        }
        counts[largest] -= 1;
        total -= 1;
    }
    Ok(counts)
}

/// LP-SWEEP-RESAMPLE-1: the adaptive number of stations (including endpoints)
/// the resampling emits for the path through `samples` at `tolerance`. A
/// straight path keeps the recorded station count; a tight curve emits more, up
/// to [`SWEEP_RESAMPLE_MAX`]. Exposed for the resampling fixture.
#[allow(dead_code)]
pub fn sweep_path_station_count(samples: &[[f64; 3]], tolerance: f64) -> usize {
    match sweep_path_counts(samples, tolerance) {
        Ok(counts) => 1 + counts.iter().sum::<usize>(),
        Err(_) => samples.len(),
    }
}

/// LP-SWEEP-RESAMPLE-1: the parallel-transport `x` axis at each station, by the
/// fixed-order double-reflection discipline the recording arm fixes (parallel
/// transport, never Frenet). `reference` seeds the first frame; each later
/// frame reflects the carried reference and the previous tangent across the
/// station chord. This keeps the ruled correspondence free of spurious twist.
fn parallel_transport_x(
    stations: &[[f64; 3]],
    directions: &[[f64; 3]],
    reference: [f64; 3],
) -> Vec<[f64; 3]> {
    let count = stations.len();
    let mut zs: Vec<[f64; 3]> = Vec::with_capacity(count);
    for direction in directions {
        zs.push(unit3(*direction).unwrap_or([0.0, 0.0, 1.0]));
    }
    let project = |vector: [f64; 3], z: [f64; 3]| -> [f64; 3] {
        let d = v3_dot(vector, z);
        [
            vector[0] - d * z[0],
            vector[1] - d * z[1],
            vector[2] - d * z[2],
        ]
    };
    let reflect = |vector: [f64; 3], axis: [f64; 3], axis_len2: f64| -> [f64; 3] {
        let scale = 2.0 * v3_dot(axis, vector) / axis_len2;
        [
            vector[0] - scale * axis[0],
            vector[1] - scale * axis[1],
            vector[2] - scale * axis[2],
        ]
    };
    let mut xs: Vec<[f64; 3]> = Vec::with_capacity(count);
    if count == 0 {
        return xs;
    }
    let mut r = reference;
    let mut previous_z = zs[0];
    let mut x = unit3(project(r, zs[0])).unwrap_or_else(|| perp_unit(zs[0]));
    xs.push(x);
    for i in 1..count {
        let chord = v3_sub(stations[i], stations[i - 1]);
        let chord_len2 = v3_dot(chord, chord);
        let mut reflected = r;
        if chord_len2 > 0.0 {
            let reflected_ref = reflect(r, chord, chord_len2);
            let reflected_z = reflect(previous_z, chord, chord_len2);
            let axis = v3_sub(zs[i], reflected_z);
            let axis_len2 = v3_dot(axis, axis);
            if axis_len2 > 0.0 {
                reflected = reflect(reflected_ref, axis, axis_len2);
            }
        }
        x = unit3(project(reflected, zs[i])).unwrap_or_else(|| perp_unit(zs[i]));
        xs.push(x);
        r = x;
        previous_z = zs[i];
    }
    xs
}

/// LP-SWEEP-RESAMPLE-1: the adaptive sagitta tolerance of one sweep carrier:
/// [`SWEEP_RESAMPLE_TOLERANCE_FRACTION`] times its largest section radius.
fn sweep_resample_tolerance(circles: &[CircleGeom]) -> f64 {
    let mut radius = 0.0f64;
    for circle in circles {
        radius = radius.max(circle.radius);
    }
    SWEEP_RESAMPLE_TOLERANCE_FRACTION * radius
}

/// LP-SWEEP-RESAMPLE-1: resample the recorded circle stations of a sweep
/// carrier along the exact reconstructed path spline (the ENV-SPLINE-1
/// clamped-cubic decomposition through the recorded centres) at the adaptive
/// sagitta-bound density.
///
/// The resampled swept surface is an APPROXIMATION of the true spline-path
/// tube: each ruled sub-segment deviates from the true path by at most the
/// sagitta bound `|c''| h^2 / 8 <= tolerance`, where the tolerance is
/// [`SWEEP_RESAMPLE_TOLERANCE_FRACTION`] times the section radius. That
/// deviation is carried in the fact's comparison band, exactly as the ring
/// `deflection` parameter already is. A straight path (every span collapses to
/// one subdivision) returns the recorded circles bit-for-bit; a closed halo
/// chain is left on the recorded stations. The frames are the recording arm's
/// fixed-order double-reflection parallel transport, so the ruled
/// correspondence has no spurious twist.
fn resample_sweep_circles(
    recorded: &[CircleGeom],
    closed: bool,
) -> Result<Vec<CircleGeom>, Refusal> {
    if recorded.len() < 2 || closed {
        return Ok(recorded.to_vec());
    }
    let centers: Vec<[f64; 3]> = recorded.iter().map(|circle| circle.center).collect();
    let tolerance = sweep_resample_tolerance(recorded);
    let counts = match sweep_path_counts(&centers, tolerance) {
        Ok(counts) => counts,
        Err(_) => return Ok(recorded.to_vec()),
    };
    if counts.iter().all(|&count| count <= 1) {
        return Ok(recorded.to_vec());
    }
    let spans = spline_spans3(&centers)?;
    let start_direction = unit3(span3_derivative(&spans[0], 0.0)).unwrap_or(recorded[0].normal());
    let mut stations: Vec<[f64; 3]> = Vec::new();
    let mut directions: Vec<[f64; 3]> = Vec::new();
    let mut radii: Vec<f64> = Vec::new();
    stations.push(recorded[0].center);
    directions.push(start_direction);
    radii.push(recorded[0].radius);
    for i in 0..spans.len() {
        let count = counts[i];
        let fallback = *directions.last().unwrap_or(&start_direction);
        for k in 1..=count {
            let u = k as f64 / count as f64;
            let point = eval_span3(&spans[i], u);
            let direction = unit3(span3_derivative(&spans[i], u)).unwrap_or(fallback);
            let radius = recorded[i].radius + (recorded[i + 1].radius - recorded[i].radius) * u;
            stations.push(point);
            directions.push(direction);
            radii.push(radius);
        }
    }
    let xs = parallel_transport_x(&stations, &directions, recorded[0].u);
    let mut out = Vec::with_capacity(stations.len());
    for i in 0..stations.len() {
        let z = directions[i];
        let x = xs[i];
        out.push(CircleGeom {
            center: stations[i],
            radius: radii[i],
            u: x,
            v: v3_cross(z, x),
        });
    }
    Ok(out)
}

/// LP-SWEEP-RESAMPLE-1: the recorded (NON-resampled) exact ruled-loft volume of
/// an all-circle section stack, exposed so the resampling fixture can contrast
/// the coarse carrier with the adaptive production arm ([`circle_loft_volume`]).
#[allow(dead_code)]
pub fn swept_circle_loft_volume_recorded(
    sections: &[Vec<ProfileEdge>],
    closed: bool,
) -> Result<f64, Refusal> {
    let validated = loft_sections(sections)?;
    let circles: Vec<CircleGeom> = validated
        .loops
        .iter()
        .map(|loop3| loop3.circle.ok_or(Refusal::Empty))
        .collect::<Result<_, _>>()?;
    let n_sec = circles.len();
    let mut total = 0.0f64;
    for j in 0..(n_sec - 1) {
        total += circle_pair_side_moment(&circles[j], &circles[j + 1]);
    }
    if !closed {
        let first = &circles[0];
        let last = &circles[n_sec - 1];
        total += -(1.0 / 3.0) * circle_area(first) * v3_dot(first.normal(), first.center);
        total += (1.0 / 3.0) * circle_area(last) * v3_dot(last.normal(), last.center);
    }
    if !total.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(total.abs())
}

/// The exact volume of a loft chain whose sections are matched conic/curved
/// segments (a whole-ellipse stack or a line+arc stack). The ruled side surface
/// between consecutive sections is integrated exactly per matched edge pair by
/// [`segment_pair_side_moment`] and the two planar end caps contribute the same
/// `(1/3) d A` divergence moment the polygon arm uses.
fn exact_conic_loft_volume(sections: &LoftSections, closed: bool) -> Result<f64, Refusal> {
    let n_sec = sections.loops.len();
    let mut total = 0.0f64;
    for j in 0..(n_sec - 1) {
        let a = sections.loops[j].segments.as_ref().ok_or(Refusal::Empty)?;
        let b = sections.loops[j + 1]
            .segments
            .as_ref()
            .ok_or(Refusal::Empty)?;
        if a.len() != b.len() {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                "LoftSectionMismatch"
            ));
        }
        for i in 0..a.len() {
            total += segment_pair_side_moment(a[i], b[i]);
        }
    }
    if !closed {
        let first = &sections.loops[0];
        let last = sections.loops.last().ok_or(Refusal::Empty)?;
        let d_first = v3_dot(first.normal, first.verts[0]);
        let d_last = v3_dot(last.normal, last.verts[0]);
        total += -(1.0 / 3.0) * first.area * d_first;
        total += (1.0 / 3.0) * last.area * d_last;
    }
    if !total.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(total.abs())
}

/// The exact volume of a loft chain. For an open chain the boundary is the
/// ruled side surface between consecutive stations plus the two end caps; for
/// a closed halo row the station list returns to its start and the side
/// surface closes on itself (no caps, the last station repeats the first and
/// its zero-length wrap segment contributes nothing). The winding direction is
/// not part of the row data, so the orientation of the recorded loops is
/// absorbed exactly as in the lathe arm.
pub(crate) fn loft_volume(sections: &LoftSections, closed: bool) -> Result<f64, Refusal> {
    if sections.loops.iter().all(|loop3| loop3.circle.is_some()) {
        return circle_loft_volume(sections, closed);
    }
    if sections.loops.iter().all(|loop3| loop3.segments.is_some()) {
        return exact_conic_loft_volume(sections, closed);
    }
    let mut total = 0.0f64;
    let n_sec = sections.loops.len();
    // The pinned loft convention: consecutive-station segments only
    // (`n_sec - 1`), regardless of the loop's closed flag â€” the closed wrap
    // is carried by the profile edges, not by an extra surface segment.
    // Byte-identity-pinned behavior; the former `if closed` was a dead
    // conditional with identical branches.
    let segment_count = n_sec - 1;
    for j in 0..segment_count {
        let a = &sections.loops[j];
        let b = &sections.loops[j + 1];
        let n = a.verts.len();
        // Matched ruled side patches between the corresponding edges.
        for i in 0..n {
            let a0 = a.verts[i];
            let a1 = a.verts[(i + 1) % n];
            let b0 = b.verts[i];
            let b1 = b.verts[(i + 1) % n];
            total += side_patch_moment(a0, a1, b0, b1);
        }
    }
    if !closed {
        // End caps: the recorded section is a flat polygon in the plane
        // `normal . x = d`, so its outward-facing divergence contribution is
        // `(1/3) d A`. The outward cap normal is opposite the recorded winding
        // normal at the first station (interior lies along the chain) and along
        // it at the last station.
        let first = &sections.loops[0];
        let last = sections.loops.last().ok_or(Refusal::Empty)?;
        let d_first = v3_dot(first.normal, first.verts[0]);
        let d_last = v3_dot(last.normal, last.verts[0]);
        let cap_first = -(1.0 / 3.0) * first.area * d_first;
        let cap_last = (1.0 / 3.0) * last.area * d_last;
        total += cap_first + cap_last;
    }
    if !total.is_finite() {
        return Err(Refusal::Empty);
    }
    Ok(total.abs())
}

/// LP-LOFT-CARRIER-1: the exact ruled-loft volume of a section stack through
/// the extended carrier (whole-ellipse and line+arc sections included),
/// exposed for the exactness fixture.
#[allow(dead_code)]
pub fn loft_carrier_volume(sections: &[Vec<ProfileEdge>], closed: bool) -> Result<f64, Refusal> {
    let validated = loft_sections(sections)?;
    loft_volume(&validated, closed)
}

/// LP-LOFT-CARRIER-1: the exact ruled side-surface moment (no end caps) between
/// two matched sections, exposed for the exactness fixture.
#[allow(dead_code)]
pub fn loft_pair_side_moment(a: &[ProfileEdge], b: &[ProfileEdge]) -> Result<f64, Refusal> {
    let loops = vec![profile_loop(a)?, profile_loop(b)?];
    loft_match_guard(&loops).map_err(|_| {
        envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "LoftSectionMismatch"
        )
    })?;
    // LP-LOFT-MATCH-1: a line+arc pair with unequal segment counts is refined
    // to the exact common substation before the per-segment integration.
    let refined: Vec<Vec<LoftSegment>> = if loops[0].kind == LoopKind::Curved {
        refine_curved_loops(&loops)?
    } else {
        loops
            .iter()
            .map(|loop3| loop3.segments.as_ref().cloned().ok_or(Refusal::Empty))
            .collect::<Result<_, _>>()?
    };
    let sa = refined.first().ok_or(Refusal::Empty)?;
    let sb = refined.get(1).ok_or(Refusal::Empty)?;
    if sa.len() != sb.len() {
        return Err(Refusal::Empty);
    }
    let mut total = 0.0f64;
    for i in 0..sa.len() {
        total += segment_pair_side_moment(sa[i], sb[i]);
    }
    Ok(total)
}

/// LP-LOFT-MATCH-1: the exact common substation of a loft section stack,
/// exposed for the exactness fixture. A matched line+arc stack is refined to
/// the union of the station join parameters; any other carrier returns its
/// landed segments unchanged.
#[allow(dead_code)]
pub fn loft_refined_segments(
    sections: &[Vec<ProfileEdge>],
) -> Result<Vec<Vec<LoftSegment>>, Refusal> {
    let loops: Vec<ProfileLoop> = sections
        .iter()
        .map(|section| profile_loop(section))
        .collect::<Result<_, _>>()?;
    loft_match_guard(&loops).map_err(|_| {
        envelope_refuse!(
            Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
            "LoftSectionMismatch"
        )
    })?;
    if loops[0].kind == LoopKind::Curved {
        refine_curved_loops(&loops)
    } else {
        loops
            .iter()
            .map(|loop3| loop3.segments.as_ref().cloned().ok_or(Refusal::Empty))
            .collect()
    }
}

/// LP-LOFT-CARRIER-1: the structural match check of a section stack, exposed so
/// the exactness fixture can observe the named `LoftSectionMismatch` refusal
/// directly.
#[allow(dead_code)]
pub fn loft_structure_mismatch(sections: &[Vec<ProfileEdge>]) -> Result<(), LoftRefusal> {
    let loops: Vec<ProfileLoop> = sections
        .iter()
        .map(|s| profile_loop(s))
        .collect::<Result<_, _>>()
        .map_err(|_| LoftRefusal::LoftSectionMismatch)?;
    loft_match_guard(&loops)
}

// ---------------------------------------------------------------------------
// Authoring arms: mirror placed-carrier
// ---------------------------------------------------------------------------

/// Applies the part's placed-carrier reflection to a local point.
pub(crate) fn mirror_point(p: [f64; 3], mirror: &str) -> [f64; 3] {
    match mirror {
        "x" => [-p[0], p[1], p[2]],
        "z" => [p[0], p[1], -p[2]],
        _ => [p[0], -p[1], p[2]],
    }
}

/// The signed-zero-normalized reflection of one coordinate: `x -> -x` except
/// that a zero keeps its bit pattern. This is mathematically the negation and a
/// bit-for-bit involution (`reflect_coord(reflect_coord(x)) == x`), so a double
/// reflection is the exact identity.
#[cfg(test)]
fn reflect_coord(value: f64) -> f64 {
    if value == 0.0 { value } else { -value }
}

/// Reflects a local point across the recorded coordinate plane.
#[cfg(test)]
fn reflect_point3(p: [f64; 3], axis: &str) -> [f64; 3] {
    let [x, y, z] = p;
    match axis {
        "x" => [reflect_coord(x), y, z],
        "z" => [x, y, reflect_coord(z)],
        _ => [x, reflect_coord(y), z],
    }
}

/// Reflects one recorded profile edge's control points.
#[cfg(test)]
fn reflect_profile_edge(edge: &ProfileEdge, axis: &str) -> ProfileEdge {
    match edge {
        ProfileEdge::Line { a, b } => ProfileEdge::Line {
            a: reflect_point3(*a, axis),
            b: reflect_point3(*b, axis),
        },
        ProfileEdge::Spline { points, net } => ProfileEdge::Spline {
            points: points.iter().map(|p| reflect_point3(*p, axis)).collect(),
            net: net
                .as_ref()
                .map(|net| net.map_points(|p| reflect_point3(p, axis))),
        },
        ProfileEdge::Circle {
            center,
            radius,
            normal,
        } => ProfileEdge::Circle {
            center: reflect_point3(*center, axis),
            radius: *radius,
            normal: reflect_point3(*normal, axis),
        },
        ProfileEdge::Ellipse {
            center,
            x_radius,
            y_radius,
            normal,
            x_dir,
        } => ProfileEdge::Ellipse {
            center: reflect_point3(*center, axis),
            x_radius: *x_radius,
            y_radius: *y_radius,
            normal: reflect_point3(*normal, axis),
            x_dir: reflect_point3(*x_dir, axis),
        },
        // A reflection reverses the arc traversal: the reflected carrier is
        // the same circle swept from `-end` to `-start`.
        ProfileEdge::Arc {
            center,
            radius,
            normal,
            x_dir,
            start_angle,
            end_angle,
        } => ProfileEdge::Arc {
            center: reflect_point3(*center, axis),
            radius: *radius,
            normal: reflect_point3(*normal, axis),
            x_dir: reflect_point3(*x_dir, axis),
            start_angle: -*end_angle,
            end_angle: -*start_angle,
        },
    }
}

/// Reflects one recorded station frame across the coordinate plane: the origin
/// and each axis direction reflect, so the placed profile reflects exactly.
#[cfg(test)]
fn reflect_station(station: &StationFrame, axis: &str) -> StationFrame {
    StationFrame {
        origin: reflect_point3(station.origin, axis),
        x_dir: reflect_point3(station.x_dir, axis),
        y_dir: reflect_point3(station.y_dir, axis),
        z_dir: reflect_point3(station.z_dir, axis),
    }
}

/// Reflects one lathe profile edge (the `(x, z)` profile plane). Only the `z`
/// reflection is representable as the same `x >= 0` profile.
#[cfg(test)]
fn reflect_lathe_edge(edge: &LatheEdge) -> LatheEdge {
    let reflect = |p: [f64; 2]| {
        let [x, z] = p;
        [x, reflect_coord(z)]
    };
    match edge {
        LatheEdge::Line { a, b } => LatheEdge::Line {
            a: reflect(*a),
            b: reflect(*b),
        },
        LatheEdge::Spline {
            points,
            net,
            tangents,
        } => LatheEdge::Spline {
            points: points.iter().map(|p| reflect(*p)).collect(),
            net: net.clone(),
            tangents: tangents.map(|t| t.map(|[x, z]| [x, -z])),
        },
        // Reflecting the axial coordinate mirrors the angle about the radial
        // axis.
        LatheEdge::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => LatheEdge::Arc {
            center: reflect(*center),
            radius: *radius,
            start_angle: -start_angle,
            end_angle: -end_angle,
        },
    }
}

/// Reflects one kernel row's control points across a coordinate plane through
/// the origin: an exact isometry whose patch grid (edge counts and degrees) is
/// reused exactly, so no surface is re-approximated. The magnitude of every
/// certified fact is invariant and the orientation flips (the change-of-
/// variables theorem, `det R = -1`). `reflect_solid` is an involution:
/// `reflect_solid(reflect_solid(x)) == x` bit-for-bit.
#[cfg(test)]
pub(crate) fn reflect_solid(solid: &SolidSpec, axis: &str) -> Result<SolidSpec, Refusal> {
    let reflected = match solid {
        // The origin-centred primitives are symmetric about every coordinate
        // plane through the origin, so the reflection leaves them unchanged.
        SolidSpec::Box { .. }
        | SolidSpec::Cylinder { .. }
        | SolidSpec::Sphere { .. }
        | SolidSpec::Torus { .. } => solid.clone(),
        // A frustum is symmetric about the x/y planes; the z reflection swaps
        // the two radii.
        SolidSpec::Cone {
            bottom_radius,
            top_radius,
            height,
        } => SolidSpec::Cone {
            bottom_radius: if axis == "z" {
                *top_radius
            } else {
                *bottom_radius
            },
            top_radius: if axis == "z" {
                *bottom_radius
            } else {
                *top_radius
            },
            height: *height,
        },
        SolidSpec::Lathe {
            profile,
            arc_deg,
            start_deg,
        } => {
            if axis == "z" {
                SolidSpec::Lathe {
                    profile: profile.iter().map(reflect_lathe_edge).collect(),
                    arc_deg: *arc_deg,
                    start_deg: *start_deg,
                }
            } else if *arc_deg >= 360.0 {
                // A full revolution is symmetric about any plane through its
                // axis; the recorded `(x, z)` profile is unchanged.
                solid.clone()
            } else {
                // A partial wedge reflected about a plane through the z axis
                // maps the angular interval `[t0, t1]` to `[pi - t1, pi - t0]`
                // for the YZ plane (x -> -x) and to `[-t1, -t0]` for the XZ
                // plane (y -> -y); both are the same `(x, z)` profile with a
                // recorded start. In degrees: `start' = 180 - (start + arc)`
                // and `start' = -(start + arc)` respectively.
                let start = if axis == "y" {
                    -(*start_deg + *arc_deg)
                } else {
                    180.0 - (*start_deg + *arc_deg)
                };
                SolidSpec::Lathe {
                    profile: profile.clone(),
                    arc_deg: *arc_deg,
                    start_deg: start,
                }
            }
        }
        SolidSpec::SectionLathe {
            profile,
            holes,
            arc_deg,
            start_deg,
        } => {
            let reflect_ring =
                |ring: &Vec<LatheEdge>| ring.iter().map(reflect_lathe_edge).collect();
            if axis == "z" {
                SolidSpec::SectionLathe {
                    profile: reflect_ring(profile),
                    holes: holes.iter().map(reflect_ring).collect(),
                    arc_deg: *arc_deg,
                    start_deg: *start_deg,
                }
            } else if *arc_deg >= 360.0 {
                solid.clone()
            } else {
                let start = if axis == "y" {
                    -(*start_deg + *arc_deg)
                } else {
                    180.0 - (*start_deg + *arc_deg)
                };
                SolidSpec::SectionLathe {
                    profile: profile.clone(),
                    holes: holes.clone(),
                    arc_deg: *arc_deg,
                    start_deg: start,
                }
            }
        }
        SolidSpec::Prism {
            profile,
            amount,
            both,
        } => SolidSpec::Prism {
            profile: profile
                .iter()
                .map(|edge| reflect_profile_edge(edge, axis))
                .collect(),
            amount: *amount,
            both: *both,
        },
        SolidSpec::SectionPrism {
            profile,
            holes,
            amount,
            both,
        } => {
            let reflect_ring = |ring: &Vec<ProfileEdge>| {
                ring.iter().map(|e| reflect_profile_edge(e, axis)).collect()
            };
            SolidSpec::SectionPrism {
                profile: reflect_ring(profile),
                holes: holes.iter().map(reflect_ring).collect(),
                amount: *amount,
                both: *both,
            }
        }
        // The trim carrier's scalar pullback net is tied to the profile
        // parametrization, so its reflection is not representable as the same
        // row; refuse typed rather than record a mismatched net.
        SolidSpec::TrimPrism { .. } => {
            return Err(envelope_refuse!(
                Refusal::UnsupportedEnvelope(EnvelopeCase::NonCanonicalCarrier),
                ""
            ));
        }
        SolidSpec::Loft {
            sections,
            closed,
            reconcile,
        } => SolidSpec::Loft {
            sections: sections
                .iter()
                .map(|section| {
                    section
                        .iter()
                        .map(|edge| reflect_profile_edge(edge, axis))
                        .collect()
                })
                .collect(),
            closed: *closed,
            reconcile: *reconcile,
        },
        // A reflected screw sweep flips its handedness; the test helper does not
        // author it.
        SolidSpec::ScrewSweep { .. } => return Err(Refusal::Empty),
        // A reflected tube keeps its pieces but flips each arc's turn sense;
        // the test helper does not author it.
        SolidSpec::Tube { .. } | SolidSpec::SolidSweep { .. } => return Err(Refusal::Empty),
        SolidSpec::Polyhedron {
            vertices,
            faces,
            nets,
            face_nets,
        } => {
            // A reflection reverses every loop and reflects every net control point.
            SolidSpec::Polyhedron {
                vertices: vertices.iter().map(|v| reflect_point3(*v, axis)).collect(),
                faces: faces
                    .iter()
                    .map(|f| f.iter().rev().copied().collect())
                    .collect(),
                nets: nets
                    .iter()
                    .map(|n| crate::bd_bridge::BsplineNetSpec {
                        degree_u: n.degree_u,
                        degree_v: n.degree_v,
                        knots_u: n.knots_u.clone(),
                        knots_v: n.knots_v.clone(),
                        points: n.points.iter().map(|p| reflect_point3(*p, axis)).collect(),
                        weights: n.weights.clone(),
                        fit_error: n.fit_error,
                    })
                    .collect(),
                face_nets: face_nets
                    .iter()
                    .map(|b| crate::bd_bridge::FaceNetBinding {
                        face: b.face,
                        net: b.net,
                        loop_uv: b.loop_uv.iter().rev().copied().collect(),
                    })
                    .collect(),
            }
        }
        SolidSpec::Member {
            profile,
            stations,
            ruled,
        } => SolidSpec::Member {
            // The profile is recorded in station-local coordinates, so the
            // world reflection acts on the station frames: reflecting both the
            // profile and the frame would cancel. The placed section
            // `origin + x_dir * x + y_dir * y + z_dir * z` reflects exactly.
            profile: profile.clone(),
            stations: stations
                .iter()
                .map(|station| reflect_station(station, axis))
                .collect(),
            ruled: *ruled,
        },
    };
    Ok(reflected)
}

/// The world bounding box of one placed solid.
///
/// LP-BBOX-CARRIER-1: the attributed carrier class (a placed cylinder) is
/// tightened to its EXACT analytic world AABB; every other carrier keeps the
/// landed rotated-local-AABB path byte-identically. On the `LOOK_TRACE` stream
/// one `bbox_carrier_diag` line is emitted per contributing carrier, per axis
/// and side, carrying the used extent, the exact `occ` extent, the hull extent
/// and the signed delta, so the bbox derivation is attributable from data.
pub(crate) fn part_world_bbox(part: &PartSpec) -> Result<[[f64; 3]; 2], Refusal> {
    let hull = part_world_bbox_hull(part)?;
    let exact = exact_carrier_world_bbox(part);
    let used = exact.unwrap_or(hull);
    if std::env::var_os("LOOK_TRACE").is_some() {
        emit_bbox_carrier_diag(part, &hull, exact.as_ref(), &used);
    }
    Ok(used)
}

/// LP-BBOX-CARRIER-1: the exact world AABB of a placed CYLINDER. The landed
/// local-bbox-corner rotation is a sound but loose enclosure; a cylinder of
/// half-length `h/2`, radius `r` and world axis unit vector `n` attains, on
/// world axis `i`, the extent `(h/2)*|n_i| + r*sqrt(1 - n_i^2)` (at the rim),
/// so the exact AABB follows in closed form. `None` for every other carrier
/// class, whose rotated-AABB hull stays the certified bound.
fn exact_carrier_world_bbox(part: &PartSpec) -> Option<[[f64; 3]; 2]> {
    let (radius, height, axis) = match &part.solid {
        SolidSpec::Cylinder {
            radius,
            height,
            axis,
        } => (*radius, *height, axis.as_str()),
        _ => return None,
    };
    if !(radius.is_finite() && height.is_finite()) || radius <= 0.0 || height <= 0.0 {
        return None;
    }
    let local_axis = match axis {
        "x" => [1.0, 0.0, 0.0],
        "y" => [0.0, 1.0, 0.0],
        _ => [0.0, 0.0, 1.0],
    };
    let rotated = match part.rotation {
        Some(rotation) => rotation.apply(local_axis),
        None => {
            let rz = part.rz.to_radians();
            if rz == 0.0 {
                local_axis
            } else {
                let (sin, cos) = rz.sin_cos();
                [
                    local_axis[0] * cos - local_axis[1] * sin,
                    local_axis[0] * sin + local_axis[1] * cos,
                    local_axis[2],
                ]
            }
        }
    };
    let axis_dir = match part.mirror.as_deref() {
        Some(plane) => mirror_point(rotated, plane),
        None => rotated,
    };
    let center = [part.x, part.y, part.z];
    let half_length = 0.5 * height;
    let mut min = [0.0f64; 3];
    let mut max = [0.0f64; 3];
    for (i, (min_i, max_i)) in min.iter_mut().zip(max.iter_mut()).enumerate() {
        let n = axis_dir[i].abs().min(1.0);
        let radial = (1.0 - n * n).max(0.0).sqrt();
        let half = half_length * n + radius * radial;
        *min_i = center[i] - half;
        *max_i = center[i] + half;
    }
    Some([min, max])
}

/// LP-BBOX-CARRIER-1: the `LOOK_TRACE` attribution line per contributing
/// carrier, per axis and side. `extent`/`occ`/`delta` are the used extent, the
/// exact analytic extent and their signed difference; `hull` carries the
/// landed rotated-local-AABB extent so the pre-fix over-approximation stays
/// visible after the exact derivation lands.
fn emit_bbox_carrier_diag(
    part: &PartSpec,
    hull: &[[f64; 3]; 2],
    exact: Option<&[[f64; 3]; 2]>,
    used: &[[f64; 3]; 2],
) {
    let source = part.label.as_deref().unwrap_or("<unlabeled>");
    let carrier = format!("{:?}", solid_carrier_class(&part.solid));
    for axis in 0..3 {
        let axis_name = ["x", "y", "z"][axis];
        for (side, corner) in [("min", 0usize), ("max", 1usize)] {
            let extent = used[corner][axis];
            let hull_extent = hull[corner][axis];
            let occ = match exact {
                Some(e) => e[corner][axis],
                None => hull_extent,
            };
            let delta = extent - occ;
            look_trace(&format!(
                "bbox_carrier_diag axis={axis_name} side={side} source={source} carrier={carrier} extent={extent:e} occ={occ:e} delta={delta:e} hull={hull_extent:e}"
            ));
        }
    }
}

/// The landed hull path: rotate the local bbox corners by the recorded frame
/// (or by the pure-z `rz` when no frame was recorded), reflect the rotated
/// corners about the coordinate plane (when the mirror arm recorded one), then
/// translate by the recorded origin. The AABB of the 8 placed corners is the
/// sound world bound under the orthonormal placement.
fn part_world_bbox_hull(part: &PartSpec) -> Result<[[f64; 3]; 2], Refusal> {
    let local = solid_local_bbox(&part.solid)?;
    let frame = part.rotation;
    let rz = part.rz.to_radians();
    let cos = rz.cos();
    let sin = rz.sin();
    let corners = [
        [local[0][0], local[0][1], local[0][2]],
        [local[0][0], local[0][1], local[1][2]],
        [local[0][0], local[1][1], local[0][2]],
        [local[0][0], local[1][1], local[1][2]],
        [local[1][0], local[0][1], local[0][2]],
        [local[1][0], local[0][1], local[1][2]],
        [local[1][0], local[1][1], local[0][2]],
        [local[1][0], local[1][1], local[1][2]],
    ];
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for corner in corners {
        // The recorded rotation places the local corner; the mirror then
        // reflects the placed (rotated) corner about the coordinate plane and
        // the translation carries the recorded (already reflected) origin.
        // This is `translate(M o) Ã¢Ë†Ëœ mirror Ã¢Ë†Ëœ R`, exactly the world reflection
        // `M Ã¢Ë†Ëœ (translate(o) Ã¢Ë†Ëœ R)` for any rotation frame.
        let rotated = match frame {
            Some(rotation) => rotation.apply(corner),
            None => {
                if rz == 0.0 {
                    corner
                } else {
                    [
                        corner[0] * cos - corner[1] * sin,
                        corner[0] * sin + corner[1] * cos,
                        corner[2],
                    ]
                }
            }
        };
        let point = match part.mirror.as_deref() {
            Some(axis) => {
                let p = mirror_point(rotated, axis);
                [p[0] + part.x, p[1] + part.y, p[2] + part.z]
            }
            None => [
                rotated[0] + part.x,
                rotated[1] + part.y,
                rotated[2] + part.z,
            ],
        };
        for axis in 0..3 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    Ok([min, max])
}

// ---------------------------------------------------------------------------
// Screw sweep (exact helix sweep): M(theta) = Rot(axis, theta) + lead theta axis.
// ---------------------------------------------------------------------------

/// The direction `v` turned by `theta` about the unit `axis` (Rodrigues).
pub(crate) fn screw_dir(v: [f64; 3], axis: [f64; 3], theta: f64) -> [f64; 3] {
    let (s, c) = theta.sin_cos();
    let k = axis;
    let kxv = [
        k[1] * v[2] - k[2] * v[1],
        k[2] * v[0] - k[0] * v[2],
        k[0] * v[1] - k[1] * v[0],
    ];
    let kv = k[0] * v[0] + k[1] * v[1] + k[2] * v[2];
    [
        v[0] * c + kxv[0] * s + k[0] * kv * (1.0 - c),
        v[1] * c + kxv[1] * s + k[1] * kv * (1.0 - c),
        v[2] * c + kxv[2] * s + k[2] * kv * (1.0 - c),
    ]
}

/// The point `p` moved by the screw motion `M(theta)`.
pub(crate) fn screw_point(
    p: [f64; 3],
    origin: [f64; 3],
    axis: [f64; 3],
    lead: f64,
    theta: f64,
) -> [f64; 3] {
    let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
    let r = screw_dir(d, axis, theta);
    let t = lead * theta;
    [
        origin[0] + r[0] + t * axis[0],
        origin[1] + r[1] + t * axis[1],
        origin[2] + r[2] + t * axis[2],
    ]
}

/// One section edge moved by `M(theta)`: a rigid motion maps every recorded
/// carrier exactly (points, centres, frames, rational control nets).
pub(crate) fn screw_edge(
    edge: &ProfileEdge,
    origin: [f64; 3],
    axis: [f64; 3],
    lead: f64,
    theta: f64,
) -> ProfileEdge {
    let pt = |p: [f64; 3]| screw_point(p, origin, axis, lead, theta);
    let dir = |v: [f64; 3]| screw_dir(v, axis, theta);
    match edge {
        ProfileEdge::Line { a, b } => ProfileEdge::Line {
            a: pt(*a),
            b: pt(*b),
        },
        ProfileEdge::Spline { points, net } => ProfileEdge::Spline {
            points: points.iter().map(|p| pt(*p)).collect(),
            net: net.as_ref().map(|net| {
                let mut moved = net.clone();
                moved.control_points = net.control_points.iter().map(|p| pt(*p)).collect();
                moved
            }),
        },
        ProfileEdge::Circle {
            center,
            radius,
            normal,
        } => ProfileEdge::Circle {
            center: pt(*center),
            radius: *radius,
            normal: dir(*normal),
        },
        ProfileEdge::Ellipse {
            center,
            x_radius,
            y_radius,
            normal,
            x_dir,
        } => ProfileEdge::Ellipse {
            center: pt(*center),
            x_radius: *x_radius,
            y_radius: *y_radius,
            normal: dir(*normal),
            x_dir: dir(*x_dir),
        },
        ProfileEdge::Arc {
            center,
            radius,
            normal,
            x_dir,
            start_angle,
            end_angle,
        } => ProfileEdge::Arc {
            center: pt(*center),
            radius: *radius,
            normal: dir(*normal),
            x_dir: dir(*x_dir),
            start_angle: *start_angle,
            end_angle: *end_angle,
        },
    }
}

/// Stations per full turn of the realized (chorded) screw sweep.
pub(crate) const SCREW_STATIONS_PER_TURN: usize = 32;

/// The screw images of the section at the realized stations, `theta = 0` to
/// `turn` (both ends included).
pub(crate) fn screw_stations(
    section: &[ProfileEdge],
    origin: [f64; 3],
    axis: [f64; 3],
    lead: f64,
    turn: f64,
) -> Vec<Vec<ProfileEdge>> {
    let steps = ((turn.abs() / std::f64::consts::TAU) * SCREW_STATIONS_PER_TURN as f64)
        .ceil()
        .max(1.0) as usize;
    (0..=steps)
        .map(|k| {
            let theta = turn * k as f64 / steps as f64;
            section
                .iter()
                .map(|edge| screw_edge(edge, origin, axis, lead, theta))
                .collect()
        })
        .collect()
}

/// The exact volume of a screw sweep: for a rigid motion of a planar section
/// the swept volume rate is `A (v_c . n)` (the rotation term integrates to
/// zero about the section centroid `c`), and for a screw motion both `v_c`
/// and `n` turn together, so `V = A |turn (v_c . n)|` with
/// `v_c = axis x (c - origin) + lead axis`. Exact for a sweep that does not
/// overlap itself (adjacent turns apart), which the corpus coils and threads
/// are.
pub(crate) fn screw_sweep_volume(
    section: &[ProfileEdge],
    origin: [f64; 3],
    axis: [f64; 3],
    lead: f64,
    turn: f64,
) -> Result<f64, Refusal> {
    if !(turn.is_finite() && lead.is_finite()) || turn == 0.0 {
        return Err(Refusal::Empty);
    }
    let lp = profile_loop(section)?;
    let c = match &lp.circle {
        Some(_) => match section {
            [ProfileEdge::Circle { center, .. }] => *center,
            _ => polygon_centroid(&lp.verts, lp.normal),
        },
        None => polygon_centroid(&lp.verts, lp.normal),
    };
    let d = [c[0] - origin[0], c[1] - origin[1], c[2] - origin[2]];
    let v = [
        axis[1] * d[2] - axis[2] * d[1] + lead * axis[0],
        axis[2] * d[0] - axis[0] * d[2] + lead * axis[1],
        axis[0] * d[1] - axis[1] * d[0] + lead * axis[2],
    ];
    let vn = v[0] * lp.normal[0] + v[1] * lp.normal[1] + v[2] * lp.normal[2];
    let volume = lp.area * (turn * vn).abs();
    if !(volume.is_finite() && volume > 0.0) {
        return Err(Refusal::Empty);
    }
    Ok(volume)
}

/// The area centroid of a planar polygon (fan from the first vertex,
/// weighted by the signed areas against `normal`).
fn polygon_centroid(verts: &[[f64; 3]], normal: [f64; 3]) -> [f64; 3] {
    let p0 = verts[0];
    let (mut c, mut w) = ([0.0f64; 3], 0.0f64);
    for i in 1..verts.len().saturating_sub(1) {
        let (a, b) = (verts[i], verts[i + 1]);
        let u = [a[0] - p0[0], a[1] - p0[1], a[2] - p0[2]];
        let v = [b[0] - p0[0], b[1] - p0[1], b[2] - p0[2]];
        let cr = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let wi = cr[0] * normal[0] + cr[1] * normal[1] + cr[2] * normal[2];
        for k in 0..3 {
            c[k] += wi * (p0[k] + a[k] + b[k]) / 3.0;
        }
        w += wi;
    }
    if w.abs() > 0.0 {
        [c[0] / w, c[1] / w, c[2] / w]
    } else {
        p0
    }
}

#[cfg(test)]
mod screw_sweep_tests {
    use super::*;

    /// Known answer: a circle of radius `a` swept (Frenet) along a helix of
    /// radius `r` is a tube of volume `pi a^2 L`, `L` the helix length.
    #[test]
    fn a_circle_screw_sweep_has_the_tube_volume() {
        for &(pitch, height, r, a, sign) in &[
            (10.0_f64, 40.0_f64, 34.5_f64, 5.9_f64, 1.0_f64), // H-3: hypercar spring scale
            (8.0, 24.0, 20.0, 2.0, -1.0),                     // H-3: left-handed
        ] {
            let lead = sign * pitch / std::f64::consts::TAU;
            let turn = sign * std::f64::consts::TAU * height / pitch;
            // The Frenet start section: centred at (r, 0, 0), normal along
            // the helix tangent (0, r, lead) at theta = 0 (sign folded in).
            let t = [0.0, sign * r, lead * sign];
            let n = (t[1] * t[1] + t[2] * t[2]).sqrt();
            let section = vec![ProfileEdge::Circle {
                center: [r, 0.0, 0.0],
                radius: a,
                normal: [0.0, t[1] / n, t[2] / n],
            }];
            let v = screw_sweep_volume(&section, [0.0; 3], [0.0, 0.0, 1.0], lead, turn)
                .expect("a tube volume");
            let length = turn.abs() * r.hypot(lead);
            let exact = std::f64::consts::PI * a * a * length;
            assert!((v - exact).abs() <= 1.0e-12 * exact, "{v} vs {exact}"); // H-3: rounding
        }
    }
}

// ---------------------------------------------------------------------------
// Loft apexes: a point section (one zero-length line) at either end.
// ---------------------------------------------------------------------------

/// An apex section's point.
fn loft_apex_point(section: &[ProfileEdge]) -> Option<[f64; 3]> {
    match section {
        [ProfileEdge::Line { a, b }] if a == b => Some(*a),
        _ => None,
    }
}

/// `(first apex, last apex, core sections)` of a loft that ends at an apex,
/// or `None` when neither end is one.
pub(crate) fn split_loft_apexes(
    sections: &[Vec<ProfileEdge>],
) -> Option<(Option<[f64; 3]>, Option<[f64; 3]>, Vec<Vec<ProfileEdge>>)> {
    let first = sections.first().and_then(|s| loft_apex_point(s));
    let last = if sections.len() > 1 {
        sections.last().and_then(|s| loft_apex_point(s))
    } else {
        None
    };
    if first.is_none() && last.is_none() {
        return None;
    }
    let lo = usize::from(first.is_some());
    let hi = sections.len() - usize::from(last.is_some());
    Some((
        first,
        last,
        sections.get(lo..hi).map(<[_]>::to_vec).unwrap_or_default(),
    ))
}

/// The exact volume of the cone from `apex` over a planar section: the
/// section's exact area times the apex's distance from its plane, over 3.
pub(crate) fn loft_apex_cone_volume(
    section: &[ProfileEdge],
    apex: [f64; 3],
) -> Result<f64, Refusal> {
    let lp = profile_loop(section)?;
    let p = *lp.verts.first().ok_or(Refusal::Empty)?;
    let d = [p[0] - apex[0], p[1] - apex[1], p[2] - apex[2]];
    let h = (lp.normal[0] * d[0] + lp.normal[1] * d[1] + lp.normal[2] * d[2]).abs();
    let v = lp.area * h / 3.0;
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(Refusal::Empty)
    }
}
