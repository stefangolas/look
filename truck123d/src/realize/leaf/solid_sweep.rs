#![deny(dead_code)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Clean-room solid-swept volume envelopes (`FR-D1`, `FR-D3`).
//!
//! Realizes [`SolidSweepSpec::Motion`] for translational, fixed-axis
//! rotational, and constant-lead helical screw motions using exact analytical
//! grazing conditions `Phi_k(u,v) = n_k . v = 0`, active sharp-edge strips,
//! ingress/egress end-cap trimming, focal self-intersection clipping, and
//! exact analytic or bounded `RationalNet` carriers (`eta <= 10^-8 * min_r` with
//! honest `ConstructionGrade` / `P2Grade` downgrades).

use std::collections::{BTreeMap, BTreeSet};

use truck_epistemics::realize::RefusalKind;
use truck_epistemics::{P2Grade, Policy};
use truck_shapeops::boolean::nary::{ConstructionGrade, LeafSolid, RationalNet};

use crate::bd_bridge::{LatheEdge, SolidSweepSpec, SplineNet, SweepMotionSpec, SweepToolSpec};

use super::{
    AuthoredK, Cause, EdgeGeom, P3, conic_arc_u, conic_ruled_arc_net, conic_ruled_arc_pole_net,
    earclip_checked, emit_conic_disk_cap_ogrid, is_simple_2d, orient_outward, refuse,
    signed_area_2d,
};

const TOL_ZERO_30: f64 = 1.0e-30; // H-3
const TOL_ZERO_28: f64 = 1.0e-28; // H-3
const TOL_ZERO_24: f64 = 1.0e-24; // H-3
const TOL_ZERO_22: f64 = 1.0e-22; // H-3
const TOL_ZERO_20: f64 = 1.0e-20; // H-3
const TOL_ZERO_18: f64 = 1.0e-18; // H-3
const TOL_TINY_16: f64 = 1.0e-16; // H-3
const TOL_DET_15: f64 = 1.0e-15; // H-3
const TOL_REL_14: f64 = 1.0e-14; // H-3
const TOL_REL_13: f64 = 1.0e-13; // H-3
const TOL_REL_12: f64 = 1.0e-12; // H-3
const TOL_REL_11: f64 = 1.0e-11; // H-3
const TOL_REL_10: f64 = 1.0e-10; // H-3
const TOL_REL_9: f64 = 1.0e-9; // H-3
const TOL_REL_8: f64 = 1.0e-8; // H-3
const TOL_REL_7: f64 = 1.0e-7; // H-3
const TOL_REL_6: f64 = 1.0e-6; // H-3
const TOL_REL_5: f64 = 1.0e-5; // H-3
const TOL_REL_4: f64 = 1.0e-4; // H-3
const TOL_REL_3: f64 = 1.0e-3; // H-3

/// Result of realizing a [`SolidSweepSpec`]: one or more closed manifold
/// [`LeafSolid`]s (united via `BoolFn::Or` when `leaves.len() > 1`), together
/// with the cumulative [`ConstructionGrade`] and recorded witness residuals.
#[derive(Clone, Debug)]
pub struct SolidSweepOutput {
    pub leaves: Vec<LeafSolid>,
    pub grade: ConstructionGrade,
    pub residuals: Vec<String>,
}

// ---------------------------------------------------------------------------
// Basic vector, Rodrigues rotation, screw, and determinism helpers (N1-N4)
// ---------------------------------------------------------------------------

#[inline]
pub(super) fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub(super) fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub(super) fn scale(a: P3, s: f64) -> P3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
pub(super) fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(super) fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
pub(super) fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

pub(super) fn unit(a: P3) -> Option<P3> {
    let len = norm(a);
    (len.is_finite() && len > f64::MIN_POSITIVE).then(|| scale(a, 1.0 / len))
}

pub(super) fn orthonormal_basis(axis: P3) -> Option<(P3, P3)> {
    let u = unit(axis)?;
    let seed = if u[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let e1 = unit(cross(u, seed))?;
    let e2 = cross(u, e1);
    Some((e1, e2))
}

pub(super) fn rotate_dir(v: P3, axis_u: P3, theta: f64) -> P3 {
    let (s, c) = theta.sin_cos();
    let k_dot_v = dot(axis_u, v);
    let k_cross_v = cross(axis_u, v);
    [
        v[0] * c + k_cross_v[0] * s + axis_u[0] * k_dot_v * (1.0 - c),
        v[1] * c + k_cross_v[1] * s + axis_u[1] * k_dot_v * (1.0 - c),
        v[2] * c + k_cross_v[2] * s + axis_u[2] * k_dot_v * (1.0 - c),
    ]
}

pub(super) fn rotate_point(p: P3, origin: P3, axis_u: P3, theta: f64) -> P3 {
    add(origin, rotate_dir(sub(p, origin), axis_u, theta))
}

fn screw_point(p: P3, origin: P3, axis_u: P3, lead: f64, theta: f64) -> P3 {
    add(
        rotate_point(p, origin, axis_u, theta),
        scale(axis_u, lead * theta),
    )
}

pub(super) fn bezier_knots(deg: usize) -> Vec<f64> {
    let mut k = Vec::with_capacity(2 * (deg + 1));
    k.extend(std::iter::repeat_n(0.0_f64, deg + 1));
    k.extend(std::iter::repeat_n(1.0_f64, deg + 1));
    k
}

pub(super) fn record_fitted_grade(
    grade: &mut ConstructionGrade,
    residuals: &mut Vec<String>,
    label: &str,
    eta: f64,
    feature_radius: f64,
) {
    let scale = feature_radius.abs().max(f64::MIN_POSITIVE);
    let tau_in = Policy::default_construction().tau_in * scale;
    if eta <= tau_in {
        grade.join(&P2Grade::Snapped { eta }, eta);
    } else {
        grade.join(&P2Grade::FloatDecided, eta);
    }
    residuals.push(format!("{label}:eta={eta:.3e},scale={scale:.3e}"));
}

pub(super) fn finalize_authored_k(mut k: AuthoredK) -> Result<LeafSolid, Cause> {
    orient_outward(&mut k);
    if let Err(detail) = k.validate() {
        return Err(refuse(RefusalKind::WindingAuditFailed, &detail));
    }
    let boundary = k.boundary().ok_or_else(|| {
        refuse(
            RefusalKind::WindingAuditFailed,
            "solid sweep boundary failed RZ-29 incidence audit",
        )
    })?;
    Ok(LeafSolid::from_boundary(k.digest(), boundary))
}

/// Validates and finalizes an `AuthoredK` whose faces were already oriented outward
/// from exact surface normals, propagating half-edge consistency per component without
/// flipping based on polygonal chord volume.
fn finalize_preoriented_k(mut k: AuthoredK) -> Result<LeafSolid, Cause> {
    let nf = k.faces.len();
    let mut incidence: std::collections::BTreeMap<usize, Vec<(usize, bool)>> =
        std::collections::BTreeMap::new();
    for (fi, f) in k.faces.iter().enumerate() {
        for h in &f.loop_ {
            incidence.entry(h.edge).or_default().push((fi, h.forward));
        }
    }
    let mut flipped = vec![false; nf];
    let mut visited = vec![false; nf];
    for start in 0..nf {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut stack = vec![start];
        while let Some(fi) = stack.pop() {
            let half: Vec<(usize, bool)> = match k.faces.get(fi) {
                Some(f) => f.loop_.iter().map(|h| (h.edge, h.forward)).collect(),
                None => continue,
            };
            for (e, fwd) in half {
                let Some(uses) = incidence.get(&e) else {
                    continue;
                };
                if uses.len() != 2 {
                    continue;
                }
                let cur = fwd ^ flipped[fi];
                for &(nj, nfwd) in uses {
                    if nj == fi {
                        continue;
                    }
                    if let Some(slot) = visited.get(nj).copied() {
                        if !slot {
                            visited[nj] = true;
                            flipped[nj] = nfwd ^ !cur;
                            stack.push(nj);
                        }
                    }
                }
            }
        }
    }
    for (fi, &flip) in flipped.iter().enumerate() {
        if flip {
            k.reverse_face(fi);
        }
    }
    if let Err(detail) = k.validate() {
        return Err(refuse(RefusalKind::WindingAuditFailed, &detail));
    }
    let boundary = k.boundary().ok_or_else(|| {
        refuse(
            RefusalKind::WindingAuditFailed,
            "solid sweep boundary failed RZ-29 incidence audit",
        )
    })?;
    Ok(LeafSolid::from_boundary(k.digest(), boundary))
}

// ---------------------------------------------------------------------------
// Quintic Hermite trig & B-spline helpers for exact-bounded helicoids/curves
// ---------------------------------------------------------------------------

fn quintic_trig_span(th0: f64, h: f64) -> ([f64; 6], [f64; 6]) {
    let (s0, c0) = th0.sin_cos();
    let (s1, c1) = (th0 + h).sin_cos();
    let h2 = h * h;
    let inv5 = 1.0 / 5.0;
    let inv20 = 1.0 / 20.0;
    let cos_ctrl = [
        c0,
        c0 - h * inv5 * s0,
        c0 - 2.0 * h * inv5 * s0 - h2 * inv20 * c0,
        c1 + 2.0 * h * inv5 * s1 - h2 * inv20 * c1,
        c1 + h * inv5 * s1,
        c1,
    ];
    let sin_ctrl = [
        s0,
        s0 + h * inv5 * c0,
        s0 + 2.0 * h * inv5 * c0 - h2 * inv20 * s0,
        s1 - 2.0 * h * inv5 * c1 - h2 * inv20 * s1,
        s1 - h * inv5 * c1,
        s1,
    ];
    (cos_ctrl, sin_ctrl)
}

fn quintic_trig_unit_error(h: f64) -> f64 {
    h.abs().powi(6) / 46080.0
}

fn quintic_span_count(max_rad: f64, span_angle: f64, min_r: f64) -> (usize, f64) {
    let target_eta = TOL_REL_8 * min_r.max(f64::MIN_POSITIVE);
    let mut sub = if max_rad > 0.0 {
        let h_bound = (46080.0 * 0.5 * target_eta / max_rad).powf(1.0 / 6.0);
        ((span_angle.abs() / h_bound).ceil() as usize).clamp(2, 128)
    } else {
        2
    };
    let mut eta = max_rad * quintic_trig_unit_error(span_angle.abs() / (sub as f64));
    while eta > target_eta && sub < 256 {
        sub *= 2;
        eta = max_rad * quintic_trig_unit_error(span_angle.abs() / (sub as f64));
    }
    (sub, eta)
}

/// Chebyshev-Lobatto degree-5 nodes on `[0, 1]` and the `6x6` inverse Bernstein-5
/// Vandermonde matrix used to fit degree-`(5, 5)` Bezier patches.
pub(super) fn cheb5_nodes_and_inv() -> ([f64; 6], [[f64; 6]; 6]) {
    let cheb_nodes: [f64; 6] =
        std::array::from_fn(|k| 0.5 * (1.0 - ((k as f64) * std::f64::consts::PI / 5.0).cos()));
    let mut b5_mat = [[0.0_f64; 6]; 6];
    let mut inv_b5 = [[0.0_f64; 6]; 6];
    for i in 0..6 {
        let t = cheb_nodes[i];
        let om = 1.0 - t;
        for p in 0..6 {
            b5_mat[i][p] = binom(5, p) * t.powi(p as i32) * om.powi((5 - p) as i32);
        }
        inv_b5[i][i] = 1.0;
    }
    for col in 0..6 {
        let mut piv = col;
        for r in (col + 1)..6 {
            if b5_mat[r][col].abs() > b5_mat[piv][col].abs() {
                piv = r;
            }
        }
        b5_mat.swap(col, piv);
        inv_b5.swap(col, piv);
        let diag = b5_mat[col][col];
        for c in 0..6 {
            b5_mat[col][c] /= diag;
            inv_b5[col][c] /= diag;
        }
        for r in 0..6 {
            if r != col {
                let f = b5_mat[r][col];
                for c in 0..6 {
                    b5_mat[r][c] -= f * b5_mat[col][c];
                    inv_b5[r][c] -= f * inv_b5[col][c];
                }
            }
        }
    }
    (cheb_nodes, inv_b5)
}

fn spline_basis(knots: &[f64], deg: usize, n_ctrl: usize, u: f64) -> Vec<f64> {
    let mut n = vec![0.0_f64; n_ctrl];
    if n_ctrl == 0 || knots.len() != n_ctrl + deg + 1 {
        return n;
    }
    let u0 = knots[deg];
    let u1 = knots[n_ctrl];
    if u <= u0 {
        n[0] = 1.0;
        return n;
    }
    if u >= u1 {
        n[n_ctrl - 1] = 1.0;
        return n;
    }
    for i in 0..n_ctrl {
        if knots[i] <= u && u < knots[i + 1] {
            n[i] = 1.0;
        }
    }
    for d in 1..=deg {
        for i in 0..n_ctrl {
            let mut val = 0.0_f64;
            let dl = knots[i + d] - knots[i];
            if dl > 0.0 {
                val += ((u - knots[i]) / dl) * n[i];
            }
            if i + 1 < n_ctrl {
                let dr = knots[i + d + 1] - knots[i + 1];
                if dr > 0.0 {
                    val += ((knots[i + d + 1] - u) / dr) * n[i + 1];
                }
            }
            n[i] = val;
        }
    }
    n
}

fn eval_hom_curve(deg: usize, knots: &[f64], pts: &[P3], wts: &[f64], u: f64) -> Option<(P3, P3)> {
    let n = pts.len();
    if n < deg + 1 || knots.len() != n + deg + 1 || wts.len() != n {
        return None;
    }
    let b = spline_basis(knots, deg, n, u);
    let mut num = [0.0; 3];
    let mut den = 0.0;
    for i in 0..n {
        let wi = b[i] * wts[i];
        num = add(num, scale(pts[i], wi));
        den += wi;
    }
    if !(den.abs() > 0.0 && den.is_finite()) {
        return None;
    }
    let p = scale(num, 1.0 / den);
    // Finite-difference derivative along clamped domain for tangent estimation.
    let u0 = knots[deg];
    let u1 = knots[n];
    let du = TOL_REL_6 * (u1 - u0);
    let ua = (u - du).max(u0);
    let ub = (u + du).min(u1);
    let eval_at = |t: f64| -> Option<P3> {
        let bt = spline_basis(knots, deg, n, t);
        let mut s = [0.0; 3];
        let mut w = 0.0;
        for i in 0..n {
            let wi = bt[i] * wts[i];
            s = add(s, scale(pts[i], wi));
            w += wi;
        }
        (w.abs() > 0.0 && w.is_finite()).then(|| scale(s, 1.0 / w))
    };
    let pa = eval_at(ua)?;
    let pb = eval_at(ub)?;
    let denom = ub - ua;
    let tang = if denom > 0.0 {
        scale(sub(pb, pa), 1.0 / denom)
    } else {
        [0.0; 3]
    };
    Some((p, tang))
}

#[derive(Clone, Debug)]
pub(super) struct CurvePatch1D {
    pub(super) deg: usize,
    pub(super) knots: Vec<f64>,
    pub(super) pts: Vec<P3>,
    pub(super) wts: Vec<f64>,
    pub(super) u_samples: Vec<f64>,
}

impl CurvePatch1D {
    fn line(a: P3, b: P3) -> Self {
        Self {
            deg: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            pts: vec![a, b],
            wts: vec![1.0, 1.0],
            u_samples: vec![0.0, 1.0],
        }
    }

    fn circular_arc(
        center: P3,
        ax: P3,
        ay: P3,
        rx: f64,
        ry: f64,
        th_a: f64,
        th_b: f64,
        sub_segs: usize,
    ) -> Option<Self> {
        let delta = th_b - th_a;
        let w_mid = (0.5 * delta).cos();
        if !(w_mid > 0.1 && w_mid.is_finite()) {
            return None;
        }
        let th_m = 0.5 * (th_a + th_b);
        let pt_at = |th: f64, s: f64| -> P3 {
            let (si, co) = th.sin_cos();
            add(center, add(scale(ax, s * rx * co), scale(ay, s * ry * si)))
        };
        let p0 = pt_at(th_a, 1.0);
        let p1 = pt_at(th_m, 1.0 / w_mid);
        let p2 = pt_at(th_b, 1.0);
        let qs = sub_segs.max(1);
        let u_samples = (0..=qs)
            .map(|i| conic_arc_u(th_a + delta * (i as f64) / (qs as f64), th_a, th_b))
            .collect();
        Some(Self {
            deg: 2,
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            pts: vec![p0, p1, p2],
            wts: vec![1.0, w_mid, 1.0],
            u_samples,
        })
    }

    /// Fits a smooth sampled curve `(pts[i])` using cubic Hermite B-spline spans
    /// (`C^1` clamped cubic spans) until midpoint deviation `<= target_eta`.
    pub(super) fn fit_cubic_fixed_spans<F: Fn(f64) -> P3>(
        eval: F,
        t_start: f64,
        t_end: f64,
        n_spans: usize,
    ) -> (Self, f64) {
        let n_spans = n_spans.max(1);
        let mut knots = Vec::with_capacity(3 * n_spans + 5);
        knots.extend(std::iter::repeat_n(0.0_f64, 4));
        for s in 1..n_spans {
            let u = (s as f64) / (n_spans as f64);
            knots.extend(std::iter::repeat_n(u, 3));
        }
        knots.extend(std::iter::repeat_n(1.0_f64, 4));

        let dt = (t_end - t_start) / (n_spans as f64);
        let h_fd = TOL_REL_6 * dt.abs().max(f64::MIN_POSITIVE);
        let tang_at = |t: f64| -> P3 {
            let ta = (t - h_fd).max(t_start.min(t_end));
            let tb = (t + h_fd).min(t_start.max(t_end));
            let denom = tb - ta;
            if denom.abs() > 0.0 {
                scale(sub(eval(tb), eval(ta)), dt / denom)
            } else {
                [0.0; 3]
            }
        };
        let mut ctrl = Vec::with_capacity(3 * n_spans + 1);
        let mut u_samples = Vec::with_capacity(n_spans + 1);
        for s in 0..n_spans {
            let ts = t_start + (s as f64) * dt;
            let te = if s + 1 == n_spans {
                t_end
            } else {
                t_start + ((s + 1) as f64) * dt
            };
            let p0 = eval(ts);
            let p3 = eval(te);
            let d0 = tang_at(ts);
            let d1 = tang_at(te);
            let p1 = add(p0, scale(d0, 1.0 / 3.0));
            let p2 = sub(p3, scale(d1, 1.0 / 3.0));
            if s == 0 {
                ctrl.push(p0);
                u_samples.push(0.0);
            }
            ctrl.push(p1);
            ctrl.push(p2);
            ctrl.push(p3);
            u_samples.push(((s + 1) as f64) / (n_spans as f64));
        }
        let wts = vec![1.0; ctrl.len()];
        let mut max_err = 0.0_f64;
        for s in 0..n_spans {
            let tm = t_start + ((s as f64) + 0.5) * dt;
            let um = ((s as f64) + 0.5) / (n_spans as f64);
            let p_true = eval(tm);
            let p_fit = eval_hom_curve(3, &knots, &ctrl, &wts, um)
                .map(|(p, _)| p)
                .unwrap_or(p_true);
            max_err = max_err.max(norm(sub(p_fit, p_true)));
        }
        (
            Self {
                deg: 3,
                knots,
                pts: ctrl,
                wts,
                u_samples,
            },
            max_err,
        )
    }

    pub(super) fn fit_cubic_samples<F: Fn(f64) -> P3>(
        eval: F,
        t_start: f64,
        t_end: f64,
        min_r: f64,
        initial_spans: usize,
    ) -> (Self, f64) {
        let target_eta = TOL_REL_8 * min_r.max(f64::MIN_POSITIVE);
        let mut n_spans = initial_spans.max(2);
        let mut best_eta = f64::INFINITY;
        let mut best_patch = None;
        for _attempt in 0..8 {
            let (patch, max_err) = Self::fit_cubic_fixed_spans(&eval, t_start, t_end, n_spans);
            best_eta = max_err;
            best_patch = Some(patch);
            if max_err <= target_eta {
                break;
            }
            n_spans *= 2;
        }
        let patch = best_patch.unwrap_or_else(|| Self::line(eval(t_start), eval(t_end)));
        (patch, best_eta)
    }

    pub(super) fn eval_at_sample(&self, idx: usize) -> P3 {
        let u = self.u_samples[idx];
        eval_hom_curve(self.deg, &self.knots, &self.pts, &self.wts, u)
            .map(|(p, _)| p)
            .unwrap_or(self.pts[0])
    }

    pub(super) fn transformed<F: Fn(P3) -> P3>(&self, f: F) -> Self {
        Self {
            deg: self.deg,
            knots: self.knots.clone(),
            pts: self.pts.iter().map(|&p| f(p)).collect(),
            wts: self.wts.clone(),
            u_samples: self.u_samples.clone(),
        }
    }

    pub(super) fn reversed(&self) -> Self {
        Self {
            deg: self.deg,
            knots: self.knots.iter().rev().map(|&t| 1.0 - t).collect(),
            pts: self.pts.iter().copied().rev().collect(),
            wts: self.wts.iter().copied().rev().collect(),
            u_samples: self.u_samples.iter().rev().map(|&u| 1.0 - u).collect(),
        }
    }

    /// Splits a multi-span $C^0$ Hermite cubic curve into exact single-span
    /// Bezier segments (`knots = bezier_knots(deg)`), leaving already
    /// single-span curves (`line`, `circular_arc`, 1-span cubic) intact.
    pub(super) fn split_single_spans(&self) -> Vec<Self> {
        if self.pts.len() == self.deg + 1 || self.deg == 0 {
            return vec![self.clone()];
        }
        let n_spans = (self.pts.len() - 1) / self.deg;
        if n_spans <= 1 {
            return vec![self.clone()];
        }
        let k_bez = bezier_knots(self.deg);
        let mut out = Vec::with_capacity(n_spans);
        for s in 0..n_spans {
            let a = s * self.deg;
            let b = a + self.deg;
            out.push(Self {
                deg: self.deg,
                knots: k_bez.clone(),
                pts: self.pts[a..=b].to_vec(),
                wts: self.wts[a..=b].to_vec(),
                u_samples: vec![0.0, 1.0],
            });
        }
        out
    }

    pub(super) fn eval_at(&self, u: f64) -> Option<P3> {
        eval_hom_curve(self.deg, &self.knots, &self.pts, &self.wts, u).map(|(p, _)| p)
    }

    pub(super) fn eval_deriv_at(&self, u: f64) -> Option<P3> {
        eval_hom_curve(self.deg, &self.knots, &self.pts, &self.wts, u).map(|(_, d)| d)
    }
}

/// Sweeps a 1D rational curve along pure translation `delta` to form an exact
/// degree `(deg, 1)` `RationalNet`.
pub(super) fn translate_curve_net(curve: &CurvePatch1D, delta: P3) -> Option<RationalNet> {
    let cu = curve.pts.len();
    let mut points = Vec::with_capacity(2 * cu);
    let mut weights = Vec::with_capacity(2 * cu);
    for &p in &curve.pts {
        points.push(p);
    }
    for &p in &curve.pts {
        points.push(add(p, delta));
    }
    weights.extend_from_slice(&curve.wts);
    weights.extend_from_slice(&curve.wts);
    let mut loop_uv = Vec::with_capacity(2 * curve.u_samples.len());
    for &u in &curve.u_samples {
        loop_uv.push([u, 0.0]);
    }
    for &u in curve.u_samples.iter().rev() {
        loop_uv.push([u, 1.0]);
    }
    RationalNet::from_parts(
        curve.deg,
        1,
        curve.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        points,
        weights,
        loop_uv,
    )
}

/// Revolves a 1D rational curve around `(origin, axis_u)` by `[th_a, th_b]`
/// (`|th_b - th_a| <= pi/2`) to form an exact degree `(deg, 2)` `RationalNet`.
fn revolve_curve_net(
    curve: &CurvePatch1D,
    origin: P3,
    axis_u: P3,
    th_a: f64,
    th_b: f64,
    v_samples: &[f64],
) -> Option<RationalNet> {
    let delta = th_b - th_a;
    let w_v = (0.5 * delta).cos();
    if !(w_v > 0.1 && w_v.is_finite()) || v_samples.len() < 2 {
        return None;
    }
    let th_m = 0.5 * (th_a + th_b);
    let cu = curve.pts.len();
    let mut points = Vec::with_capacity(3 * cu);
    let mut weights = Vec::with_capacity(3 * cu);
    for j in 0..3 {
        let th = match j {
            0 => th_a,
            1 => th_m,
            _ => th_b,
        };
        let wj = if j == 1 { w_v } else { 1.0 };
        let r_scale = 1.0 / wj;
        for i in 0..cu {
            let d = sub(curve.pts[i], origin);
            let h = dot(d, axis_u);
            let axial = add(origin, scale(axis_u, h));
            let radial = sub(d, scale(axis_u, h));
            let rot_rad = rotate_dir(radial, axis_u, th);
            points.push(add(axial, scale(rot_rad, r_scale)));
            weights.push(curve.wts[i] * wj);
        }
    }
    let mut loop_uv = Vec::with_capacity(2 * curve.u_samples.len() + 2 * v_samples.len());
    for &u in &curve.u_samples {
        loop_uv.push([u, 0.0]);
    }
    for &v in &v_samples[1..v_samples.len() - 1] {
        loop_uv.push([1.0, v]);
    }
    for &u in curve.u_samples.iter().rev() {
        loop_uv.push([u, 1.0]);
    }
    for &v in v_samples[1..v_samples.len() - 1].iter().rev() {
        loop_uv.push([0.0, v]);
    }
    RationalNet::from_parts(
        curve.deg,
        2,
        curve.knots.clone(),
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        points,
        weights,
        loop_uv,
    )
}

/// Sweeps a 1D rational curve along a general axial shift `z_fn(theta)` + rotation
/// around `(origin, axis_u)` over `[th_a, th_b]` using `sub_spans` quintic Hermite spans.
fn var_screw_curve_net<F: Fn(f64) -> f64>(
    curve: &CurvePatch1D,
    origin: P3,
    axis_u: P3,
    z_fn: F,
    th_a: f64,
    th_b: f64,
    sub_spans: usize,
    cheb_nodes: &[f64; 6],
    inv_b5: &[[f64; 6]; 6],
) -> Option<RationalNet> {
    let cu = curve.pts.len();
    let cv = 5 * sub_spans + 1;
    let mut knots_v = Vec::with_capacity(cv + 6);
    knots_v.extend(std::iter::repeat_n(0.0_f64, 6));
    for s in 1..sub_spans {
        let t = (s as f64) / (sub_spans as f64);
        knots_v.extend(std::iter::repeat_n(t, 5));
    }
    knots_v.extend(std::iter::repeat_n(1.0_f64, 6));

    let h = (th_b - th_a) / (sub_spans as f64);
    let mut cos_rows = Vec::with_capacity(cv);
    let mut sin_rows = Vec::with_capacity(cv);
    let mut z_rows = Vec::with_capacity(cv);
    for s in 0..sub_spans {
        let th_s = th_a + (s as f64) * h;
        let (cc, sc) = quintic_trig_span(th_s, h);
        let z_cheb: [f64; 6] = std::array::from_fn(|i| z_fn(th_s + cheb_nodes[i] * h));
        let mut z_ctrl = [0.0_f64; 6];
        for p in 0..6 {
            let mut acc = 0.0;
            for i in 0..6 {
                acc += inv_b5[p][i] * z_cheb[i];
            }
            z_ctrl[p] = acc;
        }
        let start_m = usize::from(s > 0);
        for m_i in start_m..=5 {
            cos_rows.push(cc[m_i]);
            sin_rows.push(sc[m_i]);
            z_rows.push(z_ctrl[m_i]);
        }
    }
    let mut par_i = Vec::with_capacity(cu);
    let mut perp_i = Vec::with_capacity(cu);
    let mut perp_x_i = Vec::with_capacity(cu);
    for &cp in &curve.pts {
        let d = sub(cp, origin);
        let par = add(origin, scale(axis_u, dot(d, axis_u)));
        let perp = sub(d, scale(axis_u, dot(d, axis_u)));
        par_i.push(par);
        perp_i.push(perp);
        perp_x_i.push(cross(axis_u, perp));
    }
    let mut points = Vec::with_capacity(cu * cv);
    let mut weights = Vec::with_capacity(cu * cv);
    for j in 0..cv {
        let cj = cos_rows[j];
        let sj = sin_rows[j];
        let zj = z_rows[j];
        for i in 0..cu {
            let pt = add(
                par_i[i],
                add(
                    scale(axis_u, zj),
                    add(scale(perp_i[i], cj), scale(perp_x_i[i], sj)),
                ),
            );
            points.push(pt);
            weights.push(curve.wts[i]);
        }
    }
    let mut loop_uv = Vec::with_capacity(2 * curve.u_samples.len() + 2 * (sub_spans - 1));
    for &u in &curve.u_samples {
        loop_uv.push([u, 0.0]);
    }
    for s in 1..sub_spans {
        loop_uv.push([1.0, (s as f64) / (sub_spans as f64)]);
    }
    for &u in curve.u_samples.iter().rev() {
        loop_uv.push([u, 1.0]);
    }
    for s in (1..sub_spans).rev() {
        loop_uv.push([0.0, (s as f64) / (sub_spans as f64)]);
    }
    RationalNet::from_parts(
        curve.deg,
        5,
        curve.knots.clone(),
        knots_v,
        points,
        weights,
        loop_uv,
    )
}

/// Sweeps a 1D rational curve along a constant-lead helix `(origin, axis_u, lead)`
/// over `[th_a, th_b]` using `sub_spans` quintic Hermite trig spans.
fn screw_curve_net(
    curve: &CurvePatch1D,
    origin: P3,
    axis_u: P3,
    lead: f64,
    th_a: f64,
    th_b: f64,
    sub_spans: usize,
) -> Option<RationalNet> {
    let (cheb_nodes, inv_b5) = cheb5_nodes_and_inv();
    var_screw_curve_net(
        curve,
        origin,
        axis_u,
        |th| lead * th,
        th_a,
        th_b,
        sub_spans,
        &cheb_nodes,
        &inv_b5,
    )
}

/// Emits a planar closed boundary face with an exact degree-`(1, 1)` bounding
/// `RationalNet` (`loop_uv` normalized to `[0, 1]^2`) so no spline-edged planar
/// cap lacks a carried surface net.
pub(super) fn emit_planar_spline_face(
    k: &mut AuthoredK,
    verts: &[usize],
    pts: &[P3],
    geoms: &[EdgeGeom],
) -> Result<(), Cause> {
    if verts.len() < 3 || pts.len() != verts.len() || geoms.len() != verts.len() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "planar face requires >= 3 vertices matching edge geoms",
        ));
    }
    if verts.len() == 3 {
        let p0 = pts[0];
        let p1 = pts[1];
        let p2 = pts[2];
        if let Some(net) = RationalNet::from_parts_with_pole(
            1,
            1,
            bezier_knots(1),
            bezier_knots(1),
            vec![p0, p0, p2, p1],
            vec![1.0; 4],
            vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            0,
            [1.0, 0.0],
        ) {
            k.face_with_net(verts, geoms, Some(net));
            return Ok(());
        }
    }
    let mut n = [0.0_f64; 3];
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let n_unit = match unit(n) {
        Some(v) => v,
        None => return Ok(()),
    };
    let (eu, ev) = orthonormal_basis(n_unit)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "planar spline cap basis"))?;
    let p_ref = pts[0];
    let mut u_min = f64::INFINITY;
    let mut u_max = f64::NEG_INFINITY;
    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    let mut uv_raw = Vec::with_capacity(pts.len());
    for &p in pts {
        let d = sub(p, p_ref);
        let u = dot(d, eu);
        let v = dot(d, ev);
        u_min = u_min.min(u);
        u_max = u_max.max(u);
        v_min = v_min.min(v);
        v_max = v_max.max(v);
        uv_raw.push((u, v));
    }
    let du = u_max - u_min;
    let dv = v_max - v_min;
    let scale_ref = 1.0 + norm(p_ref);
    if du <= TOL_REL_12 * scale_ref || dv <= TOL_REL_12 * scale_ref {
        return Ok(());
    }
    let p_at = |u: f64, v: f64| -> P3 { add(p_ref, add(scale(eu, u), scale(ev, v))) };
    let net_pts = vec![
        p_at(u_min, v_min),
        p_at(u_max, v_min),
        p_at(u_min, v_max),
        p_at(u_max, v_max),
    ];
    let luv: Vec<[f64; 2]> = uv_raw
        .into_iter()
        .map(|(u, v)| {
            [
                ((u - u_min) / du).clamp(0.0, 1.0),
                ((v - v_min) / dv).clamp(0.0, 1.0),
            ]
        })
        .collect();
    let net = RationalNet::from_parts(
        1,
        1,
        bezier_knots(1),
        bezier_knots(1),
        net_pts,
        vec![1.0; 4],
        luv,
    )
    .ok_or_else(|| refuse(RefusalKind::Conditioning, "planar spline face net"))?;
    k.face_with_net(verts, geoms, Some(net));
    Ok(())
}

/// Closes one open end of a rational-curve tube using carried pole-fan sectors
/// (`RationalNet::from_parts_with_pole`) so no face carries an uncarried spline.
fn emit_carried_ring_cap<F>(
    k: &mut AuthoredK,
    curves: &[CurvePatch1D],
    ring_vids: &[usize],
    xf: F,
    reverse_boundary: bool,
) -> Result<(), Cause>
where
    F: Fn(P3) -> P3,
{
    emit_carried_ring_cap_tagged(k, curves, ring_vids, xf, reverse_boundary, false)
}

fn emit_carried_ring_cap_tagged<F>(
    k: &mut AuthoredK,
    curves: &[CurvePatch1D],
    ring_vids: &[usize],
    xf: F,
    reverse_boundary: bool,
    force_spline: bool,
) -> Result<(), Cause>
where
    F: Fn(P3) -> P3,
{
    let total_u = ring_vids.len();
    if total_u < 3 || curves.is_empty() {
        return Err(refuse(RefusalKind::ProfileCollapse, "empty ring cap"));
    }
    let mut sum = [0.0_f64; 3];
    let mut count = 0usize;
    for curve in curves {
        let nu = curve.u_samples.len() - 1;
        for s in 0..nu {
            let p = xf(curve.eval_at_sample(s));
            sum[0] += p[0];
            sum[1] += p[1];
            sum[2] += p[2];
            count += 1;
        }
    }
    let inv = 1.0 / (count.max(1) as f64);
    let ctr = [sum[0] * inv, sum[1] * inv, sum[2] * inv];
    let v_ctr = k.vertex(ctr);
    let mut u_off = 0usize;
    for raw_curve in curves {
        for curve in raw_curve.split_single_spans() {
            let nu = curve.u_samples.len() - 1;
            let cu = curve.pts.len();
            let mut pts = Vec::with_capacity(2 * cu);
            let mut wts = Vec::with_capacity(2 * cu);
            pts.extend(std::iter::repeat_n(ctr, cu));
            wts.extend(std::iter::repeat_n(1.0_f64, cu));
            for &cp in &curve.pts {
                pts.push(xf(cp));
            }
            wts.extend_from_slice(&curve.wts);

            let curve_g = if force_spline || curve.deg >= 2 {
                EdgeGeom::Spline
            } else {
                EdgeGeom::Line
            };
            let mut verts = Vec::with_capacity(nu + 2);
            let mut geoms = Vec::with_capacity(nu + 2);
            let mut loop_uv = Vec::with_capacity(nu + 2);
            verts.push(v_ctr);
            geoms.push(EdgeGeom::Line);
            if reverse_boundary {
                loop_uv.push([0.0, 0.0]);
                for s in (0..=nu).rev() {
                    verts.push(ring_vids[(u_off + s) % total_u]);
                    geoms.push(if s > 0 { curve_g } else { EdgeGeom::Line });
                    loop_uv.push([curve.u_samples[s], 1.0]);
                }
                let net = RationalNet::from_parts_with_pole(
                    curve.deg,
                    1,
                    curve.knots.clone(),
                    vec![0.0, 0.0, 1.0, 1.0],
                    pts,
                    wts,
                    loop_uv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ring cap pole net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                loop_uv.push([1.0, 0.0]);
                for s in 0..=nu {
                    verts.push(ring_vids[(u_off + s) % total_u]);
                    geoms.push(if s < nu { curve_g } else { EdgeGeom::Line });
                    loop_uv.push([curve.u_samples[s], 1.0]);
                }
                let net = RationalNet::from_parts_with_pole(
                    curve.deg,
                    1,
                    curve.knots.clone(),
                    vec![0.0, 0.0, 1.0, 1.0],
                    pts,
                    wts,
                    loop_uv,
                    0,
                    [0.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ring cap pole net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
            u_off += nu;
        }
    }
    Ok(())
}

/// Emits single-span Bezier wall faces by translating every Bézier span of
/// `curve` from `r0` to `r1` along `delta`. Returns total vertex-step count `nu`.
#[allow(clippy::too_many_arguments)]
fn emit_translated_curve_strips(
    k: &mut AuthoredK,
    curve: &CurvePatch1D,
    r0: &[usize],
    r1: &[usize],
    u_off: usize,
    total_u: usize,
    delta: P3,
    reverse_u: bool,
    err_tag: &'static str,
) -> Result<usize, Cause> {
    let mut cur_off = u_off;
    for sub in curve.split_single_spans() {
        let nu = sub.u_samples.len() - 1;
        let net = translate_curve_net(&sub, delta)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, err_tag))?;
        let curve_g = match sub.deg {
            1 => EdgeGeom::Line,
            _ => EdgeGeom::Spline,
        };
        let mut verts = Vec::with_capacity(2 * (nu + 1));
        let mut geoms = Vec::with_capacity(2 * (nu + 1));
        if !reverse_u {
            for s in 0..=nu {
                verts.push(r0[(cur_off + s) % total_u]);
                geoms.push(if s < nu { curve_g } else { EdgeGeom::Line });
            }
            for s in (0..=nu).rev() {
                verts.push(r1[(cur_off + s) % total_u]);
                geoms.push(if s > 0 { curve_g } else { EdgeGeom::Line });
            }
        } else {
            for s in (0..=nu).rev() {
                verts.push(r0[(cur_off + s) % total_u]);
                geoms.push(if s > 0 { curve_g } else { EdgeGeom::Line });
            }
            for s in 0..=nu {
                verts.push(r1[(cur_off + s) % total_u]);
                geoms.push(if s < nu { curve_g } else { EdgeGeom::Line });
            }
        }
        k.face_with_net(&verts, &geoms, Some(net));
        cur_off += nu;
    }
    Ok(cur_off - u_off)
}

/// Emits single-span Bezier wall faces by rotating or helically sweeping every
/// Bézier span of `curve` across stations `s0..=s1`.
#[allow(clippy::too_many_arguments)]
fn emit_rot_or_screw_curve_strips(
    k: &mut AuthoredK,
    curve: &CurvePatch1D,
    rings: &[Vec<usize>],
    s0: usize,
    s1: usize,
    u_off: usize,
    total_u: usize,
    origin: P3,
    axis_u: P3,
    lead: f64,
    th_a: f64,
    th_b: f64,
    is_helical: bool,
    err_tag: &'static str,
) -> Result<usize, Cause> {
    let mut cur_off = u_off;
    let n_st = s1 - s0;
    let dth_st = (th_b - th_a) / (n_st as f64);
    for sub in curve.split_single_spans() {
        let nu = sub.u_samples.len() - 1;
        let curve_g = match sub.deg {
            1 => EdgeGeom::Line,
            _ => EdgeGeom::Spline,
        };
        if is_helical {
            for st_rel in 0..n_st {
                let th0 = th_a + (st_rel as f64) * dth_st;
                let th1 = if st_rel + 1 == n_st {
                    th_b
                } else {
                    th_a + ((st_rel + 1) as f64) * dth_st
                };
                let sub_st = sub.transformed(|p| screw_point(p, origin, axis_u, lead, th0));
                let net = screw_curve_net(&sub_st, origin, axis_u, lead, 0.0, th1 - th0, 1)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, err_tag))?;
                let st_lo = s0 + st_rel;
                let st_hi = st_lo + 1;
                let mut verts = Vec::with_capacity(2 * (nu + 1));
                let mut geoms = Vec::with_capacity(2 * (nu + 1));
                for s in 0..=nu {
                    verts.push(rings[st_lo][(cur_off + s) % total_u]);
                    geoms.push(if s < nu { curve_g } else { EdgeGeom::Spline });
                }
                for s in (0..=nu).rev() {
                    verts.push(rings[st_hi][(cur_off + s) % total_u]);
                    geoms.push(if s > 0 { curve_g } else { EdgeGeom::Spline });
                }
                k.face_with_net(&verts, &geoms, Some(net));
            }
        } else {
            let pole_u0 = rings[s0][cur_off] == rings[s1][cur_off];
            let end_col = (cur_off + nu) % total_u;
            let pole_u1 = rings[s0][end_col] == rings[s1][end_col];
            if pole_u0 && pole_u1 {
                cur_off += nu;
                continue;
            }
            let net_raw = revolve_curve_net(&sub, origin, axis_u, th_a, th_b, &[0.0, 1.0])
                .ok_or_else(|| refuse(RefusalKind::Conditioning, err_tag))?;
            if pole_u0 {
                let mut verts = Vec::with_capacity(2 * nu + (s1 - s0));
                let mut geoms = Vec::with_capacity(2 * nu + (s1 - s0));
                let mut luv = Vec::with_capacity(2 * nu + (s1 - s0));
                verts.push(rings[s0][cur_off]);
                geoms.push(curve_g);
                luv.push([0.0, 1.0]);
                for s in 1..=nu {
                    verts.push(rings[s0][(cur_off + s) % total_u]);
                    geoms.push(if s < nu { curve_g } else { EdgeGeom::Spline });
                    luv.push([sub.u_samples[s], 0.0]);
                }
                for st in (s0 + 1)..s1 {
                    verts.push(rings[st][end_col]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([1.0, (st - s0) as f64 / (s1 - s0) as f64]);
                }
                for s in (1..=nu).rev() {
                    verts.push(rings[s1][(cur_off + s) % total_u]);
                    geoms.push(curve_g);
                    luv.push([sub.u_samples[s], 1.0]);
                }
                let (deg_u, deg_v) = net_raw.degrees();
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    deg_v,
                    net_raw.knots_u().to_vec(),
                    net_raw.knots_v().to_vec(),
                    net_raw.points().to_vec(),
                    net_raw.weights().to_vec(),
                    luv,
                    0,
                    [0.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, err_tag))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else if pole_u1 {
                let mut verts = Vec::with_capacity(2 * nu + (s1 - s0));
                let mut geoms = Vec::with_capacity(2 * nu + (s1 - s0));
                let mut luv = Vec::with_capacity(2 * nu + (s1 - s0));
                for s in 0..=nu {
                    verts.push(rings[s0][(cur_off + s) % total_u]);
                    geoms.push(curve_g);
                    luv.push([sub.u_samples[s], 0.0]);
                }
                let pole_at = nu;
                for s in (0..nu).rev() {
                    verts.push(rings[s1][(cur_off + s) % total_u]);
                    geoms.push(if s > 0 { curve_g } else { EdgeGeom::Spline });
                    luv.push([sub.u_samples[s], 1.0]);
                }
                for st in ((s0 + 1)..s1).rev() {
                    verts.push(rings[st][cur_off]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([0.0, (st - s0) as f64 / (s1 - s0) as f64]);
                }
                let (deg_u, deg_v) = net_raw.degrees();
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    deg_v,
                    net_raw.knots_u().to_vec(),
                    net_raw.knots_v().to_vec(),
                    net_raw.points().to_vec(),
                    net_raw.weights().to_vec(),
                    luv,
                    pole_at,
                    [1.0, 1.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, err_tag))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                let mut verts = Vec::with_capacity(2 * (nu + 1) + 2 * (n_st - 1));
                let mut geoms = Vec::with_capacity(2 * (nu + 1) + 2 * (n_st - 1));
                for s in 0..=nu {
                    verts.push(rings[s0][(cur_off + s) % total_u]);
                    geoms.push(if s < nu { curve_g } else { EdgeGeom::Spline });
                }
                for st in (s0 + 1)..s1 {
                    verts.push(rings[st][(cur_off + nu) % total_u]);
                    geoms.push(EdgeGeom::Spline);
                }
                for s in (0..=nu).rev() {
                    verts.push(rings[s1][(cur_off + s) % total_u]);
                    geoms.push(if s > 0 { curve_g } else { EdgeGeom::Spline });
                }
                for st in ((s0 + 1)..s1).rev() {
                    verts.push(rings[st][cur_off]);
                    geoms.push(EdgeGeom::Spline);
                }
                k.face_with_net(&verts, &geoms, Some(net_raw));
            }
        }
        cur_off += nu;
    }
    Ok(cur_off - u_off)
}

// ---------------------------------------------------------------------------
// Stereographic exact degree-(4,2) rational sphere patch (for RoundedBox & Spindle)
// ---------------------------------------------------------------------------

fn binom(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let mut num = 1.0_f64;
    let mut den = 1.0_f64;
    for i in 0..k {
        num *= (n - i) as f64;
        den *= (i + 1) as f64;
    }
    num / den
}

fn bernstein_mul_2d(
    a: &[[f64; 2]; 3], // 3 in u (deg 2) x 2 in v (deg 1) -> indexed a[v][u]
    b: &[[f64; 2]; 3],
) -> [[f64; 3]; 5] {
    let mut out = [[0.0_f64; 3]; 5]; // [u in 0..=4][v in 0..=2]
    for i1 in 0..=2 {
        for i2 in 0..=2 {
            let k = i1 + i2;
            let cu = (binom(2, i1) * binom(2, i2)) / binom(4, k);
            for j1 in 0..=1 {
                for j2 in 0..=1 {
                    let l = j1 + j2;
                    let cv = (binom(1, j1) * binom(1, j2)) / binom(2, l);
                    out[k][l] += cu * cv * a[i1][j1] * b[i2][j2];
                }
            }
        }
    }
    out
}

fn quad_arc_2d(a: (f64, f64), b: (f64, f64), m: (f64, f64)) -> ((f64, f64), f64) {
    let cross_v = (b.0 - a.0) * (m.1 - a.1) - (b.1 - a.1) * (m.0 - a.0);
    let scale2 = (a.0.abs() + a.1.abs() + b.0.abs() + b.1.abs()).max(f64::MIN_POSITIVE);
    if cross_v.abs() < TOL_REL_13 * scale2 * scale2 {
        return ((0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)), 1.0);
    }
    let d = 2.0 * (a.0 * (m.1 - b.1) + m.0 * (b.1 - a.1) + b.0 * (a.1 - m.1));
    if d.abs() <= f64::MIN_POSITIVE {
        return ((0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)), 1.0);
    }
    let a2 = a.0 * a.0 + a.1 * a.1;
    let m2 = m.0 * m.0 + m.1 * m.1;
    let b2 = b.0 * b.0 + b.1 * b.1;
    let cx = (a2 * (m.1 - b.1) + m2 * (b.1 - a.1) + b2 * (a.1 - m.1)) / d;
    let cy = (a2 * (b.0 - m.0) + m2 * (a.0 - b.0) + b2 * (m.0 - a.0)) / d;
    let va = (a.0 - cx, a.1 - cy);
    let vb = (b.0 - cx, b.1 - cy);
    let vm = (m.0 - cx, m.1 - cy);
    let la = va.0.hypot(va.1);
    let lb = vb.0.hypot(vb.1);
    let cos_t = ((va.0 * vb.0 + va.1 * vb.1) / (la * lb)).clamp(-1.0, 1.0);
    let mut half = 0.5 * cos_t.acos();
    if vm.0 * (va.0 + vb.0) + vm.1 * (va.1 + vb.1) < 0.0 {
        half = std::f64::consts::PI - half;
    }
    let w = half.cos();
    if w.abs() <= TOL_REL_3 {
        return ((0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1)), 1.0);
    }
    let mid_ab = (0.5 * (a.0 + b.0), 0.5 * (a.1 + b.1));
    let ctrl = (
        cx + (mid_ab.0 - cx) / (w * w),
        cy + (mid_ab.1 - cy) / (w * w),
    );
    (ctrl, w)
}

/// Exact degree-`(4, 2)` rational patch on sphere `(center, radius)` constructed
/// by stereographic projection from `-proj_from_dir`, with `v = 0` at `v0_dir`
/// and `v = 1` along the circular arc from `n0` to `n1`.
struct StereoLunePatch {
    points: Vec<P3>,
    weights: Vec<f64>,
    e1: P3,
    e2: P3,
    p_ax: P3,
    q0: (f64, f64),
    qc: (f64, f64),
    q1: (f64, f64),
    w_arc: f64,
}

impl StereoLunePatch {
    fn eval_bern4x2(&self, u: f64, v: f64) -> P3 {
        let bu = [
            (1.0 - u).powi(4),
            4.0 * u * (1.0 - u).powi(3),
            6.0 * u * u * (1.0 - u) * (1.0 - u),
            4.0 * u.powi(3) * (1.0 - u),
            u.powi(4),
        ];
        let bv = [(1.0 - v) * (1.0 - v), 2.0 * v * (1.0 - v), v * v];
        let mut num = [0.0; 3];
        let mut den = 0.0;
        for l in 0..=2 {
            for k in 0..=4 {
                let idx = l * 5 + k;
                let w = bu[k] * bv[l] * self.weights[idx];
                num = add(num, scale(self.points[idx], w));
                den += w;
            }
        }
        scale(num, 1.0 / den)
    }

    fn eval_arc_dir(&self, u: f64) -> P3 {
        let om = 1.0 - u;
        let b0 = om * om;
        let b1 = 2.0 * u * om * self.w_arc;
        let b2 = u * u;
        let denom = b0 + b1 + b2;
        let qx = (b0 * self.q0.0 + b1 * self.qc.0 + b2 * self.q1.0) / denom;
        let qy = (b0 * self.q0.1 + b1 * self.qc.1 + b2 * self.q1.1) / denom;
        let qn2 = qx * qx + qy * qy;
        let hw = 1.0 + qn2;
        let lx = 2.0 * qx / hw;
        let ly = 2.0 * qy / hw;
        let lz = (1.0 - qn2) / hw;
        add(
            scale(self.e1, lx),
            add(scale(self.e2, ly), scale(self.p_ax, lz)),
        )
    }
}

fn build_stereo_lune_patch(
    center: P3,
    radius: f64,
    proj_anti_dir: P3,
    v0_dir: P3,
    n0: P3,
    n1: P3,
    arc_mid_dir: Option<P3>,
) -> Option<StereoLunePatch> {
    let p_ax = unit(proj_anti_dir)?;
    let (e1, e2) = orthonormal_basis(p_ax)?;
    let to_stereo = |n: P3| -> Option<(f64, f64)> {
        let lx = dot(n, e1);
        let ly = dot(n, e2);
        let lz = dot(n, p_ax);
        let denom = 1.0 + lz;
        (denom > TOL_REL_6).then(|| (lx / denom, ly / denom))
    };
    let m_dir = match arc_mid_dir {
        Some(m) => unit(m)?,
        None => unit(add(n0, n1))?,
    };
    let qs = to_stereo(v0_dir)?;
    let q0 = to_stereo(n0)?;
    let q1 = to_stereo(n1)?;
    let qm = to_stereo(m_dir)?;
    let (qc, w_arc) = quad_arc_2d(q0, q1, qm);

    // 2D homogeneous grid X[i][j], Y[i][j], W[i][j] (i in 0..=2, j in 0..=1).
    let x_grid: [[f64; 2]; 3] = [[qs.0, q0.0], [qs.0 * w_arc, qc.0 * w_arc], [qs.0, q1.0]];
    let y_grid: [[f64; 2]; 3] = [[qs.1, q0.1], [qs.1 * w_arc, qc.1 * w_arc], [qs.1, q1.1]];
    let w_grid: [[f64; 2]; 3] = [[1.0, 1.0], [w_arc, w_arc], [1.0, 1.0]];

    let x2 = bernstein_mul_2d(&x_grid, &x_grid);
    let y2 = bernstein_mul_2d(&y_grid, &y_grid);
    let w2 = bernstein_mul_2d(&w_grid, &w_grid);
    let xw = bernstein_mul_2d(&x_grid, &w_grid);
    let yw = bernstein_mul_2d(&y_grid, &w_grid);

    let mut points = Vec::with_capacity(15);
    let mut weights = Vec::with_capacity(15);
    for l in 0..=2 {
        for k in 0..=4 {
            let hw = w2[k][l] + x2[k][l] + y2[k][l];
            if !(hw > 0.0 && hw.is_finite()) {
                return None;
            }
            let hx = 2.0 * xw[k][l];
            let hy = 2.0 * yw[k][l];
            let hz = w2[k][l] - x2[k][l] - y2[k][l];
            let nx = hx / hw;
            let ny = hy / hw;
            let nz = hz / hw;
            let world_dir = add(scale(e1, nx), add(scale(e2, ny), scale(p_ax, nz)));
            points.push(add(center, scale(world_dir, radius)));
            weights.push(hw);
        }
    }
    Some(StereoLunePatch {
        points,
        weights,
        e1,
        e2,
        p_ax,
        q0,
        qc,
        q1,
        w_arc,
    })
}

/// Exact degree-`(4, 2)` rational patch on sphere `(center, radius)` spanning
/// from the pole `pole_dir` to the great-circle arc `(n0 -> n1)` (with unit
/// midpoint `m01`), with `pole` at `v = 0` and arc at `v = 1`.
pub(super) fn exact_spherical_sector_net(
    center: P3,
    radius: f64,
    pole_dir: P3,
    n0: P3,
    n1: P3,
    u_params: &[f64],
) -> Option<RationalNet> {
    let patch = build_stereo_lune_patch(center, radius, pole_dir, pole_dir, n0, n1, None)?;

    // Map uniform great-circle angle fractions `u_params` (`t = 0..1` along `n0 -> n1`)
    // to exact parameter values `u` on the stereographic quadratic Bezier arc so every
    // `loop_uv` vertex evaluates to the exact shared cylinder-fillet vertex coordinate.
    let ang = dot(n0, n1).clamp(-1.0, 1.0).acos();
    let rot_ax = unit(cross(n0, n1));
    let n_ortho = rot_ax.map(|ax| cross(ax, n0));
    let stereo_angle = |u: f64| -> f64 {
        let n_u = patch.eval_arc_dir(u);
        let no = n_ortho.unwrap_or([0.0; 3]);
        dot(n_u, no).atan2(dot(n_u, n0)).max(0.0)
    };

    let mut u_exact = Vec::with_capacity(u_params.len());
    for (idx, &t) in u_params.iter().enumerate() {
        if idx == 0 {
            u_exact.push(0.0);
        } else if idx + 1 == u_params.len() {
            u_exact.push(1.0);
        } else if n_ortho.is_some() && ang > TOL_REL_12 {
            let target_ang = t * ang;
            let mut lo = 0.0_f64;
            let mut hi = 1.0_f64;
            for _ in 0..56 {
                let mid = 0.5 * (lo + hi);
                if stereo_angle(mid) < target_ang {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            u_exact.push(0.5 * (lo + hi));
        } else {
            u_exact.push(t);
        }
    }

    let mut loop_uv = Vec::with_capacity(u_exact.len() + 1);
    loop_uv.push([0.0, 0.0]);
    for &u in u_exact.iter().rev() {
        loop_uv.push([u, 1.0]);
    }
    RationalNet::from_parts_with_pole(
        4,
        2,
        bezier_knots(4),
        bezier_knots(2),
        patch.points,
        patch.weights,
        loop_uv,
        0,
        [1.0, 0.0],
    )
}

// ---------------------------------------------------------------------------
// Sphere Sweeps: Capsule (Translation), Regular/Spindle Torus (Rotation),
// and Tight/Loose Canal (Helical)
// ---------------------------------------------------------------------------

pub(super) fn build_capsule_authored(c0: P3, c1: P3, radius: f64) -> Result<LeafSolid, Cause> {
    let d = sub(c1, c0);
    let len = norm(d);
    if !(len > 0.0 && radius > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "degenerate capsule parameters",
        ));
    }
    let ax_z = scale(d, 1.0 / len);
    let (ax_x, ax_y) = orthonormal_basis(ax_z)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "capsule axis singular"))?;

    let qs = 8usize;
    let ring_n = 4 * qs;
    let quarter = std::f64::consts::FRAC_PI_2;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();

    let mut k = AuthoredK::default();
    let ring_pts = |k: &mut AuthoredK, c: P3, r: f64| -> Vec<usize> {
        (0..ring_n)
            .map(|i| {
                let th = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let (s, co) = th.sin_cos();
                k.vertex(add(c, add(scale(ax_x, r * co), scale(ax_y, r * s))))
            })
            .collect()
    };

    let n_lat = 4usize;
    // South pole (ingress) -> equator at c0 -> equator at c1 -> north pole (egress).
    let s_pole = k.vertex(sub(c0, scale(ax_z, radius)));
    let n_pole = k.vertex(add(c1, scale(ax_z, radius)));

    let mut ing_rings = Vec::with_capacity(n_lat);
    for l in 1..n_lat {
        let phi = -quarter + quarter * (l as f64) / (n_lat as f64);
        let (sp, cp) = phi.sin_cos();
        ing_rings.push(ring_pts(
            &mut k,
            add(c0, scale(ax_z, radius * sp)),
            radius * cp,
        ));
    }
    let eq0 = ring_pts(&mut k, c0, radius);
    let eq1 = ring_pts(&mut k, c1, radius);
    let mut egr_rings = Vec::with_capacity(n_lat);
    for l in 1..n_lat {
        let phi = quarter * (l as f64) / (n_lat as f64);
        let (sp, cp) = phi.sin_cos();
        egr_rings.push(ring_pts(
            &mut k,
            add(c1, scale(ax_z, radius * sp)),
            radius * cp,
        ));
    }

    let make_sphere_band =
        |c_center: P3, phi_a: f64, phi_b: f64, q: usize, pole_bot: bool| -> Option<RationalNet> {
            let th_a = (q as f64) * quarter;
            let th_m = th_a + 0.5 * quarter;
            let th_b = th_a + quarter;
            let w_u = (0.5 * quarter).cos();
            let w_v = (0.5 * (phi_b - phi_a)).cos();
            let phi_m = 0.5 * (phi_a + phi_b);
            let mut pts = Vec::with_capacity(9);
            let mut wts = Vec::with_capacity(9);
            for (j, &(phi, wv)) in [(phi_a, 1.0), (phi_m, w_v), (phi_b, 1.0)]
                .iter()
                .enumerate()
            {
                let (sp, cp) = phi.sin_cos();
                let rad = radius * cp / wv;
                let z = radius * sp / wv;
                let z_pt = add(c_center, scale(ax_z, z));
                for (i, &(th, wu)) in [(th_a, 1.0), (th_m, w_u), (th_b, 1.0)].iter().enumerate() {
                    let (st, ct) = th.sin_cos();
                    let r_eff = rad / wu;
                    pts.push(add(
                        z_pt,
                        add(scale(ax_x, r_eff * ct), scale(ax_y, r_eff * st)),
                    ));
                    wts.push(wu * wv);
                    let _ = (i, j);
                }
            }
            if pole_bot {
                let mut luv = Vec::with_capacity(qs + 2);
                luv.push([0.0, 0.0]);
                for &u in u_params.iter().rev() {
                    luv.push([u, 1.0]);
                }
                RationalNet::from_parts_with_pole(
                    2,
                    2,
                    bezier_knots(2),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [1.0, 0.0],
                )
            } else {
                let mut luv = Vec::with_capacity(qs + 2);
                luv.push([1.0, 1.0]);
                for &u in &u_params {
                    luv.push([u, 0.0]);
                }
                RationalNet::from_parts_with_pole(
                    2,
                    2,
                    bezier_knots(2),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [0.0, 1.0],
                )
            }
        };

    // Cylinder walls (4 quarter faces).
    for q in 0..4 {
        let th_a = (q as f64) * quarter;
        let net = conic_ruled_arc_net(
            c0,
            radius,
            radius,
            c1,
            radius,
            radius,
            ax_x,
            ax_y,
            th_a,
            th_a + quarter,
            &u_params,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "capsule cylinder net rejected"))?;
        let mut verts = Vec::with_capacity(2 * (qs + 1));
        let mut geoms = Vec::with_capacity(2 * (qs + 1));
        for s in 0..=qs {
            verts.push(eq0[(q * qs + s) % ring_n]);
            geoms.push(if s == qs {
                EdgeGeom::Line
            } else {
                EdgeGeom::Conic
            });
        }
        for s in (0..=qs).rev() {
            verts.push(eq1[(q * qs + s) % ring_n]);
            geoms.push(if s == 0 {
                EdgeGeom::Line
            } else {
                EdgeGeom::Conic
            });
        }
        k.face_with_net(&verts, &geoms, Some(net));
    }

    // Ingress hemisphere (4 quarter faces, each carrying full [-pi/2, 0] latitude).
    for q in 0..4 {
        let net = make_sphere_band(c0, -quarter, 0.0, q, true)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "capsule ingress net rejected"))?;
        let mut verts = Vec::new();
        let mut geoms = Vec::new();
        verts.push(s_pole);
        geoms.push(EdgeGeom::Conic);
        for l in 0..ing_rings.len() {
            verts.push(ing_rings[l][q * qs]);
            geoms.push(EdgeGeom::Conic);
        }
        for s in 0..=qs {
            verts.push(eq0[(q * qs + s) % ring_n]);
            geoms.push(EdgeGeom::Conic);
        }
        for l in (0..ing_rings.len()).rev() {
            verts.push(ing_rings[l][((q + 1) * qs) % ring_n]);
            geoms.push(EdgeGeom::Conic);
        }
        let mut luv = Vec::with_capacity(verts.len());
        luv.push([1.0, 0.0]);
        for l in 1..=ing_rings.len() {
            luv.push([
                0.0,
                conic_arc_u(
                    (l as f64) * quarter / (n_lat as f64) - quarter,
                    -quarter,
                    0.0,
                ),
            ]);
        }
        for &u in &u_params {
            luv.push([u, 1.0]);
        }
        for l in (1..=ing_rings.len()).rev() {
            luv.push([
                1.0,
                conic_arc_u(
                    (l as f64) * quarter / (n_lat as f64) - quarter,
                    -quarter,
                    0.0,
                ),
            ]);
        }
        let net_full = RationalNet::from_parts_with_pole(
            2,
            2,
            bezier_knots(2),
            bezier_knots(2),
            net.points().to_vec(),
            net.weights().to_vec(),
            luv,
            0,
            [0.0, 0.0],
        )
        .ok_or_else(|| {
            refuse(
                RefusalKind::Conditioning,
                "capsule ingress loop net rejected",
            )
        })?;
        k.face_with_net(&verts, &geoms, Some(net_full));
    }

    // Egress hemisphere (4 quarter faces, [0, pi/2]).
    for q in 0..4 {
        let net = make_sphere_band(c1, 0.0, quarter, q, false)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "capsule egress net rejected"))?;
        let mut verts = Vec::new();
        let mut geoms = Vec::new();
        for s in 0..=qs {
            verts.push(eq1[(q * qs + s) % ring_n]);
            geoms.push(EdgeGeom::Conic);
        }
        for l in 0..egr_rings.len() {
            verts.push(egr_rings[l][((q + 1) * qs) % ring_n]);
            geoms.push(EdgeGeom::Conic);
        }
        verts.push(n_pole);
        geoms.push(EdgeGeom::Conic);
        for l in (0..egr_rings.len()).rev() {
            verts.push(egr_rings[l][q * qs]);
            geoms.push(EdgeGeom::Conic);
        }
        let mut luv = Vec::with_capacity(verts.len());
        for &u in &u_params {
            luv.push([u, 0.0]);
        }
        for l in 1..=egr_rings.len() {
            luv.push([
                1.0,
                conic_arc_u((l as f64) * quarter / (n_lat as f64), 0.0, quarter),
            ]);
        }
        luv.push([1.0, 1.0]);
        for l in (1..=egr_rings.len()).rev() {
            luv.push([
                0.0,
                conic_arc_u((l as f64) * quarter / (n_lat as f64), 0.0, quarter),
            ]);
        }
        let pole_idx = qs + egr_rings.len() + 1;
        let net_full = RationalNet::from_parts_with_pole(
            2,
            2,
            bezier_knots(2),
            bezier_knots(2),
            net.points().to_vec(),
            net.weights().to_vec(),
            luv,
            pole_idx,
            [0.0, 1.0],
        )
        .ok_or_else(|| {
            refuse(
                RefusalKind::Conditioning,
                "capsule egress loop net rejected",
            )
        })?;
        k.face_with_net(&verts, &geoms, Some(net_full));
    }

    finalize_authored_k(k)
}

/// Builds a sphere swept around `(origin, axis_u)` by `angle_rad`:
/// - `d > radius`: exact regular torus sector (or full torus) with sphere end caps (`Certified`).
/// - `0 < d <= radius`: exact spindle/horn torus sector with stereographic lune caps (`Certified`).
fn build_sphere_rotation(
    center: P3,
    radius: f64,
    origin: P3,
    axis_u: P3,
    angle_rad: f64,
) -> Result<SolidSweepOutput, Cause> {
    if !(radius > 0.0 && radius.is_finite() && angle_rad.is_finite() && angle_rad != 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid sphere rotation sweep parameters",
        ));
    }
    let rel = sub(center, origin);
    let h = dot(rel, axis_u);
    let c_axial = add(origin, scale(axis_u, h));
    let radial = sub(rel, scale(axis_u, h));
    let d = norm(radial);
    if d <= TOL_REL_12 * radius {
        // Center lies on rotation axis: invariant sphere!
        let leaf = build_exact_sphere_leaf(center, radius)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    let er0 = scale(radial, 1.0 / d);
    let et0 = cross(axis_u, er0);
    let turn = angle_rad.clamp(-std::f64::consts::TAU, std::f64::consts::TAU);
    let full = (turn.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;

    if full {
        // Full 360 revolution of meridian circle (d + r cos phi, h + r sin phi) clipped to r >= 0.
        let leaf = build_revolved_circle_full(c_axial, er0, et0, axis_u, d, radius)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    if d > radius + TOL_REL_12 * radius {
        let leaf = build_regular_torus_capsule(c_axial, er0, et0, axis_u, d, radius, turn)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    // Spindle / horn torus sector (d <= radius):
    // When 0 < d < radius, build a single watertight Certified solid by stitching
    // the revolved spindle sector directly to the back lune of B(0) and front lune
    // of B(turn) along the bisector circle B(0) intersect B(turn) (no tangent boolean!).
    if d < radius * (1.0 - TOL_REL_9) {
        let leaf = build_spindle_closed_solid(c_axial, er0, et0, axis_u, d, radius, turn)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    // Horn limit (d == radius): B(0) U B(turn) U sector.
    let b0 = build_exact_sphere_leaf(center, radius)?;
    let c_end = add(c_axial, rotate_dir(radial, axis_u, turn));
    let b1 = build_exact_sphere_leaf(c_end, radius)?;
    let sector = build_spindle_sector_lathe(c_axial, er0, et0, axis_u, d, radius, turn)?;
    Ok(SolidSweepOutput {
        leaves: vec![sector, b0, b1],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

/// Builds a pole-free 24-face Cobb `(4, 4)` rational sphere at `(center, radius)`
/// with `EdgeGeom::Spline` edges so boolean carrier dispatch never hits pole
/// singularities or missing spline tags.
fn build_exact_sphere_leaf(center: P3, radius: f64) -> Result<LeafSolid, Cause> {
    const EDGE_SUBDIV: usize = 4;
    const BINOM4: [f64; 5] = [1.0, 4.0, 6.0, 4.0, 1.0];

    let s2 = 2.0_f64.sqrt();
    let s3 = 3.0_f64.sqrt();
    let c = (s3 - 1.0) * 0.5;
    let d = (s2 - 1.0 - c) / (s2 + 1.0 + c);
    let alpha = d / (1.0 - d);
    let p0 = (s2 - 1.0) * (1.0 + alpha);
    let p2 = -(s2 + 1.0) * d * (1.0 + alpha);

    let mut m = [[0.0_f64; 5]; 5];
    for (k_i, row) in m.iter_mut().enumerate() {
        let mut poly = [0.0_f64; 5];
        poly[0] = 1.0;
        let mut deg = 0usize;
        for _ in 0..k_i {
            for r in (0..=deg).rev() {
                let v = poly[r];
                poly[r] = -v;
                poly[r + 1] += v;
            }
            deg += 1;
        }
        for _ in 0..(4 - k_i) {
            for r in (0..=deg).rev() {
                let v = poly[r];
                poly[r] = v;
                poly[r + 1] += v;
            }
            deg += 1;
        }
        for i in 0..5 {
            row[i] = poly[i] / BINOM4[i];
        }
    }

    let mul = |a: &[[f64; 5]; 5], b: &[[f64; 5]; 5]| -> [[f64; 5]; 5] {
        let mut out = [[0.0_f64; 5]; 5];
        for a1 in 0..5 {
            for b1 in 0..5 {
                let v = a[a1][b1];
                if v == 0.0 {
                    continue;
                }
                for a2 in 0..(5 - a1) {
                    for b2 in 0..(5 - b1) {
                        out[a1 + a2][b1 + b2] += v * b[a2][b2];
                    }
                }
            }
        }
        out
    };

    let mut p = [[0.0_f64; 5]; 5];
    p[1][0] = p0;
    p[1][2] = p2;
    let mut r = [[0.0_f64; 5]; 5];
    r[0][1] = p0;
    r[2][1] = p2;
    let mut q = [[0.0_f64; 5]; 5];
    q[0][0] = 1.0;
    q[2][0] = alpha;
    q[0][2] = alpha;

    let pq = mul(&p, &q);
    let rq = mul(&r, &q);
    let qq = mul(&q, &q);
    let pp = mul(&p, &p);
    let rr = mul(&r, &r);

    let mut base = [[[0.0_f64; 4]; 5]; 5];
    for i in 0..5 {
        for j in 0..5 {
            let mut h = [0.0_f64; 4];
            for a in 0..5 {
                for b in 0..5 {
                    let coeff = m[a][i] * m[b][j];
                    h[0] += coeff * (2.0 * pq[a][b]);
                    h[1] += coeff * (2.0 * rq[a][b]);
                    h[2] += coeff * (qq[a][b] - pp[a][b] - rr[a][b]);
                    h[3] += coeff * (qq[a][b] + pp[a][b] + rr[a][b]);
                }
            }
            base[i][j] = h;
        }
    }

    let split_half = |pts: [[f64; 4]; 5]| -> ([[f64; 4]; 5], [[f64; 4]; 5]) {
        let mut tri = [[[0.0_f64; 4]; 5]; 5];
        tri[0] = pts;
        for level in 1..5 {
            for idx in 0..(5 - level) {
                for c_idx in 0..4 {
                    tri[level][idx][c_idx] =
                        0.5 * (tri[level - 1][idx][c_idx] + tri[level - 1][idx + 1][c_idx]);
                }
            }
        }
        let mut left = [[0.0_f64; 4]; 5];
        let mut right = [[0.0_f64; 4]; 5];
        for idx in 0..5 {
            left[idx] = tri[idx][0];
            right[idx] = tri[4 - idx][idx];
        }
        (left, right)
    };

    let mut left_u = [[[0.0_f64; 4]; 5]; 5];
    let mut right_u = [[[0.0_f64; 4]; 5]; 5];
    for j in 0..5 {
        let col = [base[0][j], base[1][j], base[2][j], base[3][j], base[4][j]];
        let (l, ri) = split_half(col);
        for i in 0..5 {
            left_u[i][j] = l[i];
            right_u[i][j] = ri[i];
        }
    }
    let mut sub_patches = [[[[0.0_f64; 4]; 5]; 5]; 4];
    for (u_half, src) in [left_u, right_u].iter().enumerate() {
        for i in 0..5 {
            let (l, ri) = split_half(src[i]);
            sub_patches[u_half * 2][i] = l;
            sub_patches[u_half * 2 + 1][i] = ri;
        }
    }

    let rotations: [fn([f64; 3]) -> [f64; 3]; 6] = [
        |v| [v[0], v[1], v[2]],
        |v| [v[0], -v[1], -v[2]],
        |v| [v[2], v[1], -v[0]],
        |v| [-v[2], v[1], v[0]],
        |v| [v[0], v[2], -v[1]],
        |v| [v[0], -v[2], v[1]],
    ];

    let mut pos_stops = [0.0_f64; EDGE_SUBDIV + 1];
    pos_stops[EDGE_SUBDIV] = 1.0;
    for step in 1..EDGE_SUBDIV {
        let th = (std::f64::consts::FRAC_PI_4) * (step as f64) / (EDGE_SUBDIV as f64);
        let t = (0.5 * th).tan();
        let disc = (p0 * p0 - 4.0 * alpha * t * t).max(0.0).sqrt();
        pos_stops[step] = (p0 - disc) / (2.0 * alpha * t);
    }
    let mut neg_stops = [0.0_f64; EDGE_SUBDIV + 1];
    for step in 0..=EDGE_SUBDIV {
        neg_stops[step] = 1.0 - pos_stops[EDGE_SUBDIV - step];
    }

    let knots = bezier_knots(4);
    let geoms = [EdgeGeom::Spline; 4 * EDGE_SUBDIV];
    let mut k = AuthoredK::default();
    let mut interned: BTreeMap<[i64; 3], usize> = BTreeMap::new();
    let quantize = |pt: P3| -> [i64; 3] {
        [
            ((pt[0] - center[0]) / radius * 1.0e9).round() as i64,
            ((pt[1] - center[1]) / radius * 1.0e9).round() as i64,
            ((pt[2] - center[2]) / radius * 1.0e9).round() as i64,
        ]
    };

    for rot in rotations {
        for (sub_idx, sub) in sub_patches.iter().enumerate() {
            let u_stops = if sub_idx / 2 == 0 {
                &neg_stops
            } else {
                &pos_stops
            };
            let v_stops = if sub_idx % 2 == 0 {
                &neg_stops
            } else {
                &pos_stops
            };
            let mut loop_uv = Vec::with_capacity(4 * EDGE_SUBDIV);
            for &u in &u_stops[..EDGE_SUBDIV] {
                loop_uv.push([u, 0.0]);
            }
            for &v in &v_stops[..EDGE_SUBDIV] {
                loop_uv.push([1.0, v]);
            }
            for step in 0..EDGE_SUBDIV {
                loop_uv.push([u_stops[EDGE_SUBDIV - step], 1.0]);
            }
            for step in 0..EDGE_SUBDIV {
                loop_uv.push([0.0, v_stops[EDGE_SUBDIV - step]]);
            }

            let mut points = Vec::with_capacity(25);
            let mut weights = Vec::with_capacity(25);
            for j in 0..5 {
                for sub_row in sub {
                    let h = sub_row[j];
                    let w = h[3];
                    let unit_v = rot([h[0] / w, h[1] / w, h[2] / w]);
                    points.push(add(center, scale(unit_v, radius)));
                    weights.push(w);
                }
            }
            let net = RationalNet::from_parts(
                4,
                4,
                knots.clone(),
                knots.clone(),
                points,
                weights,
                loop_uv.clone(),
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "cobb sphere net rejected"))?;

            let mut loop_vs = Vec::with_capacity(loop_uv.len());
            for &uv in &loop_uv {
                let pt = net
                    .eval_uv(uv)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "cobb sphere uv eval"))?;
                let key = quantize(pt);
                let vid = match interned.get(&key) {
                    Some(&id) => id,
                    None => {
                        let id = k.vertex(pt);
                        interned.insert(key, id);
                        id
                    }
                };
                loop_vs.push(vid);
            }
            k.face_with_net(&loop_vs, &geoms, Some(net));
        }
    }
    finalize_authored_k(k)
}

fn build_regular_torus_capsule(
    c_axial: P3,
    er0: P3,
    et0: P3,
    axis_u: P3,
    d: f64,
    r: f64,
    turn: f64,
) -> Result<LeafSolid, Cause> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_chunks = ((turn.abs() / quarter).ceil() as usize).max(1);
    let dth = turn / (n_chunks as f64);
    let qs = 8usize;
    let ring_n = 4 * qs;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let mut k = AuthoredK::default();

    let ring_at = |k: &mut AuthoredK, theta: f64| -> Vec<usize> {
        let er = rotate_dir(er0, axis_u, theta);
        let c = add(c_axial, scale(er, d));
        (0..ring_n)
            .map(|i| {
                let phi = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let (sp, cp) = phi.sin_cos();
                k.vertex(add(c, add(scale(er, r * cp), scale(axis_u, r * sp))))
            })
            .collect()
    };

    let mut rings = Vec::with_capacity(n_chunks + 1);
    for ch in 0..=n_chunks {
        let th = if ch == n_chunks {
            turn
        } else {
            (ch as f64) * dth
        };
        rings.push(ring_at(&mut k, th));
    }

    // Torus tube bands: 4 quarters in phi x n_chunks in theta.
    let w_phi = (0.5 * quarter).cos();
    let w_th = (0.5 * dth).cos();
    for ch in 0..n_chunks {
        let th_a = (ch as f64) * dth;
        let th_b = if ch + 1 == n_chunks {
            turn
        } else {
            ((ch + 1) as f64) * dth
        };
        let th_m = 0.5 * (th_a + th_b);
        for q in 0..4 {
            let phi_a = (q as f64) * quarter;
            let phi_m = phi_a + 0.5 * quarter;
            let phi_b = phi_a + quarter;
            let mut pts = Vec::with_capacity(9);
            let mut wts = Vec::with_capacity(9);
            for &(th, wt) in &[(th_a, 1.0), (th_m, w_th), (th_b, 1.0)] {
                let er = rotate_dir(er0, axis_u, th);
                let c_th = add(c_axial, scale(er, d / wt));
                for &(phi, wp) in &[(phi_a, 1.0), (phi_m, w_phi), (phi_b, 1.0)] {
                    let (sp, cp) = phi.sin_cos();
                    let r_rad = r / (wp * wt);
                    let r_ax = r / wp;
                    pts.push(add(
                        c_th,
                        add(scale(er, r_rad * cp), scale(axis_u, r_ax * sp)),
                    ));
                    wts.push(wp * wt);
                }
            }
            let flip_band = turn > 0.0;
            let mut luv = Vec::with_capacity(2 * (qs + 1));
            if flip_band {
                for &u in &u_params {
                    luv.push([u, 1.0]);
                }
                for &u in u_params.iter().rev() {
                    luv.push([u, 0.0]);
                }
            } else {
                for &u in &u_params {
                    luv.push([u, 0.0]);
                }
                for &u in u_params.iter().rev() {
                    luv.push([u, 1.0]);
                }
            }
            let net =
                RationalNet::from_parts(2, 2, bezier_knots(2), bezier_knots(2), pts, wts, luv)
                    .ok_or_else(|| {
                        refuse(RefusalKind::Conditioning, "torus tube band net rejected")
                    })?;
            let (r_lo, r_hi) = if flip_band {
                (ch + 1, ch)
            } else {
                (ch, ch + 1)
            };
            let mut verts = Vec::with_capacity(2 * (qs + 1));
            let mut geoms = Vec::with_capacity(2 * (qs + 1));
            for s in 0..=qs {
                verts.push(rings[r_lo][(q * qs + s) % ring_n]);
                geoms.push(EdgeGeom::Spline);
            }
            for s in (0..=qs).rev() {
                verts.push(rings[r_hi][(q * qs + s) % ring_n]);
                geoms.push(EdgeGeom::Spline);
            }
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }

    // Ingress hemisphere at theta = 0 (pointing along -sign(turn) * et0)
    // and egress hemisphere at theta = turn (pointing along +sign(turn) * et(turn)).
    let sgn = turn.signum();
    let emit_cap =
        |k: &mut AuthoredK, theta: f64, ring: &[usize], dir_sign: f64| -> Result<(), Cause> {
            let er = rotate_dir(er0, axis_u, theta);
            let et = scale(rotate_dir(et0, axis_u, theta), dir_sign);
            let c = add(c_axial, scale(er, d));
            let pole = k.vertex(add(c, scale(et, r)));
            for q in 0..4 {
                let phi_a = (q as f64) * quarter;
                let phi_m = phi_a + 0.5 * quarter;
                let phi_b = phi_a + quarter;
                let mut pts = Vec::with_capacity(9);
                let mut wts = Vec::with_capacity(9);
                for &(psi, wv) in &[(0.0_f64, 1.0), (0.5 * quarter, w_phi), (quarter, 1.0)] {
                    let (sp, cp) = psi.sin_cos();
                    let z_pt = add(c, scale(et, r * sp / wv));
                    let rad = r * cp / wv;
                    for &(phi, wu) in &[(phi_a, 1.0), (phi_m, w_phi), (phi_b, 1.0)] {
                        let (s_ph, c_ph) = phi.sin_cos();
                        let re = rad / wu;
                        pts.push(add(
                            z_pt,
                            add(scale(er, re * c_ph), scale(axis_u, re * s_ph)),
                        ));
                        wts.push(wu * wv);
                    }
                }
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                let (pole_at, depart) = if dir_sign < 0.0 {
                    for s in 0..=qs {
                        verts.push(ring[(q * qs + s) % ring_n]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([u_params[s], 0.0]);
                    }
                    verts.push(pole);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([1.0, 1.0]);
                    (qs + 1, [0.0, 1.0])
                } else {
                    verts.push(pole);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([0.0, 1.0]);
                    for s in (0..=qs).rev() {
                        verts.push(ring[(q * qs + s) % ring_n]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([u_params[s], 0.0]);
                    }
                    (0, [1.0, 1.0])
                };
                let net = RationalNet::from_parts_with_pole(
                    2,
                    2,
                    bezier_knots(2),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    pole_at,
                    depart,
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "torus cap net rejected"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
            Ok(())
        };
    emit_cap(&mut k, 0.0, &rings[0], -sgn)?;
    emit_cap(&mut k, turn, &rings[n_chunks], sgn)?;
    finalize_authored_k(k)
}

fn build_revolved_circle_full(
    c_axial: P3,
    er0: P3,
    _et0: P3,
    axis_u: P3,
    d: f64,
    r: f64,
) -> Result<LeafSolid, Cause> {
    if d <= r {
        // Full spindle/horn torus: phi in [-phi_0, phi_0] where cos(phi_0) = -d/r.
        let phi_0 = (-d / r).clamp(-1.0, 1.0).acos();
        let z_pole = (r * r - d * d).max(0.0).sqrt();
        let quarter = std::f64::consts::FRAC_PI_2;
        let qs = 8usize;
        let mut k = AuthoredK::default();
        let s_pole = k.vertex(sub(c_axial, scale(axis_u, z_pole)));
        let n_pole = k.vertex(add(c_axial, scale(axis_u, z_pole)));
        let ring_n = 4 * qs;
        let eq: Vec<usize> = (0..ring_n)
            .map(|i| {
                let th = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let er = rotate_dir(er0, axis_u, th);
                k.vertex(add(c_axial, scale(er, d + r)))
            })
            .collect();
        let u_params: Vec<f64> = (0..=qs)
            .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
            .collect();
        let w_u = (0.5 * quarter).cos();
        let w_v = (0.5 * phi_0).cos();
        for hemi in 0..2 {
            let (phi_a, phi_b, pole, is_south) = if hemi == 0 {
                (-phi_0, 0.0, s_pole, true)
            } else {
                (0.0, phi_0, n_pole, false)
            };
            let phi_m = 0.5 * (phi_a + phi_b);
            for q in 0..4 {
                let th_a = (q as f64) * quarter;
                let th_m = th_a + 0.5 * quarter;
                let th_b = th_a + quarter;
                let mut pts = Vec::with_capacity(9);
                let mut wts = Vec::with_capacity(9);
                for &(phi, wv) in &[(phi_a, 1.0), (phi_m, w_v), (phi_b, 1.0)] {
                    let (sp, cp) = phi.sin_cos();
                    let z_pt = add(c_axial, scale(axis_u, r * sp / wv));
                    for &(th, wu) in &[(th_a, 1.0), (th_m, w_u), (th_b, 1.0)] {
                        let er = rotate_dir(er0, axis_u, th);
                        let r_eff = d / wu + (r * cp) / (wu * wv);
                        pts.push(add(z_pt, scale(er, r_eff)));
                        wts.push(wu * wv);
                    }
                }
                if is_south {
                    let mut verts = Vec::with_capacity(qs + 2);
                    let mut geoms = Vec::with_capacity(qs + 2);
                    let mut luv = Vec::with_capacity(qs + 2);
                    verts.push(pole);
                    geoms.push(EdgeGeom::Conic);
                    luv.push([1.0, 0.0]);
                    for s in 0..=qs {
                        verts.push(eq[(q * qs + s) % ring_n]);
                        geoms.push(EdgeGeom::Conic);
                        luv.push([u_params[s], 1.0]);
                    }
                    let net = RationalNet::from_parts_with_pole(
                        2,
                        2,
                        bezier_knots(2),
                        bezier_knots(2),
                        pts,
                        wts,
                        luv,
                        0,
                        [0.0, 0.0],
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle south net"))?;
                    k.face_with_net(&verts, &geoms, Some(net));
                } else {
                    let mut verts = Vec::with_capacity(qs + 2);
                    let mut geoms = Vec::with_capacity(qs + 2);
                    let mut luv = Vec::with_capacity(qs + 2);
                    for s in 0..=qs {
                        verts.push(eq[(q * qs + s) % ring_n]);
                        geoms.push(EdgeGeom::Conic);
                        luv.push([u_params[s], 0.0]);
                    }
                    verts.push(pole);
                    geoms.push(EdgeGeom::Conic);
                    luv.push([1.0, 1.0]);
                    let net = RationalNet::from_parts_with_pole(
                        2,
                        2,
                        bezier_knots(2),
                        bezier_knots(2),
                        pts,
                        wts,
                        luv,
                        qs + 1,
                        [0.0, 1.0],
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle north net"))?;
                    k.face_with_net(&verts, &geoms, Some(net));
                }
            }
        }
        return finalize_authored_k(k);
    }
    build_regular_torus_capsule_full(c_axial, er0, axis_u, d, r)
}

fn build_regular_torus_capsule_full(
    c_axial: P3,
    er0: P3,
    axis_u: P3,
    d: f64,
    r: f64,
) -> Result<LeafSolid, Cause> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let qs = 8usize;
    let ring_n = 4 * qs;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let mut k = AuthoredK::default();
    let mut rings = Vec::with_capacity(4);
    for ch in 0..4 {
        let er = rotate_dir(er0, axis_u, (ch as f64) * quarter);
        let c = add(c_axial, scale(er, d));
        let ring: Vec<usize> = (0..ring_n)
            .map(|i| {
                let phi = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let (sp, cp) = phi.sin_cos();
                k.vertex(add(c, add(scale(er, r * cp), scale(axis_u, r * sp))))
            })
            .collect();
        rings.push(ring);
    }
    let w_q = (0.5 * quarter).cos();
    for ch in 0..4 {
        let th_a = (ch as f64) * quarter;
        let th_m = th_a + 0.5 * quarter;
        let th_b = th_a + quarter;
        let next = (ch + 1) % 4;
        for q in 0..4 {
            let phi_a = (q as f64) * quarter;
            let phi_m = phi_a + 0.5 * quarter;
            let phi_b = phi_a + quarter;
            let mut pts = Vec::with_capacity(9);
            let mut wts = Vec::with_capacity(9);
            for &(th, wt) in &[(th_a, 1.0), (th_m, w_q), (th_b, 1.0)] {
                let er = rotate_dir(er0, axis_u, th);
                let c_th = add(c_axial, scale(er, d / wt));
                for &(phi, wp) in &[(phi_a, 1.0), (phi_m, w_q), (phi_b, 1.0)] {
                    let (sp, cp) = phi.sin_cos();
                    let r_rad = r / (wp * wt);
                    let r_ax = r / wp;
                    pts.push(add(
                        c_th,
                        add(scale(er, r_rad * cp), scale(axis_u, r_ax * sp)),
                    ));
                    wts.push(wp * wt);
                }
            }
            let mut luv = Vec::with_capacity(2 * (qs + 1));
            for &u in &u_params {
                luv.push([u, 1.0]);
            }
            for &u in u_params.iter().rev() {
                luv.push([u, 0.0]);
            }
            let net =
                RationalNet::from_parts(2, 2, bezier_knots(2), bezier_knots(2), pts, wts, luv)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "full torus net rejected"))?;
            let mut verts = Vec::with_capacity(2 * (qs + 1));
            let mut geoms = Vec::with_capacity(2 * (qs + 1));
            for s in 0..=qs {
                verts.push(rings[next][(q * qs + s) % ring_n]);
                geoms.push(EdgeGeom::Spline);
            }
            for s in (0..=qs).rev() {
                verts.push(rings[ch][(q * qs + s) % ring_n]);
                geoms.push(EdgeGeom::Spline);
            }
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }
    finalize_authored_k(k)
}

/// Single closed `Certified` `LeafSolid` for a partial spindle revolution (`0 < d < r`, `0 < |turn| < TAU`):
/// stitches the revolved spindle sector (`0..|turn|`) directly to the back lune of `B(0)`
/// and the front lune of `B(turn)` using exact `(4, 2)` stereographic patches meeting along the bisector circle.
fn build_spindle_closed_solid(
    c_axial: P3,
    er0_in: P3,
    et0_in: P3,
    axis_in: P3,
    d: f64,
    r: f64,
    turn_in: f64,
) -> Result<LeafSolid, Cause> {
    let sgn = if turn_in < 0.0 { -1.0 } else { 1.0 };
    let er0 = er0_in;
    let et0 = scale(et0_in, sgn);
    let axis_u = scale(axis_in, sgn);
    let turn = turn_in.abs();

    let phi_0 = (-d / r).clamp(-1.0, 1.0).acos();
    let z_pole = (r * r - d * d).max(0.0).sqrt();
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_chunks = ((turn / quarter).ceil() as usize).max(1);
    let dth = turn / (n_chunks as f64);
    let qs = 8usize;

    let mut k = AuthoredK::default();
    let s_pole_pt = sub(c_axial, scale(axis_u, z_pole));
    let n_pole_pt = add(c_axial, scale(axis_u, z_pole));
    let s_pole = k.vertex(s_pole_pt);
    let n_pole = k.vertex(n_pole_pt);

    let total_steps = n_chunks * qs;
    let mut eq_verts = Vec::with_capacity(total_steps + 1);
    for st in 0..=total_steps {
        let th = if st == total_steps {
            turn
        } else {
            turn * (st as f64) / (total_steps as f64)
        };
        let er = rotate_dir(er0, axis_u, th);
        eq_verts.push(k.vertex(add(c_axial, scale(er, d + r))));
    }

    // Bisector geometry between B(0) and B(turn):
    let er_mid = rotate_dir(er0, axis_u, 0.5 * turn);
    let r_bis = (r * r - (d * (0.5 * turn).sin()).powi(2)).max(0.0).sqrt();
    let x_back = d * (0.5 * turn).cos() - r_bis;
    let p_eq_bis = add(c_axial, scale(er_mid, x_back));

    let c0 = add(c_axial, scale(er0, d));
    let er_end = rotate_dir(er0, axis_u, turn);
    let c1 = add(c_axial, scale(er_end, d));

    // Azimuth of p_eq_bis around c0 in local (er0, et0) plane (on the -et0 back side):
    let v_bis0 = sub(p_eq_bis, c0);
    let mut ang_bis0 = dot(v_bis0, et0).atan2(dot(v_bis0, er0));
    if ang_bis0 > 0.0 {
        ang_bis0 -= std::f64::consts::TAU;
    }
    let n_lune = ((ang_bis0.abs() / quarter).ceil() as usize).max(1);
    let d_ang0 = ang_bis0 / (n_lune as f64);

    // Precompute exact (4, 2) stereographic lune patches for B(0) South & North, and B(turn) South & North.
    let s_dir_0 = scale(sub(s_pole_pt, c0), 1.0 / r);
    let n_dir_0 = scale(sub(n_pole_pt, c0), 1.0 / r);
    let s_dir_1 = scale(sub(s_pole_pt, c1), 1.0 / r);
    let n_dir_1 = scale(sub(n_pole_pt, c1), 1.0 / r);

    let eq_dir0 = |a: f64| -> P3 { add(scale(er0, a.cos()), scale(et0, a.sin())) };
    let v_bis1 = sub(p_eq_bis, c1);
    let mut ang_bis1 = dot(v_bis1, et0).atan2(dot(v_bis1, er0));
    // Bring ang_bis1 to [turn, turn + TAU) on the front (+et) side of turn:
    while ang_bis1 < turn - TOL_REL_12 {
        ang_bis1 += std::f64::consts::TAU;
    }
    while ang_bis1 > turn + std::f64::consts::TAU - TOL_REL_12 {
        ang_bis1 -= std::f64::consts::TAU;
    }
    let d_ang1 = (ang_bis1 - turn) / (n_lune as f64);

    let mut b0_south = Vec::with_capacity(n_lune);
    let mut b0_north = Vec::with_capacity(n_lune);
    let mut b1_south = Vec::with_capacity(n_lune);
    let mut b1_north = Vec::with_capacity(n_lune);
    for sc in 0..n_lune {
        let a0_a = (sc as f64) * d_ang0;
        let a0_b = if sc + 1 == n_lune {
            ang_bis0
        } else {
            ((sc + 1) as f64) * d_ang0
        };
        let n0_a = eq_dir0(a0_a);
        let n0_b = eq_dir0(a0_b);
        let n0_m = eq_dir0(0.5 * (a0_a + a0_b));
        b0_south.push(
            build_stereo_lune_patch(c0, r, scale(n_dir_0, -1.0), s_dir_0, n0_a, n0_b, Some(n0_m))
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle b0 south lune"))?,
        );
        b0_north.push(
            build_stereo_lune_patch(c0, r, scale(s_dir_0, -1.0), n_dir_0, n0_a, n0_b, Some(n0_m))
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle b0 north lune"))?,
        );

        let a1_a = if sc == 0 {
            ang_bis1
        } else {
            ang_bis1 - (sc as f64) * d_ang1
        };
        let a1_b = if sc + 1 == n_lune {
            turn
        } else {
            ang_bis1 - ((sc + 1) as f64) * d_ang1
        };
        let n1_a = eq_dir0(a1_a);
        let n1_b = eq_dir0(a1_b);
        let n1_m = eq_dir0(0.5 * (a1_a + a1_b));
        b1_south.push(
            build_stereo_lune_patch(c1, r, scale(n_dir_1, -1.0), s_dir_1, n1_a, n1_b, Some(n1_m))
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle b1 south lune"))?,
        );
        b1_north.push(
            build_stereo_lune_patch(c1, r, scale(s_dir_1, -1.0), n_dir_1, n1_a, n1_b, Some(n1_m))
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle b1 north lune"))?,
        );
    }

    // Shared boundary meridian vertices (interior indices j = 1..qs) evaluated directly on the stereographic patches.
    let v_seam_params: Vec<f64> = (1..qs).map(|j| (j as f64) / (qs as f64)).collect();
    let sample_meridian = |k: &mut AuthoredK, patch: &StereoLunePatch, u_val: f64| -> Vec<usize> {
        v_seam_params
            .iter()
            .map(|&v| k.vertex(patch.eval_bern4x2(u_val, v)))
            .collect()
    };
    let mut b0_eq_seams: Vec<Vec<usize>> = Vec::with_capacity(n_lune);
    for sc in 0..n_lune {
        let mut row = Vec::with_capacity(qs + 1);
        if sc == 0 {
            row.push(eq_verts[0]);
        } else {
            row.push(b0_eq_seams[sc - 1][qs]);
        }
        for i in 1..=qs {
            row.push(k.vertex(b0_south[sc].eval_bern4x2((i as f64) / (qs as f64), 1.0)));
        }
        b0_eq_seams.push(row);
    }
    let eq_bis_vid = b0_eq_seams[n_lune - 1][qs];

    let mut b1_eq_seams: Vec<Vec<usize>> = Vec::with_capacity(n_lune);
    for sc in 0..n_lune {
        let mut row = Vec::with_capacity(qs + 1);
        if sc == 0 {
            row.push(eq_bis_vid);
        } else {
            row.push(b1_eq_seams[sc - 1][qs]);
        }
        for i in 1..qs {
            row.push(k.vertex(b1_south[sc].eval_bern4x2((i as f64) / (qs as f64), 1.0)));
        }
        row.push(if sc + 1 == n_lune {
            eq_verts[total_steps]
        } else {
            k.vertex(b1_south[sc].eval_bern4x2(1.0, 1.0))
        });
        b1_eq_seams.push(row);
    }

    // Internal meridian seams inside B(0) and B(turn) lunes (`sc = 1..n_lune`), plus theta=0, C_bis, theta=turn.
    let mut b0_s_merid: Vec<Vec<usize>> = Vec::with_capacity(n_lune + 1);
    let mut b0_n_merid: Vec<Vec<usize>> = Vec::with_capacity(n_lune + 1);
    for sc in 0..n_lune {
        b0_s_merid.push(sample_meridian(&mut k, &b0_south[sc], 0.0));
        b0_n_merid.push(sample_meridian(&mut k, &b0_north[sc], 0.0));
    }
    b0_s_merid.push(sample_meridian(&mut k, &b0_south[n_lune - 1], 1.0));
    b0_n_merid.push(sample_meridian(&mut k, &b0_north[n_lune - 1], 1.0));

    let mut b1_s_merid: Vec<Vec<usize>> = Vec::with_capacity(n_lune + 1);
    let mut b1_n_merid: Vec<Vec<usize>> = Vec::with_capacity(n_lune + 1);
    b1_s_merid.push(b0_s_merid[n_lune].clone()); // exact shared C_bis vertices!
    b1_n_merid.push(b0_n_merid[n_lune].clone());
    for sc in 1..n_lune {
        b1_s_merid.push(sample_meridian(&mut k, &b1_south[sc], 0.0));
        b1_n_merid.push(sample_meridian(&mut k, &b1_north[sc], 0.0));
    }
    b1_s_merid.push(sample_meridian(&mut k, &b1_south[n_lune - 1], 1.0));
    b1_n_merid.push(sample_meridian(&mut k, &b1_north[n_lune - 1], 1.0));

    // 1. Emit B(0) and B(turn) stereographic lune faces.
    let emit_stereo_face = |k: &mut AuthoredK,
                            patch: &StereoLunePatch,
                            pole_vid: usize,
                            merid_0: &[usize],
                            eq_0: usize,
                            eq_edge: &[usize],
                            merid_1: &[usize],
                            ccw_uv: bool|
     -> Result<(), Cause> {
        let mut verts = Vec::with_capacity(3 * qs);
        let mut luv = Vec::with_capacity(3 * qs);
        let depart;
        let _ = eq_0;
        if ccw_uv {
            // (u=1,v=0) pole -> down u=1 (Wait: (u=0,v=0) -> u=1 -> v=1 -> u=0):
            // Let pole_at=0 have entry=[0,0] and depart=[1,0] (or entry=[0,1], depart=[0,0]):
            // Order: pole -> u=1 (v: 0..1) -> v=1 (u: 1..0) -> u=0 (v: 1..0).
            verts.push(pole_vid);
            luv.push([0.0, 0.0]);
            depart = [1.0, 0.0];
            for (idx, &v) in merid_1.iter().enumerate() {
                verts.push(v);
                luv.push([1.0, v_seam_params[idx]]);
            }
            for i in (0..=qs).rev() {
                verts.push(eq_edge[i]);
                luv.push([(i as f64) / (qs as f64), 1.0]);
            }
            for (idx, &v) in merid_0.iter().enumerate().rev() {
                verts.push(v);
                luv.push([0.0, v_seam_params[idx]]);
            }
        } else {
            // CW in (u, v): pole -> u=0 (v: 0..1) -> v=1 (u: 0..1) -> u=1 (v: 1..0).
            verts.push(pole_vid);
            luv.push([1.0, 0.0]);
            depart = [0.0, 0.0];
            for (idx, &v) in merid_0.iter().enumerate() {
                verts.push(v);
                luv.push([0.0, v_seam_params[idx]]);
            }
            for i in 0..=qs {
                verts.push(eq_edge[i]);
                luv.push([(i as f64) / (qs as f64), 1.0]);
            }
            for (idx, &v) in merid_1.iter().enumerate().rev() {
                verts.push(v);
                luv.push([1.0, v_seam_params[idx]]);
            }
        }
        let geoms = vec![EdgeGeom::Spline; verts.len()];
        let net = RationalNet::from_parts_with_pole(
            4,
            2,
            bezier_knots(4),
            bezier_knots(2),
            patch.points.clone(),
            patch.weights.clone(),
            luv,
            0,
            depart,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle stereo lune net"))?;
        k.face_with_net(&verts, &geoms, Some(net));
        Ok(())
    };

    for sc in 0..n_lune {
        // B(0): South outward is CW in (u, v); North outward is CCW in (u, v).
        emit_stereo_face(
            &mut k,
            &b0_south[sc],
            s_pole,
            &b0_s_merid[sc],
            b0_eq_seams[sc][0],
            &b0_eq_seams[sc],
            &b0_s_merid[sc + 1],
            false,
        )?;
        emit_stereo_face(
            &mut k,
            &b0_north[sc],
            n_pole,
            &b0_n_merid[sc],
            b0_eq_seams[sc][0],
            &b0_eq_seams[sc],
            &b0_n_merid[sc + 1],
            true,
        )?;
        // B(turn): South outward is CCW in (u, v); North outward is CW in (u, v).
        emit_stereo_face(
            &mut k,
            &b1_south[sc],
            s_pole,
            &b1_s_merid[sc],
            b1_eq_seams[sc][0],
            &b1_eq_seams[sc],
            &b1_s_merid[sc + 1],
            true,
        )?;
        emit_stereo_face(
            &mut k,
            &b1_north[sc],
            n_pole,
            &b1_n_merid[sc],
            b1_eq_seams[sc][0],
            &b1_eq_seams[sc],
            &b1_n_merid[sc + 1],
            false,
        )?;
    }

    // 2. Emit revolved spindle sector faces (0..turn), sharing exact theta=0 and theta=turn meridian vertices!
    let lathe_v_param = |p_seam: P3, er: P3, phi_a: f64, phi_b: f64| -> f64 {
        let rel = sub(p_seam, c_axial);
        let phi = dot(rel, axis_u).atan2(dot(rel, er) - d);
        conic_arc_u(phi, phi_a, phi_b)
    };
    let sample_lathe_vs =
        |patch: &StereoLunePatch, u_val: f64, er: P3, phi_a: f64, phi_b: f64| -> Vec<f64> {
            v_seam_params
                .iter()
                .map(|&v| lathe_v_param(patch.eval_bern4x2(u_val, v), er, phi_a, phi_b))
                .collect()
        };
    let sec_bot_0_vs = sample_lathe_vs(&b0_south[0], 0.0, er0, -phi_0, 0.0);
    let sec_top_0_vs = sample_lathe_vs(&b0_north[0], 0.0, er0, 0.0, phi_0);
    let sec_bot_1_vs = sample_lathe_vs(&b1_south[n_lune - 1], 1.0, er_end, -phi_0, 0.0);
    let sec_top_1_vs = sample_lathe_vs(&b1_north[n_lune - 1], 1.0, er_end, 0.0, phi_0);

    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * dth / (qs as f64), 0.0, dth))
        .collect();
    let w_u = (0.5 * dth).cos();
    let w_v = (0.5 * phi_0).cos();

    for ch in 0..n_chunks {
        let th_a = (ch as f64) * dth;
        let th_b = if ch + 1 == n_chunks {
            turn
        } else {
            ((ch + 1) as f64) * dth
        };
        let th_m = 0.5 * (th_a + th_b);
        let st0 = ch * qs;
        for hemi in 0..2 {
            let (phi_a, phi_b, pole, is_south) = if hemi == 0 {
                (-phi_0, 0.0, s_pole, true)
            } else {
                (0.0, phi_0, n_pole, false)
            };
            let phi_m = 0.5 * (phi_a + phi_b);
            let mut pts = Vec::with_capacity(9);
            let mut wts = Vec::with_capacity(9);
            for &(phi, wv) in &[(phi_a, 1.0), (phi_m, w_v), (phi_b, 1.0)] {
                let (sp, cp) = phi.sin_cos();
                let z_pt = add(c_axial, scale(axis_u, r * sp / wv));
                for &(th, wu) in &[(th_a, 1.0), (th_m, w_u), (th_b, 1.0)] {
                    let er = rotate_dir(er0, axis_u, th);
                    let r_eff = d / wu + (r * cp) / (wu * wv);
                    pts.push(add(z_pt, scale(er, r_eff)));
                    wts.push(wu * wv);
                }
            }

            let mut verts = Vec::with_capacity(3 * qs + 2);
            let mut luv = Vec::with_capacity(3 * qs + 2);
            let (pole_at, depart) = if is_south {
                // Outward normal (+er) = dP/du (+et) x dP/dv (+ax_u) => CCW in (u, v)!
                // Loop: pole(v=0) -> u=1 edge (v: 0..1) -> eq(v=1, u: 1..0) -> u=0 edge (v: 1..0).
                verts.push(pole);
                luv.push([0.0, 0.0]);
                if ch + 1 == n_chunks {
                    for (idx, &v_vid) in b1_s_merid[n_lune].iter().enumerate() {
                        verts.push(v_vid);
                        luv.push([1.0, sec_bot_1_vs[idx]]);
                    }
                }
                for s in (0..=qs).rev() {
                    verts.push(eq_verts[st0 + s]);
                    luv.push([u_params[s], 1.0]);
                }
                if ch == 0 {
                    for (idx, &v_vid) in b0_s_merid[0].iter().enumerate().rev() {
                        verts.push(v_vid);
                        luv.push([0.0, sec_bot_0_vs[idx]]);
                    }
                }
                (0, [1.0, 0.0])
            } else {
                // North: phi in [0, phi_0] (v=0 is equator, v=1 is n_pole).
                // Outward normal (+er) = dP/du (+et) x dP/dv (+ax_u) => CCW in (u, v)!
                // Loop: eq(v=0, u: 0..1) -> u=1 edge (v: 0..1) -> pole(v=1) -> u=0 edge (v: 1..0).
                for s in 0..=qs {
                    verts.push(eq_verts[st0 + s]);
                    luv.push([u_params[s], 0.0]);
                }
                if ch + 1 == n_chunks {
                    for (idx, &v_vid) in b1_n_merid[n_lune].iter().enumerate().rev() {
                        verts.push(v_vid);
                        luv.push([1.0, sec_top_1_vs[idx]]);
                    }
                }
                let p_idx = verts.len();
                verts.push(pole);
                luv.push([1.0, 1.0]);
                if ch == 0 {
                    for (idx, &v_vid) in b0_n_merid[0].iter().enumerate() {
                        verts.push(v_vid);
                        luv.push([0.0, sec_top_0_vs[idx]]);
                    }
                }
                (p_idx, [0.0, 1.0])
            };
            let _ = depart;
            let depart_vec = if is_south { [1.0, 0.0] } else { [0.0, 1.0] };
            let geoms = vec![EdgeGeom::Spline; verts.len()];
            let net = RationalNet::from_parts_with_pole(
                2,
                2,
                bezier_knots(2),
                bezier_knots(2),
                pts,
                wts,
                luv,
                pole_at,
                depart_vec,
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle closed sector net"))?;
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }

    finalize_authored_k(k)
}

fn build_spindle_sector_lathe(
    c_axial: P3,
    er0: P3,
    _et0: P3,
    axis_u: P3,
    d: f64,
    r: f64,
    turn: f64,
) -> Result<LeafSolid, Cause> {
    let phi_0 = (-d / r).clamp(-1.0, 1.0).acos();
    let z_pole = (r * r - d * d).max(0.0).sqrt();
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_chunks = ((turn.abs() / quarter).ceil() as usize).max(1);
    let dth = turn / (n_chunks as f64);
    let qs = 8usize;
    let mut k = AuthoredK::default();
    let s_pole = k.vertex(sub(c_axial, scale(axis_u, z_pole)));
    let n_pole = k.vertex(add(c_axial, scale(axis_u, z_pole)));

    let mut eq_verts = Vec::with_capacity(n_chunks + 1);
    let mut bot_verts = Vec::with_capacity(n_chunks + 1);
    let mut top_verts = Vec::with_capacity(n_chunks + 1);
    // Use qs subdivisions per chunk along theta.
    let total_steps = n_chunks * qs;
    for st in 0..=total_steps {
        let th = if st == total_steps {
            turn
        } else {
            turn * (st as f64) / (total_steps as f64)
        };
        let er = rotate_dir(er0, axis_u, th);
        eq_verts.push(k.vertex(add(c_axial, scale(er, d + r))));
    }
    // Meridian boundary arcs at theta=0 and theta=turn (split into bot/top arcs for exact degree-2).
    let meridian_arc = |k: &mut AuthoredK, theta: f64, phi_a: f64, phi_b: f64| -> Vec<usize> {
        let er = rotate_dir(er0, axis_u, theta);
        (1..qs)
            .map(|s| {
                let phi = phi_a + (phi_b - phi_a) * (s as f64) / (qs as f64);
                let (sp, cp) = phi.sin_cos();
                k.vertex(add(
                    c_axial,
                    add(scale(er, d + r * cp), scale(axis_u, r * sp)),
                ))
            })
            .collect()
    };
    bot_verts.push(meridian_arc(&mut k, 0.0, -phi_0, 0.0));
    bot_verts.push(meridian_arc(&mut k, turn, -phi_0, 0.0));
    top_verts.push(meridian_arc(&mut k, 0.0, 0.0, phi_0));
    top_verts.push(meridian_arc(&mut k, turn, 0.0, phi_0));

    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * dth / (qs as f64), 0.0, dth))
        .collect();
    let w_u = (0.5 * dth).cos();
    let w_v = (0.5 * phi_0).cos();
    for ch in 0..n_chunks {
        let th_a = (ch as f64) * dth;
        let th_b = if ch + 1 == n_chunks {
            turn
        } else {
            ((ch + 1) as f64) * dth
        };
        let th_m = 0.5 * (th_a + th_b);
        for hemi in 0..2 {
            let (phi_a, phi_b, pole, is_south) = if hemi == 0 {
                (-phi_0, 0.0, s_pole, true)
            } else {
                (0.0, phi_0, n_pole, false)
            };
            let phi_m = 0.5 * (phi_a + phi_b);
            let mut pts = Vec::with_capacity(9);
            let mut wts = Vec::with_capacity(9);
            for &(phi, wv) in &[(phi_a, 1.0), (phi_m, w_v), (phi_b, 1.0)] {
                let (sp, cp) = phi.sin_cos();
                let z_pt = add(c_axial, scale(axis_u, r * sp / wv));
                for &(th, wu) in &[(th_a, 1.0), (th_m, w_u), (th_b, 1.0)] {
                    let er = rotate_dir(er0, axis_u, th);
                    let r_eff = d / wu + (r * cp) / (wu * wv);
                    pts.push(add(z_pt, scale(er, r_eff)));
                    wts.push(wu * wv);
                }
            }
            let st0 = ch * qs;
            if is_south {
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(pole);
                geoms.push(EdgeGeom::Spline);
                luv.push([1.0, 0.0]);
                for s in 0..=qs {
                    verts.push(eq_verts[st0 + s]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([u_params[s], 1.0]);
                }
                let net = RationalNet::from_parts_with_pole(
                    2,
                    2,
                    bezier_knots(2),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [0.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle sector south net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                for s in 0..=qs {
                    verts.push(eq_verts[st0 + s]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([u_params[s], 0.0]);
                }
                verts.push(pole);
                geoms.push(EdgeGeom::Spline);
                luv.push([1.0, 1.0]);
                let net = RationalNet::from_parts_with_pole(
                    2,
                    2,
                    bezier_knots(2),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    qs + 1,
                    [0.0, 1.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle sector north net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
        }
        let _ = (ch, &bot_verts, &top_verts);
    }
    let total = n_chunks * qs;
    let p_s = sub(c_axial, scale(axis_u, z_pole));
    let p_n = add(c_axial, scale(axis_u, z_pole));
    let p_eq0 = add(c_axial, scale(er0, d + r));
    let p_eq1 = add(c_axial, scale(rotate_dir(er0, axis_u, turn), d + r));
    let emit_tri_cap =
        |k: &mut AuthoredK, v_ids: [usize; 3], p_pts: [P3; 3]| -> Result<(), Cause> {
            let net = RationalNet::from_parts_with_pole(
                1,
                1,
                bezier_knots(1),
                bezier_knots(1),
                vec![p_pts[0], p_pts[0], p_pts[2], p_pts[1]],
                vec![1.0; 4],
                vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                0,
                [1.0, 0.0],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "spindle tri cap net"))?;
            k.face_with_net(
                &v_ids,
                &[EdgeGeom::Spline, EdgeGeom::Spline, EdgeGeom::Line],
                Some(net),
            );
            Ok(())
        };
    emit_tri_cap(&mut k, [s_pole, eq_verts[0], n_pole], [p_s, p_eq0, p_n])?;
    emit_tri_cap(&mut k, [n_pole, eq_verts[total], s_pole], [p_n, p_eq1, p_s])?;
    finalize_authored_k(k)
}

/// Helical sweep of a sphere `(center, radius)` along screw `(origin, axis_u, lead, turn_rad)`:
/// - When `kappa * r <= 1` and turns do not overlap: single closed `AuthoredK` (`ScrewSweep` of great circle + ingress/egress hemispheres).
/// - When `kappa * r > 1` or turns overlap (`ball-screwed-round-a-tight-helix`): truncates grazing disk at `x <= 1/kappa` (`D_seg`), sweeps non-overlapping chunks (`<= 90 deg`), and unions with `B(0)` and `B(turn_rad)`.
fn build_sphere_helical(
    center: P3,
    radius: f64,
    origin: P3,
    axis_u: P3,
    lead: f64,
    turn_rad: f64,
) -> Result<SolidSweepOutput, Cause> {
    if !(radius > 0.0
        && radius.is_finite()
        && lead.is_finite()
        && turn_rad.is_finite()
        && turn_rad != 0.0)
    {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid sphere helical sweep parameters",
        ));
    }
    let rel = sub(center, origin);
    let h = dot(rel, axis_u);
    let c_axial = add(origin, scale(axis_u, h));
    let radial = sub(rel, scale(axis_u, h));
    let rho = norm(radial);
    let pitch = std::f64::consts::TAU * lead.abs();
    let v_center = add(cross(axis_u, radial), scale(axis_u, lead));
    let v_len = norm(v_center);
    if !(v_len > 0.0) {
        return Err(refuse(
            RefusalKind::FrameSingular,
            "zero helical velocity at sphere center",
        ));
    }
    let tan_c = scale(v_center, 1.0 / v_len);
    let kappa = rho / (rho * rho + lead * lead);
    let turns_overlap = turn_rad.abs() > std::f64::consts::PI && pitch <= 2.0 * radius * 1.05;
    let focal_fold = kappa * radius >= 1.0 - TOL_REL_6;

    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();

    if !focal_fold && !turns_overlap {
        // Clean single-canal sphere helicoid with exact ingress/egress hemispheres.
        let (e1, e2) = orthonormal_basis(tan_c)
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "sphere grazing basis"))?;
        let (leaf, eta) = build_clean_ball_canal(
            center, radius, e1, e2, tan_c, origin, axis_u, lead, turn_rad,
        )?;
        record_fitted_grade(
            &mut grade,
            &mut residuals,
            "solid_sweep.ball_helicoid",
            eta,
            radius,
        );
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade,
            residuals,
        });
    }

    if focal_fold {
        if let Some(out) =
            build_tight_sphere_helical_single_leaf(center, radius, origin, axis_u, lead, turn_rad)?
        {
            return Ok(out);
        }
        if let Some(out) = build_tight_sphere_helical_multiturn_leaf(
            center, radius, origin, axis_u, lead, turn_rad,
        )? {
            return Ok(out);
        }
    }

    // Tight helix or overlapping turns: use non-folded D_seg chunks + start/end spheres.
    let er = if rho > 0.0 {
        scale(radial, 1.0 / rho)
    } else {
        orthonormal_basis(axis_u)
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis basis"))?
            .0
    };
    let e_inward = scale(er, -1.0);
    let e_binorm = unit(cross(tan_c, e_inward))
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "binormal basis"))?;

    let u_foc = if focal_fold {
        (1.0 / (kappa * radius)).clamp(-0.99, 0.99).acos()
    } else {
        0.0
    };
    let max_chunk_angle = std::f64::consts::PI;
    let n_chunks = ((turn_rad.abs() / max_chunk_angle).ceil() as usize).max(1);
    let chunk_dth = turn_rad / (n_chunks as f64);

    let mut leaves = Vec::with_capacity(n_chunks + 2);
    let b0 = build_exact_sphere_leaf(center, radius)?;
    let b1 = build_exact_sphere_leaf(screw_point(center, origin, axis_u, lead, turn_rad), radius)?;
    leaves.push(b0);
    leaves.push(b1);

    let mut worst_eta = 0.0_f64;
    for ch in 0..n_chunks {
        let th_a = (ch as f64) * chunk_dth;
        let th_b = if ch + 1 == n_chunks {
            turn_rad
        } else {
            ((ch + 1) as f64) * chunk_dth
        };
        let (chunk_leaf, eta) = build_ball_dseg_chunk(
            center, radius, e_inward, e_binorm, origin, axis_u, lead, th_a, th_b, u_foc,
        )?;
        worst_eta = worst_eta.max(eta);
        leaves.push(chunk_leaf);
    }
    let _ = c_axial;
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.tight_ball_helicoid",
        worst_eta,
        radius,
    );
    Ok(SolidSweepOutput {
        leaves,
        grade,
        residuals,
    })
}

/// Builds a single-leaf non-boolean `AuthoredK` solid for a tight-helix sphere
/// sweep (`kappa * radius >= 1`, `|turn_rad| <= pi`) where the start sphere `B_0`
/// and end sphere `B_1` intersect each other directly. Joins the focal-trimmed
/// canal `D_seg(s, t)` directly to the trimmed ingress/egress spherical caps
/// `B_0` and `B_1` along shared Chebyshev-5 boundaries and their `B_0 \cap B_1` arc.
fn build_tight_sphere_helical_single_leaf(
    center: P3,
    radius: f64,
    origin: P3,
    axis_u: P3,
    lead: f64,
    turn_rad: f64,
) -> Result<Option<SolidSweepOutput>, Cause> {
    let sgn_t = turn_rad.signum();
    let ax_eff = scale(axis_u, sgn_t);
    let lead_eff = lead * sgn_t;
    let turn = turn_rad.abs();

    let c0 = center;
    let c1 = screw_point(center, origin, ax_eff, lead_eff, turn);
    let d_centers = norm(sub(c1, c0));
    if !(d_centers > TOL_REL_6 * radius && d_centers < 2.0 * radius * (1.0 - TOL_REL_6)) {
        return Ok(None);
    }
    let rel = sub(center, origin);
    let radial = sub(rel, scale(axis_u, dot(rel, axis_u)));
    let rho = norm(radial);
    if !(rho > TOL_REL_6 * radius) {
        return Ok(None);
    }
    let v_center = add(cross(ax_eff, radial), scale(ax_eff, lead_eff));
    let v_len = norm(v_center);
    if !(v_len > TOL_REL_9 * radius) {
        return Ok(None);
    }
    let tan_c = scale(v_center, 1.0 / v_len);
    let er = scale(radial, 1.0 / rho);
    let e_inward = scale(er, -1.0);
    let eb = match unit(cross(tan_c, e_inward)) {
        Some(v) => v,
        None => return Ok(None),
    };
    let kappa = rho / (rho * rho + lead_eff * lead_eff);
    let cos_foc = 1.0 / (kappa * radius);
    if !(cos_foc > -0.99 && cos_foc < 1.0 - TOL_REL_6) {
        return Ok(None);
    }
    let u_foc = cos_foc.acos();
    let d1_at = |u: f64, t: f64| -> f64 {
        let (su, cu) = u.sin_cos();
        let p0 = add(
            c0,
            add(scale(e_inward, radius * cu), scale(eb, radius * su)),
        );
        let pt = screw_point(p0, origin, ax_eff, lead_eff, t);
        norm(sub(pt, c1)) - radius
    };
    if !(d1_at(u_foc, 0.0) < 0.0 && d1_at(std::f64::consts::PI, 0.0) > 0.0) {
        return Ok(None);
    }

    let u_hit = |t: f64| -> f64 {
        if t >= turn - TOL_REL_12 {
            return u_foc;
        }
        let mut lo = u_foc;
        let mut hi = std::f64::consts::PI;
        if d1_at(lo, t) >= 0.0 {
            return lo;
        }
        if d1_at(hi, t) <= 0.0 {
            return hi;
        }
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if d1_at(mid, t) < 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    };

    let ns = 12usize;
    let nt = 16usize;
    for it in 0..=nt {
        let t = turn * (it as f64) / (nt as f64);
        let ul = u_hit(t);
        let uh = std::f64::consts::TAU - u_hit(turn - t);
        if uh <= ul + TOL_REL_6 {
            return Ok(None);
        }
    }

    let dseg_eval = |s: f64, t: f64| -> P3 {
        let ul = u_hit(t);
        let uh = std::f64::consts::TAU - u_hit(turn - t);
        let u = ul + s * (uh - ul);
        let (su, cu) = u.sin_cos();
        let p0 = add(
            c0,
            add(scale(e_inward, radius * cu), scale(eb, radius * su)),
        );
        screw_point(p0, origin, ax_eff, lead_eff, t)
    };

    let (cheb_nodes, inv_b5) = cheb5_nodes_and_inv();
    let bern5_eval = |t: f64| -> [f64; 6] {
        let om = 1.0 - t;
        std::array::from_fn(|p| binom(5, p) * t.powi(p as i32) * om.powi((5 - p) as i32))
    };

    let mut k = AuthoredK::default();
    let mut gd = vec![vec![0usize; nt + 1]; ns + 1];
    for (is_i, col) in gd.iter_mut().enumerate() {
        let s = (is_i as f64) / (ns as f64);
        for (it, slot) in col.iter_mut().enumerate() {
            let t = if it == nt {
                turn
            } else {
                turn * (it as f64) / (nt as f64)
            };
            *slot = k.vertex(dseg_eval(s, t));
        }
    }

    let mut c_t0 = vec![[[0.0; 3]; 6]; ns];
    let mut c_t1 = vec![[[0.0; 3]; 6]; ns];
    let mut c_s0 = vec![[[0.0; 3]; 6]; nt];
    let mut c_s1 = vec![[[0.0; 3]; 6]; nt];
    let mut worst_eta = 0.0_f64;

    for is_i in 0..ns {
        let sa = (is_i as f64) / (ns as f64);
        let sb = ((is_i + 1) as f64) / (ns as f64);
        for it in 0..nt {
            let ta = turn * (it as f64) / (nt as f64);
            let tb = if it + 1 == nt {
                turn
            } else {
                turn * ((it + 1) as f64) / (nt as f64)
            };
            let mut g = [[[0.0; 3]; 6]; 6];
            for i in 0..6 {
                let s = sa + (sb - sa) * cheb_nodes[i];
                for j in 0..6 {
                    let t = ta + (tb - ta) * cheb_nodes[j];
                    g[i][j] = dseg_eval(s, t);
                }
            }
            let mut c_ctrl = [[[0.0; 3]; 6]; 6];
            for p in 0..6 {
                for q in 0..6 {
                    let mut acc = [0.0; 3];
                    for i in 0..6 {
                        for j in 0..6 {
                            acc = add(acc, scale(g[i][j], inv_b5[p][i] * inv_b5[q][j]));
                        }
                    }
                    c_ctrl[p][q] = acc;
                }
            }
            for &tu in &[0.19_f64, 0.5, 0.81] {
                let bu = bern5_eval(tu);
                for &tv in &[0.19_f64, 0.5, 0.81] {
                    let bv = bern5_eval(tv);
                    let mut approx = [0.0; 3];
                    for p in 0..6 {
                        for q in 0..6 {
                            approx = add(approx, scale(c_ctrl[p][q], bu[p] * bv[q]));
                        }
                    }
                    let exact = dseg_eval(sa + (sb - sa) * tu, ta + (tb - ta) * tv);
                    worst_eta = worst_eta.max(norm(sub(approx, exact)));
                }
            }
            if it == 0 {
                for p in 0..6 {
                    c_t0[is_i][p] = c_ctrl[p][0];
                }
            }
            if it + 1 == nt {
                for p in 0..6 {
                    c_t1[is_i][p] = c_ctrl[p][5];
                }
            }
            if is_i == 0 {
                for q in 0..6 {
                    c_s0[it][q] = c_ctrl[0][q];
                }
            }
            if is_i + 1 == ns {
                for q in 0..6 {
                    c_s1[it][q] = c_ctrl[5][q];
                }
            }

            let mut pts = Vec::with_capacity(36);
            for q in 0..6 {
                for p in 0..6 {
                    pts.push(c_ctrl[p][q]);
                }
            }
            let net = RationalNet::from_parts(
                5,
                5,
                bezier_knots(5),
                bezier_knots(5),
                pts,
                vec![1.0; 36],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "tight helix dseg net"))?;
            k.face_with_net(
                &[
                    gd[is_i][it],
                    gd[is_i + 1][it],
                    gd[is_i + 1][it + 1],
                    gd[is_i][it + 1],
                ],
                &[EdgeGeom::Spline; 4],
                Some(net),
            );
        }
    }

    // Intersection circle B_0 \cap B_1 from P_0 = gd[0][0] to Q_1 = gd[ns][nt].
    let p_0 = dseg_eval(0.0, 0.0);
    let q_1 = dseg_eval(1.0, turn);
    let mid_c = scale(add(c0, c1), 0.5);
    let n_pl = scale(sub(c1, c0), 1.0 / d_centers);
    let r_circ = (radius * radius - 0.25 * d_centers * d_centers).sqrt();
    let v_p0 = scale(sub(p_0, mid_c), 1.0 / r_circ);
    let v_b = cross(n_pl, v_p0);
    let v_q1 = scale(sub(q_1, mid_c), 1.0 / r_circ);
    let ang_raw = dot(v_q1, v_b).atan2(dot(v_q1, v_p0));
    let ang_alt = if ang_raw >= 0.0 {
        ang_raw - std::f64::consts::TAU
    } else {
        ang_raw + std::f64::consts::TAU
    };
    let circ_at = |ang: f64| -> P3 {
        let (sa, ca) = ang.sin_cos();
        add(
            mid_c,
            add(scale(v_p0, r_circ * ca), scale(v_b, r_circ * sa)),
        )
    };
    let c_mid_helix = screw_point(center, origin, ax_eff, lead_eff, 0.5 * turn);
    let ang_outer = if norm(sub(circ_at(0.5 * ang_raw), c_mid_helix))
        >= norm(sub(circ_at(0.5 * ang_alt), c_mid_helix))
    {
        ang_raw
    } else {
        ang_alt
    };
    let nc = ((ang_outer.abs() / (std::f64::consts::PI / 12.0)).ceil() as usize).max(6);
    let mut gc = Vec::with_capacity(nc + 1);
    gc.push(gd[0][0]);
    for ic in 1..nc {
        gc.push(k.vertex(circ_at(ang_outer * (ic as f64) / (nc as f64))));
    }
    gc.push(gd[ns][nt]);
    let mut c_circ = vec![[[0.0; 3]; 6]; nc];
    for (ic, ctrl) in c_circ.iter_mut().enumerate() {
        let a0 = ang_outer * (ic as f64) / (nc as f64);
        let a1 = ang_outer * ((ic + 1) as f64) / (nc as f64);
        let mut pts_6 = [[0.0; 3]; 6];
        for i in 0..6 {
            pts_6[i] = circ_at(a0 + (a1 - a0) * cheb_nodes[i]);
        }
        for p in 0..6 {
            let mut acc = [0.0; 3];
            for i in 0..6 {
                acc = add(acc, scale(pts_6[i], inv_b5[p][i]));
            }
            ctrl[p] = acc;
        }
    }

    let slerp_sphere = |c_cen: P3, v_pole_u: P3, edge_pt: P3, w: f64| -> P3 {
        let v_e = match unit(sub(edge_pt, c_cen)) {
            Some(v) => v,
            None => return edge_pt,
        };
        let th = dot(v_pole_u, v_e).clamp(-1.0, 1.0).acos();
        if th < TOL_REL_8 {
            let mix = add(scale(v_pole_u, 1.0 - w), scale(v_e, w));
            let u = unit(mix).unwrap_or(v_pole_u);
            return add(c_cen, scale(u, radius));
        }
        let s = th.sin();
        add(
            c_cen,
            scale(
                add(
                    scale(v_pole_u, ((1.0 - w) * th).sin() / s),
                    scale(v_e, (w * th).sin() / s),
                ),
                radius,
            ),
        )
    };
    let eval_bez5_1d = |ctrl: &[P3; 6], z: f64| -> P3 {
        let b = bern5_eval(z);
        let mut acc = [0.0; 3];
        for p in 0..6 {
            acc = add(acc, scale(ctrl[p], b[p]));
        }
        acc
    };

    let nw = 6usize;
    let mut emit_spherical_cap = |c_cen: P3,
                                  v_pole_u: P3,
                                  edges: &[(&[usize], &[[P3; 6]]); 3]|
     -> Result<(), Cause> {
        let p_pole = add(c_cen, scale(v_pole_u, radius));
        let v_pole = k.vertex(p_pole);
        // Build shared corner rays (from `v_pole` to each of the 3 edge-chain junctions).
        let mut corner_rays = Vec::with_capacity(3);
        for &(evids, ectrls) in edges {
            let c_pt = ectrls[0][0];
            let mut ray = Vec::with_capacity(nw + 1);
            ray.push(v_pole);
            for iw in 1..nw {
                ray.push(k.vertex(slerp_sphere(
                    c_cen,
                    v_pole_u,
                    c_pt,
                    (iw as f64) / (nw as f64),
                )));
            }
            ray.push(evids[0]);
            corner_rays.push(ray);
        }
        for (ei, &(evids, ectrls)) in edges.iter().enumerate() {
            let n_seg = ectrls.len();
            let ray_start = &corner_rays[ei];
            let ray_end = &corner_rays[(ei + 1) % 3];
            let mut grid = vec![vec![0usize; n_seg + 1]; nw + 1];
            for iw in 0..=nw {
                grid[iw][0] = ray_start[iw];
                grid[iw][n_seg] = ray_end[iw];
                for iz in 1..n_seg {
                    grid[iw][iz] = if iw == 0 {
                        v_pole
                    } else if iw == nw {
                        evids[iz]
                    } else {
                        k.vertex(slerp_sphere(
                            c_cen,
                            v_pole_u,
                            ectrls[iz][0],
                            (iw as f64) / (nw as f64),
                        ))
                    };
                }
            }
            for iz in 0..n_seg {
                for iw in 0..nw {
                    let wa = (iw as f64) / (nw as f64);
                    let wb = ((iw + 1) as f64) / (nw as f64);
                    let mut g = [[[0.0; 3]; 6]; 6];
                    for i in 0..6 {
                        let w = wa + (wb - wa) * cheb_nodes[i];
                        for j in 0..6 {
                            let c_pt = eval_bez5_1d(&ectrls[iz], cheb_nodes[j]);
                            g[i][j] = slerp_sphere(c_cen, v_pole_u, c_pt, w);
                        }
                    }
                    let mut c_ctrl = [[[0.0; 3]; 6]; 6];
                    for p in 0..6 {
                        for q in 0..6 {
                            let mut acc = [0.0; 3];
                            for i in 0..6 {
                                for j in 0..6 {
                                    acc = add(acc, scale(g[i][j], inv_b5[p][i] * inv_b5[q][j]));
                                }
                            }
                            c_ctrl[p][q] = acc;
                        }
                    }
                    if iw == 0 {
                        for q in 0..6 {
                            c_ctrl[0][q] = p_pole;
                        }
                    }
                    if iw + 1 == nw {
                        for q in 0..6 {
                            c_ctrl[5][q] = ectrls[iz][q];
                        }
                    }
                    for &tu in &[0.19_f64, 0.5, 0.81] {
                        let bu = bern5_eval(tu);
                        for &tv in &[0.19_f64, 0.5, 0.81] {
                            let bv = bern5_eval(tv);
                            let mut approx = [0.0; 3];
                            for p in 0..6 {
                                for q in 0..6 {
                                    approx = add(approx, scale(c_ctrl[p][q], bu[p] * bv[q]));
                                }
                            }
                            let c_ex = eval_bez5_1d(&ectrls[iz], tv);
                            let exact = slerp_sphere(c_cen, v_pole_u, c_ex, wa + (wb - wa) * tu);
                            worst_eta = worst_eta.max(norm(sub(approx, exact)));
                        }
                    }
                    let mut pts = Vec::with_capacity(36);
                    for q in 0..6 {
                        for p in 0..6 {
                            pts.push(c_ctrl[p][q]);
                        }
                    }
                    let wts = vec![1.0; 36];
                    if iw == 0 {
                        let net = RationalNet::from_parts_with_pole(
                            5,
                            5,
                            bezier_knots(5),
                            bezier_knots(5),
                            pts,
                            wts,
                            vec![[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]],
                            0,
                            [0.0, 0.0],
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "tight helix cap pole"))?;
                        k.face_with_net(
                            &[v_pole, grid[1][iz], grid[1][iz + 1]],
                            &[EdgeGeom::Spline; 3],
                            Some(net),
                        );
                    } else {
                        let net = RationalNet::from_parts(
                            5,
                            5,
                            bezier_knots(5),
                            bezier_knots(5),
                            pts,
                            wts,
                            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "tight helix cap quad"))?;
                        k.face_with_net(
                            &[
                                grid[iw][iz],
                                grid[iw + 1][iz],
                                grid[iw + 1][iz + 1],
                                grid[iw][iz + 1],
                            ],
                            &[EdgeGeom::Spline; 4],
                            Some(net),
                        );
                    }
                }
            }
        }
        Ok(())
    };

    let rev_ctrls = |src: &[[P3; 6]]| -> Vec<[P3; 6]> {
        src.iter()
            .rev()
            .map(|c| [c[5], c[4], c[3], c[2], c[1], c[0]])
            .collect()
    };

    // B_0 cap (edges: P1 -> P0 -> Q1 -> P1)
    let b0_e0_v: Vec<usize> = (0..=ns).rev().map(|is_i| gd[is_i][0]).collect();
    let b0_e0_c = rev_ctrls(&c_t0);
    let b0_e2_v: Vec<usize> = (0..=nt).rev().map(|it| gd[ns][it]).collect();
    let b0_e2_c = rev_ctrls(&c_s1);
    emit_spherical_cap(
        c0,
        scale(tan_c, -1.0),
        &[(&b0_e0_v, &b0_e0_c), (&gc, &c_circ), (&b0_e2_v, &b0_e2_c)],
    )?;

    // B_1 cap (edges: Q0 -> Q1 -> P0 -> Q0)
    let b1_e0_v: Vec<usize> = (0..=ns).map(|is_i| gd[is_i][nt]).collect();
    let b1_e1_v: Vec<usize> = gc.iter().copied().rev().collect();
    let b1_e1_c = rev_ctrls(&c_circ);
    let b1_e2_v: Vec<usize> = (0..=nt).map(|it| gd[0][it]).collect();
    emit_spherical_cap(
        c1,
        unit(rotate_dir(tan_c, ax_eff, turn)).unwrap_or(tan_c),
        &[(&b1_e0_v, &c_t1), (&b1_e1_v, &b1_e1_c), (&b1_e2_v, &c_s0)],
    )?;

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.tight_ball_helicoid_single_leaf",
        worst_eta,
        radius,
    );
    Ok(Some(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    }))
}

/// Builds a single-leaf non-boolean `AuthoredK` solid for a multi-turn tight-helix
/// sphere sweep (`kappa * radius >= 1`, `|turn_rad| > dt_star`) where adjacent
/// coils overlap along a helical crease curve `canal(u_star, t) == canal(TAU - u_star, t + dt_star)`.
fn build_tight_sphere_helical_multiturn_leaf(
    center: P3,
    radius: f64,
    origin: P3,
    axis_u: P3,
    lead: f64,
    turn_rad: f64,
) -> Result<Option<SolidSweepOutput>, Cause> {
    let sgn_t = turn_rad.signum();
    let ax_eff = scale(axis_u, sgn_t);
    let lead_eff = lead * sgn_t;
    let turn = turn_rad.abs();

    let rel = sub(center, origin);
    let h = dot(rel, axis_u);
    let radial = sub(rel, scale(axis_u, h));
    let rho = norm(radial);
    if !(rho > TOL_REL_6 * radius) {
        return Ok(None);
    }
    let er = scale(radial, 1.0 / rho);
    let e_inward = scale(er, -1.0);
    let e_phi = cross(ax_eff, er);
    let v_center = add(cross(ax_eff, radial), scale(ax_eff, lead_eff));
    let v_len = norm(v_center);
    if !(v_len > TOL_REL_9 * radius) {
        return Ok(None);
    }
    let tan_c = scale(v_center, 1.0 / v_len);
    let eb = match unit(cross(tan_c, e_inward)) {
        Some(v) => v,
        None => return Ok(None),
    };
    let kappa = rho / (rho * rho + lead_eff * lead_eff);
    let cos_foc = 1.0 / (kappa * radius);
    if !(cos_foc > -0.99 && cos_foc < 1.0 - TOL_REL_6) {
        return Ok(None);
    }
    let u_foc = cos_foc.acos();
    let lead_abs = lead_eff.abs();
    if lead_abs <= TOL_REL_9 * radius {
        return Ok(None);
    }

    // Solve `canal_pos(u_star, 0) == canal_pos(TAU - u_star, dt_star)` using positive lead_abs.
    let canal_pos_u0 = |u: f64| -> (f64, f64, f64) {
        let (su, cu) = u.sin_cos();
        let x = rho - radius * cu;
        let y = -(radius * lead_abs / v_len) * su;
        let z = (radius * rho / v_len) * su;
        let th = y.atan2(x);
        let dt = (std::f64::consts::TAU + 2.0 * th).rem_euclid(std::f64::consts::TAU);
        (dt, z, 2.0 * z - lead_abs * dt)
    };
    let mut lo_u = u_foc + TOL_REL_9;
    let mut hi_u = std::f64::consts::PI - TOL_REL_9;
    let (_, _, f_lo) = canal_pos_u0(lo_u);
    let (_, _, f_hi) = canal_pos_u0(hi_u);
    if !(f_lo < 0.0 && f_hi > 0.0) {
        return Ok(None);
    }
    for _ in 0..64 {
        let mid = 0.5 * (lo_u + hi_u);
        if canal_pos_u0(mid).2 < 0.0 {
            lo_u = mid;
        } else {
            hi_u = mid;
        }
    }
    let u_b = 0.5 * (lo_u + hi_u);
    let dt_star = canal_pos_u0(u_b).0;
    if !(dt_star > TOL_REL_4 && turn > dt_star + TOL_REL_4) {
        return Ok(None);
    }
    if dt_star >= std::f64::consts::TAU - TOL_REL_6 {
        return Ok(None);
    }

    let c0 = center;
    let c1 = screw_point(center, origin, ax_eff, lead_eff, turn);
    let canal = |u: f64, t: f64| -> P3 {
        let (su, cu) = u.sin_cos();
        let p0 = add(
            c0,
            add(scale(e_inward, radius * cu), scale(eb, radius * su)),
        );
        screw_point(p0, origin, ax_eff, lead_eff, t)
    };
    let dist0_minus_r = |u: f64, t: f64| -> f64 { norm(sub(canal(u, t), c0)) - radius };

    // Build period-tiled t-grid so every t in [0, turn - dt_star] aligns with t + dt_star in [dt_star, turn].
    let n_turns = (turn / dt_star).floor() as usize;
    let rem = turn - (n_turns as f64) * dt_star;
    let n_a = if rem > TOL_REL_4 * dt_star {
        ((rem / (dt_star / 32.0)).ceil() as usize).max(2)
    } else {
        0
    };
    let b_len = dt_star - rem;
    let n_b = if b_len > TOL_REL_4 * dt_star {
        ((b_len / (dt_star / 32.0)).ceil() as usize).max(2)
    } else {
        0
    };
    let stride = n_a + n_b;
    if stride == 0 {
        return Ok(None);
    }
    let mut t_grid = Vec::with_capacity(n_turns * stride + n_a + 1);
    for k_i in 0..=n_turns {
        let base = (k_i as f64) * dt_star;
        if n_a > 0 {
            for ia in 0..n_a {
                t_grid.push(base + rem * (ia as f64) / (n_a as f64));
            }
        }
        if k_i < n_turns {
            if n_b > 0 {
                for ib in 0..n_b {
                    t_grid.push(base + rem + b_len * (ib as f64) / (n_b as f64));
                }
            } else {
                t_grid.push(base + rem);
            }
        }
    }
    t_grid.push(turn);
    let nt = t_grid.len() - 1;
    if nt <= stride {
        return Ok(None);
    }

    // Solve monotonic intersection boundary u_hi_b(t) for B(0) \cap D_seg(t) over t in [0, dt_star],
    // where for positive lead_eff `u_hi(0) = TAU - u_foc` drops to `u_hi(dt_star) = TAU - u_b`.
    let lead_pos = lead_eff >= 0.0;
    let mut u_edge0_pts = vec![0.0_f64; stride + 1];
    u_edge0_pts[0] = if lead_pos {
        std::f64::consts::TAU - u_foc
    } else {
        u_foc
    };
    u_edge0_pts[stride] = if lead_pos {
        std::f64::consts::TAU - u_b
    } else {
        u_b
    };
    for it in 1..stride {
        let t = t_grid[it];
        let prev = u_edge0_pts[it - 1];
        if lead_pos {
            let mut lo = std::f64::consts::TAU - u_b;
            let mut hi = prev;
            if dist0_minus_r(lo, t) < 0.0 || dist0_minus_r(hi, t) > 0.0 {
                return Ok(None);
            }
            for _ in 0..56 {
                let mid = 0.5 * (lo + hi);
                if dist0_minus_r(mid, t) > 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            u_edge0_pts[it] = 0.5 * (lo + hi);
        } else {
            let mut lo = prev;
            let mut hi = u_b;
            if dist0_minus_r(lo, t) > 0.0 || dist0_minus_r(hi, t) < 0.0 {
                return Ok(None);
            }
            for _ in 0..56 {
                let mid = 0.5 * (lo + hi);
                if dist0_minus_r(mid, t) < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            u_edge0_pts[it] = 0.5 * (lo + hi);
        }
    }

    // Continuous piecewise-interpolated upper/lower u limits on t in [0, turn].
    let u_cap_hi = |t: f64| -> f64 {
        if !lead_pos {
            if t <= turn - dt_star {
                return std::f64::consts::TAU - u_b;
            }
            let dist1 = |u: f64| -> f64 { norm(sub(canal(u, t), c1)) - radius };
            let mut lo = std::f64::consts::TAU - u_b;
            let mut hi = std::f64::consts::TAU - u_foc;
            if dist1(lo) >= 0.0 && dist1(hi) <= 0.0 {
                for _ in 0..56 {
                    let mid = 0.5 * (lo + hi);
                    if dist1(mid) > 0.0 {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                return 0.5 * (lo + hi);
            }
            return std::f64::consts::TAU - u_b;
        }
        if t >= dt_star {
            return std::f64::consts::TAU - u_b;
        }
        if t <= 0.0 {
            return std::f64::consts::TAU - u_foc;
        }
        let lo = std::f64::consts::TAU - u_b;
        let mut hi = std::f64::consts::TAU - u_foc;
        let mut lo_mut = lo;
        let mut found_neg = dist0_minus_r(hi, t) <= 0.0;
        if !found_neg {
            // Find bracket where dist0 <= 0 by scanning [lo, hi]
            for j in 1..=32 {
                let uq = lo + (hi - lo) * (j as f64) / 32.0;
                if dist0_minus_r(uq, t) <= 0.0 {
                    hi = uq;
                    found_neg = true;
                    break;
                }
            }
            if !found_neg {
                return lo;
            }
        }
        for _ in 0..56 {
            let mid = 0.5 * (lo_mut + hi);
            if dist0_minus_r(mid, t) > 0.0 {
                lo_mut = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo_mut + hi)
    };
    let u_cap_lo = |t: f64| -> f64 {
        if lead_pos {
            if t <= turn - dt_star {
                return u_b;
            }
            if t >= turn {
                return u_foc;
            }
            let dist1 = |u: f64| -> f64 { norm(sub(canal(u, t), c1)) - radius };
            let mut lo = u_foc;
            let mut hi = u_b;
            if dist1(lo) > 0.0 {
                for j in 1..=32 {
                    let uq = lo + (hi - lo) * (j as f64) / 32.0;
                    if dist1(uq) <= 0.0 {
                        lo = uq;
                        break;
                    }
                }
            }
            for _ in 0..56 {
                let mid = 0.5 * (lo + hi);
                if dist1(mid) < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        } else {
            if t >= dt_star {
                return u_b;
            }
            if t <= 0.0 {
                return u_foc;
            }
            let mut lo = u_foc;
            let mut hi = u_b;
            if dist0_minus_r(lo, t) > 0.0 {
                for j in 1..=32 {
                    let uq = lo + (hi - lo) * (j as f64) / 32.0;
                    if dist0_minus_r(uq, t) <= 0.0 {
                        lo = uq;
                        break;
                    }
                }
            }
            for _ in 0..56 {
                let mid = 0.5 * (lo + hi);
                if dist0_minus_r(mid, t) < 0.0 {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            0.5 * (lo + hi)
        }
    };

    let dseg_eval = |s: f64, t: f64| -> P3 {
        let ul = u_cap_lo(t);
        let uh = u_cap_hi(t);
        canal(ul + s * (uh - ul), t)
    };

    let (cheb_nodes, inv_b5) = cheb5_nodes_and_inv();
    let bern5_eval = |t: f64| -> [f64; 6] {
        let om = 1.0 - t;
        std::array::from_fn(|p| binom(5, p) * t.powi(p as i32) * om.powi((5 - p) as i32))
    };
    let ns = 12usize;
    let mut k = AuthoredK::default();
    let mut gd = vec![vec![0usize; nt + 1]; ns + 1];
    for (it, &t) in t_grid.iter().enumerate() {
        for is_i in 0..=ns {
            let s = (is_i as f64) / (ns as f64);
            // Share vertex along helical self-intersection seam:
            // for lead_pos: gd[ns][it + stride] (at u = TAU - u_b, t + dt_star) == gd[0][it] (at u = u_b, t)!
            // for !lead_pos: gd[0][it + stride] (at u = u_b, t + dt_star) == gd[ns][it] (at u = TAU - u_b, t)!
            let shared_vid = if lead_pos {
                if is_i == ns && it >= stride {
                    Some(gd[0][it - stride])
                } else {
                    None
                }
            } else if is_i == 0 && it >= stride {
                Some(gd[ns][it - stride])
            } else {
                None
            };
            gd[is_i][it] = if let Some(vid) = shared_vid {
                vid
            } else {
                k.vertex(dseg_eval(s, t))
            };
        }
    }

    let mut c_t0 = vec![[[0.0; 3]; 6]; ns];
    let mut c_t1 = vec![[[0.0; 3]; 6]; ns];
    let mut c_s0 = vec![[[0.0; 3]; 6]; nt];
    let mut c_s1 = vec![[[0.0; 3]; 6]; nt];
    let mut worst_eta = 0.0_f64;

    for is_i in 0..ns {
        let sa = (is_i as f64) / (ns as f64);
        let sb = ((is_i + 1) as f64) / (ns as f64);
        for it in 0..nt {
            let ta = t_grid[it];
            let tb = t_grid[it + 1];
            let mut g = [[[0.0; 3]; 6]; 6];
            for i in 0..6 {
                let s = sa + (sb - sa) * cheb_nodes[i];
                for j in 0..6 {
                    let t = ta + (tb - ta) * cheb_nodes[j];
                    g[i][j] = dseg_eval(s, t);
                }
            }
            let mut c_ctrl = [[[0.0; 3]; 6]; 6];
            for p in 0..6 {
                for q in 0..6 {
                    let mut acc = [0.0; 3];
                    for i in 0..6 {
                        for j in 0..6 {
                            acc = add(acc, scale(g[i][j], inv_b5[p][i] * inv_b5[q][j]));
                        }
                    }
                    c_ctrl[p][q] = acc;
                }
            }
            for &tu in &[0.19_f64, 0.5, 0.81] {
                let bu = bern5_eval(tu);
                for &tv in &[0.19_f64, 0.5, 0.81] {
                    let bv = bern5_eval(tv);
                    let mut approx = [0.0; 3];
                    for p in 0..6 {
                        for q in 0..6 {
                            approx = add(approx, scale(c_ctrl[p][q], bu[p] * bv[q]));
                        }
                    }
                    let exact = dseg_eval(sa + (sb - sa) * tu, ta + (tb - ta) * tv);
                    worst_eta = worst_eta.max(norm(sub(approx, exact)));
                }
            }
            if it == 0 {
                for p in 0..6 {
                    c_t0[is_i][p] = c_ctrl[p][0];
                }
            }
            if it + 1 == nt {
                for p in 0..6 {
                    c_t1[is_i][p] = c_ctrl[p][5];
                }
            }
            if is_i == 0 {
                for q in 0..6 {
                    c_s0[it][q] = c_ctrl[0][q];
                }
            }
            if is_i + 1 == ns {
                for q in 0..6 {
                    c_s1[it][q] = c_ctrl[5][q];
                }
            }

            let mut pts = Vec::with_capacity(36);
            for q in 0..6 {
                for p in 0..6 {
                    pts.push(c_ctrl[p][q]);
                }
            }
            let net = RationalNet::from_parts(
                5,
                5,
                bezier_knots(5),
                bezier_knots(5),
                pts,
                vec![1.0; 36],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "tight helix multiturn dseg net"))?;
            k.face_with_net(
                &[
                    gd[is_i][it],
                    gd[is_i + 1][it],
                    gd[is_i + 1][it + 1],
                    gd[is_i][it + 1],
                ],
                &[EdgeGeom::Spline; 4],
                Some(net),
            );
        }
    }

    let slerp_sphere = |c_cen: P3, v_pole_u: P3, edge_pt: P3, w: f64| -> P3 {
        let v_e = match unit(sub(edge_pt, c_cen)) {
            Some(v) => v,
            None => return edge_pt,
        };
        let th = dot(v_pole_u, v_e).clamp(-1.0, 1.0).acos();
        if th < TOL_REL_8 {
            let mix = add(scale(v_pole_u, 1.0 - w), scale(v_e, w));
            let u = unit(mix).unwrap_or(v_pole_u);
            return add(c_cen, scale(u, radius));
        }
        let s = th.sin();
        add(
            c_cen,
            scale(
                add(
                    scale(v_pole_u, ((1.0 - w) * th).sin() / s),
                    scale(v_e, (w * th).sin() / s),
                ),
                radius,
            ),
        )
    };
    let eval_bez5_1d = |ctrl: &[P3; 6], z: f64| -> P3 {
        let b = bern5_eval(z);
        let mut acc = [0.0; 3];
        for p in 0..6 {
            acc = add(acc, scale(ctrl[p], b[p]));
        }
        acc
    };

    let nw = 6usize;
    let mut emit_spherical_cap_2 = |c_cen: P3,
                                    edges: &[(&[usize], &[[P3; 6]]); 2]|
     -> Result<(), Cause> {
        let mut dir_sum = [0.0_f64; 3];
        for &(_, ectrls) in edges {
            for ctrl in ectrls {
                if let Some(d) = unit(sub(ctrl[0], c_cen)) {
                    dir_sum = add(dir_sum, d);
                }
            }
        }
        let v_pole_u = unit(dir_sum).unwrap_or(scale(tan_c, -1.0));
        let p_pole = add(c_cen, scale(v_pole_u, radius));
        let v_pole = k.vertex(p_pole);
        let mut corner_rays = Vec::with_capacity(2);
        for &(evids, ectrls) in edges {
            let c_pt = ectrls[0][0];
            let mut ray = Vec::with_capacity(nw + 1);
            ray.push(v_pole);
            for iw in 1..nw {
                ray.push(k.vertex(slerp_sphere(
                    c_cen,
                    v_pole_u,
                    c_pt,
                    (iw as f64) / (nw as f64),
                )));
            }
            ray.push(evids[0]);
            corner_rays.push(ray);
        }
        for (ei, &(evids, ectrls)) in edges.iter().enumerate() {
            let n_seg = ectrls.len();
            let ray_start = &corner_rays[ei];
            let ray_end = &corner_rays[(ei + 1) % 2];
            let mut grid = vec![vec![0usize; n_seg + 1]; nw + 1];
            for iw in 0..=nw {
                grid[iw][0] = ray_start[iw];
                grid[iw][n_seg] = ray_end[iw];
                for iz in 1..n_seg {
                    grid[iw][iz] = if iw == 0 {
                        v_pole
                    } else if iw == nw {
                        evids[iz]
                    } else {
                        k.vertex(slerp_sphere(
                            c_cen,
                            v_pole_u,
                            ectrls[iz][0],
                            (iw as f64) / (nw as f64),
                        ))
                    };
                }
            }
            for iz in 0..n_seg {
                for iw in 0..nw {
                    let wa = (iw as f64) / (nw as f64);
                    let wb = ((iw + 1) as f64) / (nw as f64);
                    let mut g = [[[0.0; 3]; 6]; 6];
                    for i in 0..6 {
                        let w = wa + (wb - wa) * cheb_nodes[i];
                        for j in 0..6 {
                            let c_pt = eval_bez5_1d(&ectrls[iz], cheb_nodes[j]);
                            g[i][j] = slerp_sphere(c_cen, v_pole_u, c_pt, w);
                        }
                    }
                    let mut c_ctrl = [[[0.0; 3]; 6]; 6];
                    for p in 0..6 {
                        for q in 0..6 {
                            let mut acc = [0.0; 3];
                            for i in 0..6 {
                                for j in 0..6 {
                                    acc = add(acc, scale(g[i][j], inv_b5[p][i] * inv_b5[q][j]));
                                }
                            }
                            c_ctrl[p][q] = acc;
                        }
                    }
                    if iw == 0 {
                        for q in 0..6 {
                            c_ctrl[0][q] = p_pole;
                        }
                    }
                    if iw + 1 == nw {
                        for q in 0..6 {
                            c_ctrl[5][q] = ectrls[iz][q];
                        }
                    }
                    for &tu in &[0.19_f64, 0.5, 0.81] {
                        let bu = bern5_eval(tu);
                        for &tv in &[0.19_f64, 0.5, 0.81] {
                            let bv = bern5_eval(tv);
                            let mut approx = [0.0; 3];
                            for p in 0..6 {
                                for q in 0..6 {
                                    approx = add(approx, scale(c_ctrl[p][q], bu[p] * bv[q]));
                                }
                            }
                            let c_ex = eval_bez5_1d(&ectrls[iz], tv);
                            let exact = slerp_sphere(c_cen, v_pole_u, c_ex, wa + (wb - wa) * tu);
                            worst_eta = worst_eta.max(norm(sub(approx, exact)));
                        }
                    }
                    let mut pts = Vec::with_capacity(36);
                    for q in 0..6 {
                        for p in 0..6 {
                            pts.push(c_ctrl[p][q]);
                        }
                    }
                    let wts = vec![1.0; 36];
                    if iw == 0 {
                        let net = RationalNet::from_parts_with_pole(
                            5,
                            5,
                            bezier_knots(5),
                            bezier_knots(5),
                            pts,
                            wts,
                            vec![[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]],
                            0,
                            [0.0, 0.0],
                        )
                        .ok_or_else(|| {
                            refuse(RefusalKind::Conditioning, "tight multiturn cap pole")
                        })?;
                        k.face_with_net(
                            &[v_pole, grid[1][iz], grid[1][iz + 1]],
                            &[EdgeGeom::Spline; 3],
                            Some(net),
                        );
                    } else {
                        let net = RationalNet::from_parts(
                            5,
                            5,
                            bezier_knots(5),
                            bezier_knots(5),
                            pts,
                            wts,
                            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        )
                        .ok_or_else(|| {
                            refuse(RefusalKind::Conditioning, "tight multiturn cap quad")
                        })?;
                        k.face_with_net(
                            &[
                                grid[iw][iz],
                                grid[iw + 1][iz],
                                grid[iw + 1][iz + 1],
                                grid[iw][iz + 1],
                            ],
                            &[EdgeGeom::Spline; 4],
                            Some(net),
                        );
                    }
                }
            }
        }
        Ok(())
    };

    let rev_ctrls = |src: &[[P3; 6]]| -> Vec<[P3; 6]> {
        src.iter()
            .rev()
            .map(|c| [c[5], c[4], c[3], c[2], c[1], c[0]])
            .collect()
    };

    let b0_e0_v: Vec<usize> = (0..=ns).rev().map(|is_i| gd[is_i][0]).collect();
    let b0_e0_c = rev_ctrls(&c_t0);
    if lead_pos {
        let b0_e1_v: Vec<usize> = (0..=stride).rev().map(|it| gd[ns][it]).collect();
        let b0_e1_c = rev_ctrls(&c_s1[0..stride]);
        emit_spherical_cap_2(c0, &[(&b0_e0_v, &b0_e0_c), (&b0_e1_v, &b0_e1_c)])?;

        let b1_e0_v: Vec<usize> = (0..=ns).map(|is_i| gd[is_i][nt]).collect();
        let b1_e1_v: Vec<usize> = ((nt - stride)..=nt).map(|it| gd[0][it]).collect();
        emit_spherical_cap_2(
            c1,
            &[(&b1_e0_v, &c_t1), (&b1_e1_v, &c_s0[(nt - stride)..nt])],
        )?;
    } else {
        let b0_e1_v: Vec<usize> = (0..=stride).map(|it| gd[0][it]).collect();
        emit_spherical_cap_2(c0, &[(&b0_e0_v, &b0_e0_c), (&b0_e1_v, &c_s0[0..stride])])?;

        let b1_e0_v: Vec<usize> = (0..=ns).map(|is_i| gd[is_i][nt]).collect();
        let b1_e1_v: Vec<usize> = ((nt - stride)..=nt).rev().map(|it| gd[ns][it]).collect();
        let b1_e1_c = rev_ctrls(&c_s1[(nt - stride)..nt]);
        emit_spherical_cap_2(c1, &[(&b1_e0_v, &c_t1), (&b1_e1_v, &b1_e1_c)])?;
    }
    let _ = e_phi;

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.tight_ball_helicoid_multiturn",
        worst_eta,
        radius,
    );
    Ok(Some(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    }))
}

#[allow(clippy::too_many_arguments)]
fn build_clean_ball_canal(
    center: P3,
    radius: f64,
    e1: P3,
    e2: P3,
    tan_c: P3,
    origin: P3,
    axis_u: P3,
    lead: f64,
    turn_rad: f64,
) -> Result<(LeafSolid, f64), Cause> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_bands = (turn_rad.abs() / quarter).ceil().max(1.0) as usize;
    let band_dth = turn_rad / (n_bands as f64);
    let d_cent = sub(center, origin);
    let r_cent = norm(sub(d_cent, scale(axis_u, dot(d_cent, axis_u))));
    let max_rad = r_cent + radius;
    let min_r = if r_cent > 0.0 {
        radius.min(r_cent)
    } else {
        radius
    };
    let (sub_spans, eta) = quintic_span_count(max_rad, band_dth, min_r);
    let qs = 8usize;
    let ring_n = 4 * qs;
    let total_stations = n_bands * sub_spans;

    let mut k = AuthoredK::default();
    let mut rings = Vec::with_capacity(total_stations + 1);
    for st in 0..=total_stations {
        let th = if st == total_stations {
            turn_rad
        } else {
            turn_rad * (st as f64) / (total_stations as f64)
        };
        let ring: Vec<usize> = (0..ring_n)
            .map(|i| {
                let u = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let (su, cu) = u.sin_cos();
                let p0 = add(center, add(scale(e1, radius * cu), scale(e2, radius * su)));
                k.vertex(screw_point(p0, origin, axis_u, lead, th))
            })
            .collect();
        rings.push(ring);
    }

    let flip_canal = turn_rad < 0.0;
    for b in 0..n_bands {
        let s0 = b * sub_spans;
        let th_a = (b as f64) * band_dth;
        let th_b = if b + 1 == n_bands {
            turn_rad
        } else {
            ((b + 1) as f64) * band_dth
        };
        let step_th = (th_b - th_a) / (sub_spans as f64);
        for sub in 0..sub_spans {
            let st0 = s0 + sub;
            let st1 = st0 + 1;
            let th0 = th_a + (sub as f64) * step_th;
            let th1 = if sub + 1 == sub_spans {
                th_b
            } else {
                th_a + ((sub + 1) as f64) * step_th
            };
            for q in 0..4 {
                let u_a = (q as f64) * quarter;
                let curve = CurvePatch1D::circular_arc(
                    center,
                    e1,
                    e2,
                    radius,
                    radius,
                    u_a,
                    u_a + quarter,
                    qs,
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball canal arc"))?
                .transformed(|p| screw_point(p, origin, axis_u, lead, th0));
                let net = screw_curve_net(&curve, origin, axis_u, lead, 0.0, th1 - th0, 1)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball canal helicoid net"))?;
                let (r_lo, r_hi) = if flip_canal { (st1, st0) } else { (st0, st1) };
                let mut verts = Vec::with_capacity(2 * (qs + 1));
                let mut geoms = Vec::with_capacity(2 * (qs + 1));
                for i in 0..=qs {
                    verts.push(rings[r_lo][(q * qs + i) % ring_n]);
                    geoms.push(EdgeGeom::Spline);
                }
                for i in (0..=qs).rev() {
                    verts.push(rings[r_hi][(q * qs + i) % ring_n]);
                    geoms.push(EdgeGeom::Spline);
                }
                k.face_with_net(&verts, &geoms, Some(net));
            }
        }
    }

    // Ingress hemisphere (-tan_c at theta=0) and egress hemisphere (+tan_c at theta=turn_rad).
    let sgn = turn_rad.signum();
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let w_q = (0.5 * quarter).cos();
    let emit_hemi =
        |k: &mut AuthoredK, theta: f64, ring: &[usize], dir_sign: f64| -> Result<(), Cause> {
            let c = screw_point(center, origin, axis_u, lead, theta);
            let ax1 = rotate_dir(e1, axis_u, theta);
            let ax2 = rotate_dir(e2, axis_u, theta);
            let dir = scale(rotate_dir(tan_c, axis_u, theta), dir_sign);
            let pole = k.vertex(add(c, scale(dir, radius)));
            for q in 0..4 {
                let ua = (q as f64) * quarter;
                let um = ua + 0.5 * quarter;
                let ub = ua + quarter;
                let mut pts = Vec::with_capacity(9);
                let mut wts = Vec::with_capacity(9);
                for &(psi, wv) in &[(0.0_f64, 1.0), (0.5 * quarter, w_q), (quarter, 1.0)] {
                    let (sp, cp) = psi.sin_cos();
                    let z_pt = add(c, scale(dir, radius * sp / wv));
                    let rad = radius * cp / wv;
                    for &(u, wu) in &[(ua, 1.0), (um, w_q), (ub, 1.0)] {
                        let (su, cu) = u.sin_cos();
                        let re = rad / wu;
                        pts.push(add(z_pt, add(scale(ax1, re * cu), scale(ax2, re * su))));
                        wts.push(wu * wv);
                    }
                }
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                let (pole_at, depart) = if dir_sign > 0.0 {
                    for s in 0..=qs {
                        verts.push(ring[(q * qs + s) % ring_n]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([u_params[s], 0.0]);
                    }
                    verts.push(pole);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([1.0, 1.0]);
                    (qs + 1, [0.0, 1.0])
                } else {
                    verts.push(pole);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([0.0, 1.0]);
                    for s in (0..=qs).rev() {
                        verts.push(ring[(q * qs + s) % ring_n]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([u_params[s], 0.0]);
                    }
                    (0, [1.0, 1.0])
                };
                let net = RationalNet::from_parts_with_pole(
                    2,
                    2,
                    bezier_knots(2),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    pole_at,
                    depart,
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball canal hemi net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
            Ok(())
        };
    emit_hemi(&mut k, 0.0, &rings[0], -sgn)?;
    emit_hemi(&mut k, turn_rad, &rings[total_stations], sgn)?;
    let leaf = finalize_authored_k(k)?;
    Ok((leaf, eta))
}

#[allow(clippy::too_many_arguments)]
fn build_ball_dseg_chunk(
    center: P3,
    radius: f64,
    e1: P3,
    e2: P3,
    origin: P3,
    axis_u: P3,
    lead: f64,
    th_a: f64,
    th_b: f64,
    u_foc: f64,
) -> Result<(LeafSolid, f64), Cause> {
    let d_cent = sub(center, origin);
    let r_cent = norm(sub(d_cent, scale(axis_u, dot(d_cent, axis_u))));
    let max_rad = r_cent + radius;
    let min_r = if r_cent > 0.0 {
        radius.min(r_cent)
    } else {
        radius
    };
    let span_th = th_b - th_a;
    let (sub_spans, eta) = quintic_span_count(max_rad, span_th, min_r);
    let arc_total = std::f64::consts::TAU - 2.0 * u_foc;
    let n_arc_chunks = ((arc_total / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let arc_d = arc_total / (n_arc_chunks as f64);
    let qs = 6usize;

    let has_chord = u_foc > TOL_REL_9;
    let mut k = AuthoredK::default();
    let mut ring_verts = Vec::with_capacity(sub_spans + 1);
    let ring_count = if has_chord {
        n_arc_chunks * qs + 1
    } else {
        n_arc_chunks * qs
    };
    for st in 0..=sub_spans {
        let th = if st == sub_spans {
            th_b
        } else {
            th_a + span_th * (st as f64) / (sub_spans as f64)
        };
        let mut row = Vec::with_capacity(ring_count);
        for c in 0..n_arc_chunks {
            let ua = u_foc + (c as f64) * arc_d;
            let count = if has_chord && c + 1 == n_arc_chunks {
                qs + 1
            } else {
                qs
            };
            for s in 0..count {
                let u = ua + arc_d * (s as f64) / (qs as f64);
                let (su, cu) = u.sin_cos();
                let p0 = add(center, add(scale(e1, radius * cu), scale(e2, radius * su)));
                row.push(k.vertex(screw_point(p0, origin, axis_u, lead, th)));
            }
        }
        ring_verts.push(row);
    }

    // Single-span `(2, 5)` Bezier arc helicoid strips per `(c, st)` for carrier compatibility.
    for st in 0..sub_spans {
        let th0 = th_a + span_th * (st as f64) / (sub_spans as f64);
        let th1 = if st + 1 == sub_spans {
            th_b
        } else {
            th_a + span_th * ((st + 1) as f64) / (sub_spans as f64)
        };
        for c in 0..n_arc_chunks {
            let ua = u_foc + (c as f64) * arc_d;
            let curve =
                CurvePatch1D::circular_arc(center, e1, e2, radius, radius, ua, ua + arc_d, qs)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "D_seg arc"))?
                    .transformed(|p| screw_point(p, origin, axis_u, lead, th0));
            let net = screw_curve_net(&curve, origin, axis_u, lead, 0.0, th1 - th0, 1)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "D_seg helicoid"))?;
            let mut verts = Vec::with_capacity(2 * (qs + 1));
            let mut geoms = Vec::with_capacity(2 * (qs + 1));
            for s in 0..=qs {
                verts.push(ring_verts[st][(c * qs + s) % ring_count]);
                geoms.push(EdgeGeom::Spline);
            }
            for s in (0..=qs).rev() {
                verts.push(ring_verts[st + 1][(c * qs + s) % ring_count]);
                geoms.push(EdgeGeom::Spline);
            }
            k.face_with_net(&verts, &geoms, Some(net));
        }

        // Single-span `(1, 5)` Bezier chord helicoid wall closing u_end -> u_start (when u_foc > 0).
        if has_chord {
            let p_a0 = add(
                center,
                add(
                    scale(e1, radius * (std::f64::consts::TAU - u_foc).cos()),
                    scale(e2, radius * (std::f64::consts::TAU - u_foc).sin()),
                ),
            );
            let p_b0 = add(
                center,
                add(
                    scale(e1, radius * u_foc.cos()),
                    scale(e2, radius * u_foc.sin()),
                ),
            );
            let chord_curve = CurvePatch1D::line(p_a0, p_b0)
                .transformed(|p| screw_point(p, origin, axis_u, lead, th0));
            let chord_net = screw_curve_net(&chord_curve, origin, axis_u, lead, 0.0, th1 - th0, 1)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "D_seg chord net"))?;
            let verts = vec![
                ring_verts[st][ring_count - 1],
                ring_verts[st][0],
                ring_verts[st + 1][0],
                ring_verts[st + 1][ring_count - 1],
            ];
            let geoms = vec![
                EdgeGeom::Spline,
                EdgeGeom::Spline,
                EdgeGeom::Spline,
                EdgeGeom::Spline,
            ];
            k.face_with_net(&verts, &geoms, Some(chord_net));
        }
    }

    // Carried planar end caps at th_a and th_b (RationalNet + Spline tags for R2-R6).
    let mut cap_curves = Vec::with_capacity(n_arc_chunks + 1);
    for c in 0..n_arc_chunks {
        let ua = u_foc + (c as f64) * arc_d;
        cap_curves.push(
            CurvePatch1D::circular_arc(center, e1, e2, radius, radius, ua, ua + arc_d, qs)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "D_seg cap arc"))?,
        );
    }
    if has_chord {
        let p_a0 = add(
            center,
            add(
                scale(e1, radius * (std::f64::consts::TAU - u_foc).cos()),
                scale(e2, radius * (std::f64::consts::TAU - u_foc).sin()),
            ),
        );
        let p_b0 = add(
            center,
            add(
                scale(e1, radius * u_foc.cos()),
                scale(e2, radius * u_foc.sin()),
            ),
        );
        cap_curves.push(CurvePatch1D::line(p_a0, p_b0));
    }
    emit_carried_ring_cap_tagged(
        &mut k,
        &cap_curves,
        &ring_verts[0],
        |p| screw_point(p, origin, axis_u, lead, th_a),
        true,
        true,
    )?;
    emit_carried_ring_cap_tagged(
        &mut k,
        &cap_curves,
        &ring_verts[sub_spans],
        |p| screw_point(p, origin, axis_u, lead, th_b),
        false,
        true,
    )?;
    let leaf = finalize_authored_k(k)?;
    Ok((leaf, eta))
}

// ---------------------------------------------------------------------------
// Polyhedral Sweeps (Box, Oriented Box, Convex Polyhedron)
// ---------------------------------------------------------------------------

struct PolyRep {
    verts: Vec<P3>,
    faces: Vec<Vec<usize>>,
    normals: Vec<P3>,
}

fn poly_from_box(
    center: P3,
    he: [f64; 3],
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
) -> Result<PolyRep, Cause> {
    if he.iter().any(|h| !h.is_finite() || *h <= 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "box half-extents must be positive and finite",
        ));
    }
    let ux = unit(x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box x_dir singular"))?;
    let uy = unit(y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box y_dir singular"))?;
    let uz = unit(z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box z_dir singular"))?;
    let pt = |sx: f64, sy: f64, sz: f64| -> P3 {
        add(
            center,
            add(
                scale(ux, sx * he[0]),
                add(scale(uy, sy * he[1]), scale(uz, sz * he[2])),
            ),
        )
    };
    let verts = vec![
        pt(-1.0, -1.0, -1.0),
        pt(1.0, -1.0, -1.0),
        pt(1.0, 1.0, -1.0),
        pt(-1.0, 1.0, -1.0),
        pt(-1.0, -1.0, 1.0),
        pt(1.0, -1.0, 1.0),
        pt(1.0, 1.0, 1.0),
        pt(-1.0, 1.0, 1.0),
    ];
    let raw_faces = vec![
        vec![0, 3, 2, 1],
        vec![4, 5, 6, 7],
        vec![0, 1, 5, 4],
        vec![1, 2, 6, 5],
        vec![2, 3, 7, 6],
        vec![3, 0, 4, 7],
    ];
    poly_from_raw(verts, raw_faces)
}

fn poly_from_raw(verts: Vec<P3>, mut faces: Vec<Vec<usize>>) -> Result<PolyRep, Cause> {
    if verts.is_empty() || faces.len() < 4 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "polyhedron requires >= 4 faces",
        ));
    }
    let mut cent = [0.0; 3];
    for &v in &verts {
        if !v.iter().all(|c| c.is_finite()) {
            return Err(refuse(RefusalKind::NonFinite, "non-finite poly vertex"));
        }
        cent = add(cent, v);
    }
    cent = scale(cent, 1.0 / (verts.len() as f64));
    let mut normals = Vec::with_capacity(faces.len());
    for f in &mut faces {
        if f.len() < 3 {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "polyhedron face has < 3 vertices",
            ));
        }
        let mut fc = [0.0; 3];
        let mut n = [0.0; 3];
        for i in 0..f.len() {
            let a = verts[f[i]];
            let b = verts[f[(i + 1) % f.len()]];
            fc = add(fc, a);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        fc = scale(fc, 1.0 / (f.len() as f64));
        let mut nu = unit(n).ok_or_else(|| {
            refuse(
                RefusalKind::ProfileCollapse,
                "degenerate polyhedron face normal",
            )
        })?;
        if dot(nu, sub(fc, cent)) < 0.0 {
            f.reverse();
            nu = scale(nu, -1.0);
        }
        normals.push(nu);
    }
    Ok(PolyRep {
        verts,
        faces,
        normals,
    })
}

fn poly_scale(poly: &PolyRep) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &v in &poly.verts {
        for ax in 0..3 {
            lo[ax] = lo[ax].min(v[ax]);
            hi[ax] = hi[ax].max(v[ax]);
        }
    }
    ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2))
        .sqrt()
        .max(f64::MIN_POSITIVE)
}

/// Clips a convex 3D polygon `poly` (ordered vertex coords) by `phi(x) <= 0`
/// and `phi(x) >= 0`, returning `(in_verts, out_verts)` where each entry is
/// `(coord, Option<orig_edge_key_and_param>)`.
fn split_polygon_by_affine<F: Fn(P3) -> f64>(
    verts: &[P3],
    vert_ids: &[usize],
    phi: F,
    tol: f64,
    edge_splits: &mut BTreeMap<(usize, usize), Vec<(f64, P3)>>,
) -> (Vec<P3>, Vec<P3>) {
    let n = verts.len();
    let vals: Vec<f64> = verts.iter().map(|&p| phi(p)).collect();
    let mut in_poly = Vec::new();
    let mut out_poly = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let (vi, vj) = (vert_ids[i], vert_ids[j]);
        let (pi, pj) = (verts[i], verts[j]);
        let (fi, fj) = (vals[i], vals[j]);
        if fi <= tol {
            in_poly.push(pi);
        }
        if fi >= -tol {
            out_poly.push(pi);
        }
        if (fi > tol && fj < -tol) || (fi < -tol && fj > tol) {
            let t = (fi / (fi - fj)).clamp(0.0, 1.0);
            let pm = add(pi, scale(sub(pj, pi), t));
            in_poly.push(pm);
            out_poly.push(pm);
            if vi < vj {
                edge_splits.entry((vi, vj)).or_default().push((t, pm));
            } else {
                edge_splits.entry((vj, vi)).or_default().push((1.0 - t, pm));
            }
        }
    }
    (in_poly, out_poly)
}

fn build_polyhedral_translation(poly: &PolyRep, delta: P3) -> Result<SolidSweepOutput, Cause> {
    let d_len = norm(delta);
    if !(d_len > 0.0 && d_len.is_finite()) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "zero translation delta",
        ));
    }
    let d_u = scale(delta, 1.0 / d_len);
    let scale_p = poly_scale(poly);
    let tol = TOL_REL_11; // dimensionless normal dot threshold

    // Classify faces: -1 ingress, +1 egress, 0 coplanar (phi == 0).
    let f_cls: Vec<i8> = poly
        .normals
        .iter()
        .map(|&n| {
            let d = dot(n, d_u);
            if d < -tol {
                -1
            } else if d > tol {
                1
            } else {
                0
            }
        })
        .collect();

    // Build edge -> incident faces map deterministically (BTreeMap).
    let mut edge_faces: BTreeMap<(usize, usize), Vec<(usize, usize, usize)>> = BTreeMap::new();
    for (fi, f) in poly.faces.iter().enumerate() {
        for i in 0..f.len() {
            let a = f[i];
            let b = f[(i + 1) % f.len()];
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push((fi, a, b));
        }
    }

    let mut k = AuthoredK::default();
    let v0: Vec<usize> = poly.verts.iter().map(|&p| k.vertex(p)).collect();
    let v1: Vec<usize> = poly
        .verts
        .iter()
        .map(|&p| k.vertex(add(p, delta)))
        .collect();

    for (fi, f) in poly.faces.iter().enumerate() {
        match f_cls[fi] {
            -1 => {
                let lp: Vec<usize> = f.iter().map(|&i| v0[i]).collect();
                k.face(&lp, &vec![EdgeGeom::Line; lp.len()]);
            }
            1 => {
                let lp: Vec<usize> = f.iter().map(|&i| v1[i]).collect();
                k.face(&lp, &vec![EdgeGeom::Line; lp.len()]);
            }
            _ => {
                // Coplanar face: compute exact 2D convex shadow of F(0) U F(1)
                // using original vertex indices so shared edges match identically!
                let n_f = poly.normals[fi];
                let (e1, e2) = orthonormal_basis(n_f).ok_or_else(|| {
                    refuse(RefusalKind::FrameSingular, "coplanar face normal singular")
                })?;
                let origin_f = poly.verts[f[0]];
                let proj2 = |p: P3| -> (f64, f64) {
                    let r = sub(p, origin_f);
                    (dot(r, e1), dot(r, e2))
                };
                // Collect vertices of F(0) and F(1) with their K vertex ids.
                let mut pts: Vec<((f64, f64), usize)> = Vec::with_capacity(2 * f.len());
                for &vi in f {
                    pts.push((proj2(poly.verts[vi]), v0[vi]));
                    pts.push((proj2(add(poly.verts[vi], delta)), v1[vi]));
                }
                // Andrew's monotone chain keeping all boundary collinear vertices!
                // Sort deterministically by (x, y, vid).
                pts.sort_by(|a, b| {
                    a.0.0
                        .total_cmp(&b.0.0)
                        .then_with(|| a.0.1.total_cmp(&b.0.1))
                        .then_with(|| a.1.cmp(&b.1))
                });
                let cross2 = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| -> f64 {
                    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
                };
                let c_tol = -TOL_REL_11 * scale_p * scale_p;
                let mut lower: Vec<((f64, f64), usize)> = Vec::new();
                for &item in &pts {
                    while lower.len() >= 2
                        && cross2(lower[lower.len() - 2].0, lower[lower.len() - 1].0, item.0)
                            < c_tol
                    {
                        lower.pop();
                    }
                    lower.push(item);
                }
                let mut upper: Vec<((f64, f64), usize)> = Vec::new();
                for &item in pts.iter().rev() {
                    while upper.len() >= 2
                        && cross2(upper[upper.len() - 2].0, upper[upper.len() - 1].0, item.0)
                            < c_tol
                    {
                        upper.pop();
                    }
                    upper.push(item);
                }
                let mut hull = Vec::with_capacity(lower.len() + upper.len());
                if lower.len() > 1 {
                    hull.extend(lower[..lower.len() - 1].iter().map(|x| x.1));
                }
                if upper.len() > 1 {
                    hull.extend(upper[..upper.len() - 1].iter().map(|x| x.1));
                }
                if hull.len() >= 3 {
                    k.face(&hull, &vec![EdgeGeom::Line; hull.len()]);
                }
            }
        }
    }

    // Add swept parallelogram faces for every silhouette edge between ingress (-1) and egress (+1).
    for (_key, uses) in &edge_faces {
        if uses.len() != 2 {
            continue;
        }
        let (f0, a0, b0) = uses[0];
        let (f1, _, _) = uses[1];
        if (f_cls[f0] == -1 && f_cls[f1] == 1) || (f_cls[f0] == 1 && f_cls[f1] == -1) {
            let (sa, sb) = if f_cls[f0] == -1 { (b0, a0) } else { (a0, b0) };
            k.face(&[v0[sa], v0[sb], v1[sb], v1[sa]], &[EdgeGeom::Line; 4]);
        }
    }

    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

/// Builds a swept polyhedron under rotation or helical screw using exact affine
/// grazing-line clipping (`Phi_f <= 0`), deterministic shared-edge splitting,
/// boundary-loop extraction, and exact degree-`(1,2)` rotation / bounded
/// degree-`(1,5)` helicoid strips.
fn build_polyhedral_rot_or_screw(
    poly: &PolyRep,
    origin: P3,
    axis_u: P3,
    lead: f64,
    turn_rad: f64,
    is_helical: bool,
) -> Result<SolidSweepOutput, Cause> {
    if !(turn_rad.is_finite() && turn_rad != 0.0 && lead.is_finite()) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid rotational/helical turn",
        ));
    }
    let scale_p = poly_scale(poly);
    let full_rot = !is_helical && (turn_rad.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;

    if full_rot {
        return build_polyhedral_full_revolution(poly, origin, axis_u, scale_p);
    }

    // Check axial span for helical turn-overlap chunking.
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    let mut r_max = 0.0_f64;
    for &v in &poly.verts {
        let d = sub(v, origin);
        let z = dot(d, axis_u);
        let r = norm(sub(d, scale(axis_u, z)));
        z_min = z_min.min(z);
        z_max = z_max.max(z);
        r_max = r_max.max(r);
    }
    let pitch = std::f64::consts::TAU * lead.abs();
    let needs_chunking =
        is_helical && turn_rad.abs() > std::f64::consts::PI && pitch <= (z_max - z_min) * 1.05;
    let max_chunk = if needs_chunking {
        std::f64::consts::FRAC_PI_2
    } else {
        turn_rad.abs()
    };
    let n_chunks = ((turn_rad.abs() / max_chunk).ceil() as usize).max(1);
    let chunk_dth = turn_rad / (n_chunks as f64);

    let vel = |x: P3| -> P3 {
        let base = add(cross(axis_u, sub(x, origin)), scale(axis_u, lead));
        if turn_rad >= 0.0 {
            base
        } else {
            scale(base, -1.0)
        }
    };
    let v_ref = r_max.max(lead.abs()).max(scale_p);
    let phi_tol = TOL_REL_11 * v_ref;

    // 1. Collect grazing-line split points on every original edge across all faces.
    let mut edge_splits: BTreeMap<(usize, usize), Vec<(f64, P3)>> = BTreeMap::new();
    let mut face_in_raw: Vec<Vec<P3>> = Vec::with_capacity(poly.faces.len());
    let mut face_out_raw: Vec<Vec<P3>> = Vec::with_capacity(poly.faces.len());
    for (fi, f) in poly.faces.iter().enumerate() {
        let n_f = poly.normals[fi];
        let f_pts: Vec<P3> = f.iter().map(|&vi| poly.verts[vi]).collect();
        let (in_p, out_p) =
            split_polygon_by_affine(&f_pts, f, |p| dot(n_f, vel(p)), phi_tol, &mut edge_splits);
        face_in_raw.push(in_p);
        face_out_raw.push(out_p);
    }

    // 2. Build canonical refined vertex pool: original vertices + deduplicated edge splits.
    let mut pts_pool: Vec<P3> = poly.verts.clone();
    let mut edge_chain: BTreeMap<(usize, usize), Vec<(f64, usize)>> = BTreeMap::new();
    for (key, mut list) in edge_splits {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut chain = Vec::new();
        for (t, p) in list {
            if t <= TOL_REL_11 || t >= 1.0 - TOL_REL_11 {
                continue;
            }
            if chain
                .last()
                .is_some_and(|&(prev_t, _): &(f64, usize)| (t - prev_t).abs() <= TOL_REL_10)
            {
                continue;
            }
            let vid = pts_pool.len();
            pts_pool.push(p);
            chain.push((t, vid));
        }
        if !chain.is_empty() {
            edge_chain.insert(key, chain);
        }
    }

    // Helper: insert shared interior vertices from `edge_chain` along original edges,
    // and split each original face along `Phi_f == 0` using the refined vertex ids!
    let mut grazing_pt_ids: BTreeMap<(i64, i64, i64), usize> = BTreeMap::new();
    let key_pt = |p: P3| -> (i64, i64, i64) {
        let inv = 1.0e9 / scale_p;
        (
            (p[0] * inv).round() as i64,
            (p[1] * inv).round() as i64,
            (p[2] * inv).round() as i64,
        )
    };
    for (idx, &p) in pts_pool.iter().enumerate() {
        grazing_pt_ids.insert(key_pt(p), idx);
    }
    fn intern_pool_pt(pts_pool: &mut Vec<P3>, snap: f64, p: P3) -> usize {
        // Check exact match against existing pool within 10^-10 * scale_p first.
        let mut best: Option<(f64, usize)> = None;
        for (idx, &q) in pts_pool.iter().enumerate() {
            let d = norm(sub(p, q));
            if d <= snap && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, idx));
            }
        }
        if let Some((_, idx)) = best {
            return idx;
        }
        let id = pts_pool.len();
        pts_pool.push(p);
        id
    }
    let _ = &grazing_pt_ids;

    // Build refined vertex loops for every original face (including all edge splits from adjacent faces).
    let mut refined_faces: Vec<Vec<usize>> = Vec::with_capacity(poly.faces.len());
    for f in &poly.faces {
        let mut rf = Vec::with_capacity(f.len() * 2);
        for i in 0..f.len() {
            let a = f[i];
            let b = f[(i + 1) % f.len()];
            rf.push(a);
            if a < b {
                if let Some(ch) = edge_chain.get(&(a, b)) {
                    for &(_, vid) in ch {
                        rf.push(vid);
                    }
                }
            } else if let Some(ch) = edge_chain.get(&(b, a)) {
                for &(_, vid) in ch.iter().rev() {
                    rf.push(vid);
                }
            }
        }
        refined_faces.push(rf);
    }

    // Now split each refined face into ingress (<= 0) and egress (>= 0) vertex id loops.
    let mut in_loops: Vec<Vec<usize>> = Vec::new();
    let mut out_loops: Vec<Vec<usize>> = Vec::new();
    for (fi, rf) in refined_faces.iter().enumerate() {
        let n_f = poly.normals[fi];
        let vals: Vec<f64> = rf.iter().map(|&vi| dot(n_f, vel(pts_pool[vi]))).collect();
        let mut in_ids = Vec::new();
        let mut out_ids = Vec::new();
        let m = rf.len();
        for i in 0..m {
            let j = (i + 1) % m;
            let (vi, vj) = (rf[i], rf[j]);
            let (fi_v, fj_v) = (vals[i], vals[j]);
            if fi_v <= phi_tol {
                in_ids.push(vi);
            }
            if fi_v >= -phi_tol {
                out_ids.push(vi);
            }
            if (fi_v > phi_tol && fj_v < -phi_tol) || (fi_v < -phi_tol && fj_v > phi_tol) {
                let t = (fi_v / (fi_v - fj_v)).clamp(0.0, 1.0);
                let pm = add(pts_pool[vi], scale(sub(pts_pool[vj], pts_pool[vi]), t));
                let mid_id = intern_pool_pt(&mut pts_pool, TOL_REL_10 * scale_p, pm);
                in_ids.push(mid_id);
                out_ids.push(mid_id);
            }
        }
        in_ids.dedup();
        if in_ids.len() > 1 && in_ids.first() == in_ids.last() {
            in_ids.pop();
        }
        out_ids.dedup();
        if out_ids.len() > 1 && out_ids.first() == out_ids.last() {
            out_ids.pop();
        }
        if in_ids.len() >= 3 {
            in_loops.push(in_ids);
        }
        if out_ids.len() >= 3 {
            out_loops.push(out_ids);
        }
    }
    let _ = (&face_in_raw, &face_out_raw);

    // Extract boundary directed half-edges of `in_loops` (edges used once, not paired oppositely).
    let mut half_edge_counts: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for lp in &in_loops {
        for i in 0..lp.len() {
            let a = lp[i];
            let b = lp[(i + 1) % lp.len()];
            *half_edge_counts.entry((a, b)).or_insert(0) += 1;
        }
    }
    let mut silhouette_edges: Vec<(usize, usize)> = Vec::new();
    for (&(a, b), &cnt) in &half_edge_counts {
        let rev = half_edge_counts.get(&(b, a)).copied().unwrap_or(0);
        if cnt > rev {
            silhouette_edges.push((a, b));
        }
    }

    let mut leaves = Vec::with_capacity(n_chunks);
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();

    for ch in 0..n_chunks {
        let th_a = (ch as f64) * chunk_dth;
        let th_b = if ch + 1 == n_chunks {
            turn_rad
        } else {
            ((ch + 1) as f64) * chunk_dth
        };
        let span_th = th_b - th_a;
        let quarter = std::f64::consts::FRAC_PI_2;
        let n_secs = ((span_th.abs() / quarter).ceil() as usize).max(1);
        let sec_dth = span_th / (n_secs as f64);

        let (sub_spans, eta) = if is_helical {
            quintic_span_count(r_max, sec_dth, r_max.min(scale_p))
        } else {
            (1, 0.0)
        };
        if is_helical {
            record_fitted_grade(
                &mut grade,
                &mut residuals,
                "solid_sweep.poly_helicoid",
                eta,
                r_max.min(scale_p),
            );
        }

        let mut k = AuthoredK::default();
        let total_st = n_secs * sub_spans;
        let mut st_vids: Vec<Vec<usize>> = Vec::with_capacity(total_st + 1);
        for st in 0..=total_st {
            let th = if st == total_st {
                th_b
            } else {
                th_a + span_th * (st as f64) / (total_st as f64)
            };
            let vids: Vec<usize> = pts_pool
                .iter()
                .map(|&p| {
                    let q = if is_helical {
                        screw_point(p, origin, axis_u, lead, th)
                    } else {
                        rotate_point(p, origin, axis_u, th)
                    };
                    k.vertex(q)
                })
                .collect();
            st_vids.push(vids);
        }

        let emit_poly_cap = |k: &mut AuthoredK, lp: &[usize], st_row: &[usize], th_cap: f64| {
            let verts: Vec<usize> = lp.iter().map(|&vi| st_row[vi]).collect();
            if is_helical {
                let pts: Vec<P3> = lp
                    .iter()
                    .map(|&vi| screw_point(pts_pool[vi], origin, axis_u, lead, th_cap))
                    .collect();
                let net_opt = if pts.len() == 4 {
                    RationalNet::from_parts(
                        1,
                        1,
                        bezier_knots(1),
                        bezier_knots(1),
                        vec![pts[0], pts[1], pts[3], pts[2]],
                        vec![1.0; 4],
                        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                    )
                } else if pts.len() == 3 {
                    RationalNet::from_parts_with_pole(
                        1,
                        1,
                        bezier_knots(1),
                        bezier_knots(1),
                        vec![pts[0], pts[0], pts[2], pts[1]],
                        vec![1.0; 4],
                        vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                        0,
                        [1.0, 0.0],
                    )
                } else {
                    None
                };
                if let Some(net) = net_opt {
                    k.face_with_net(&verts, &vec![EdgeGeom::Spline; verts.len()], Some(net));
                } else {
                    let _ = emit_planar_spline_face(
                        k,
                        &verts,
                        &pts,
                        &vec![EdgeGeom::Spline; verts.len()],
                    );
                }
            } else {
                k.face(&verts, &vec![EdgeGeom::Line; verts.len()]);
            }
        };

        // Ingress cap faces at th_a.
        for lp in &in_loops {
            emit_poly_cap(&mut k, lp, &st_vids[0], th_a);
        }
        // Egress cap faces at th_b.
        for lp in &out_loops {
            emit_poly_cap(&mut k, lp, &st_vids[total_st], th_b);
        }

        // Swept wall strips for each silhouette edge (a -> b).
        for &(a, b) in &silhouette_edges {
            for sec in 0..n_secs {
                let s0 = sec * sub_spans;
                let s1 = (sec + 1) * sub_spans;
                let sa = th_a + (sec as f64) * sec_dth;
                let sb = if sec + 1 == n_secs {
                    th_b
                } else {
                    th_a + ((sec + 1) as f64) * sec_dth
                };
                if is_helical {
                    let step_th = (sb - sa) / (sub_spans as f64);
                    for st in s0..s1 {
                        let st_rel = st - s0;
                        let th0 = sa + (st_rel as f64) * step_th;
                        let th1 = if st + 1 == s1 {
                            sb
                        } else {
                            sa + ((st_rel + 1) as f64) * step_th
                        };
                        let pa = screw_point(pts_pool[a], origin, axis_u, lead, th0);
                        let pb = screw_point(pts_pool[b], origin, axis_u, lead, th0);
                        let curve = CurvePatch1D::line(pb, pa);
                        let net = screw_curve_net(&curve, origin, axis_u, lead, 0.0, th1 - th0, 1)
                            .ok_or_else(|| {
                                refuse(RefusalKind::Conditioning, "poly silhouette wall net")
                            })?;
                        k.face_with_net(
                            &[
                                st_vids[st][b],
                                st_vids[st][a],
                                st_vids[st + 1][a],
                                st_vids[st + 1][b],
                            ],
                            &[EdgeGeom::Spline; 4],
                            Some(net),
                        );
                    }
                } else {
                    let pa = rotate_point(pts_pool[a], origin, axis_u, sa);
                    let pb = rotate_point(pts_pool[b], origin, axis_u, sa);
                    let curve = CurvePatch1D::line(pb, pa);
                    let v_samples = vec![0.0, 1.0];
                    let net = revolve_curve_net(&curve, origin, axis_u, 0.0, sb - sa, &v_samples)
                        .ok_or_else(|| {
                        refuse(RefusalKind::Conditioning, "poly silhouette wall net")
                    })?;
                    let mut verts = Vec::with_capacity(2 * sub_spans + 2);
                    let mut geoms = Vec::with_capacity(2 * sub_spans + 2);
                    verts.push(st_vids[s0][b]);
                    geoms.push(EdgeGeom::Line);
                    verts.push(st_vids[s0][a]);
                    geoms.push(EdgeGeom::Circle);
                    for st in (s0 + 1)..s1 {
                        verts.push(st_vids[st][a]);
                        geoms.push(EdgeGeom::Circle);
                    }
                    verts.push(st_vids[s1][a]);
                    geoms.push(EdgeGeom::Line);
                    verts.push(st_vids[s1][b]);
                    geoms.push(EdgeGeom::Circle);
                    for st in ((s0 + 1)..s1).rev() {
                        verts.push(st_vids[st][b]);
                        geoms.push(EdgeGeom::Circle);
                    }
                    k.face_with_net(&verts, &geoms, Some(net));
                }
            }
        }
        leaves.push(finalize_authored_k(k)?);
    }

    Ok(SolidSweepOutput {
        leaves,
        grade,
        residuals,
    })
}

/// Exact non-self-intersecting 1-leaf `Certified` solid for pure rotation around
/// `(origin, axis_u)` of an axially aligned box `[x_in, x_out] x [-hy, hy] x [z_lo, z_hi]`
/// when `x_in > 0` and `2 * alpha_out < |turn| < TAU`.
#[allow(clippy::too_many_arguments)]
fn try_build_axial_box_rotation(
    center: P3,
    he: [f64; 3],
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
    origin: P3,
    axis_u: P3,
    angle_rad: f64,
) -> Result<Option<SolidSweepOutput>, Cause> {
    if !(angle_rad.is_finite() && angle_rad != 0.0) {
        return Ok(None);
    }
    let scale_b = he[0].max(he[1]).max(he[2]);
    if !(scale_b > 0.0 && he[0] > 0.0 && he[1] > 0.0 && he[2] > 0.0) {
        return Ok(None);
    }
    let bx = match unit(x_dir) {
        Some(v) => v,
        None => return Ok(None),
    };
    let by = match unit(y_dir) {
        Some(v) => v,
        None => return Ok(None),
    };
    let bz = match unit(z_dir) {
        Some(v) => v,
        None => return Ok(None),
    };
    if dot(bz, axis_u).abs() < 1.0 - TOL_REL_8 {
        return Ok(None);
    }
    let full_rot = (angle_rad.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;
    if full_rot {
        return Ok(None);
    }

    let sgn = angle_rad.signum();
    let ax_eff = scale(axis_u, sgn);
    let turn = angle_rad.abs();

    let c_rel = sub(center, origin);
    let h_c = dot(c_rel, ax_eff);
    let rad_vec = sub(c_rel, scale(ax_eff, h_c));
    let d_rad = norm(rad_vec);
    if d_rad <= TOL_REL_6 * scale_b {
        return Ok(None);
    }
    let er = scale(rad_vec, 1.0 / d_rad);
    let et = cross(ax_eff, er);
    let (hx_rad, hy) =
        if dot(bx, er).abs() >= 1.0 - TOL_REL_8 && dot(by, et).abs() >= 1.0 - TOL_REL_8 {
            (he[0], he[1])
        } else if dot(by, er).abs() >= 1.0 - TOL_REL_8 && dot(bx, et).abs() >= 1.0 - TOL_REL_8 {
            (he[1], he[0])
        } else {
            return Ok(None);
        };

    let x_in = d_rad - hx_rad;
    let x_out = d_rad + hx_rad;
    if x_in <= TOL_REL_6 * hx_rad || hy <= TOL_REL_6 * hx_rad {
        return Ok(None);
    }
    let alpha_out = (hy / x_out).atan();
    let r_out = x_out.hypot(hy);
    if turn <= 2.0 * alpha_out + TOL_REL_6
        || turn >= std::f64::consts::TAU - 2.0 * alpha_out - TOL_REL_6
    {
        return Ok(None);
    }

    let z_lo = h_c - he[2];
    let z_hi = h_c + he[2];
    let pt = |x: f64, y: f64, z: f64, th: f64| -> P3 {
        let p0 = add(
            origin,
            add(scale(er, x), add(scale(et, y), scale(ax_eff, z))),
        );
        rotate_point(p0, origin, ax_eff, th)
    };
    let pt_r = |r: f64, th: f64, z: f64| -> P3 {
        let (st, ct) = th.sin_cos();
        add(
            origin,
            add(scale(er, r * ct), add(scale(et, r * st), scale(ax_eff, z))),
        )
    };

    let quarter = std::f64::consts::FRAC_PI_2;
    let qs = 8usize;
    let n_mid = ((turn / quarter).ceil() as usize).max(1);
    let dth_mid = turn / (n_mid as f64);

    let mut k = AuthoredK::default();

    // Inner cylinder rim (0..turn) and outer cylinder rim (-alpha_out .. turn + alpha_out).
    let mut in_bot = Vec::with_capacity(n_mid * qs + 1);
    let mut in_top = Vec::with_capacity(n_mid * qs + 1);
    for st in 0..=(n_mid * qs) {
        let th = turn * (st as f64) / ((n_mid * qs) as f64);
        in_bot.push(k.vertex(pt_r(x_in, th, z_lo)));
        in_top.push(k.vertex(pt_r(x_in, th, z_hi)));
    }
    let mut arc0_bot = Vec::with_capacity(qs + 1);
    let mut arc0_top = Vec::with_capacity(qs + 1);
    for s in 0..=qs {
        let th = -alpha_out * (1.0 - (s as f64) / (qs as f64));
        arc0_bot.push(k.vertex(pt_r(r_out, th, z_lo)));
        arc0_top.push(k.vertex(pt_r(r_out, th, z_hi)));
    }
    let mut arc_mid_bot = Vec::with_capacity(n_mid * qs + 1);
    let mut arc_mid_top = Vec::with_capacity(n_mid * qs + 1);
    arc_mid_bot.push(arc0_bot[qs]);
    arc_mid_top.push(arc0_top[qs]);
    for st in 1..=(n_mid * qs) {
        let th = turn * (st as f64) / ((n_mid * qs) as f64);
        arc_mid_bot.push(k.vertex(pt_r(r_out, th, z_lo)));
        arc_mid_top.push(k.vertex(pt_r(r_out, th, z_hi)));
    }
    let mut arc1_bot = Vec::with_capacity(qs + 1);
    let mut arc1_top = Vec::with_capacity(qs + 1);
    arc1_bot.push(arc_mid_bot[n_mid * qs]);
    arc1_top.push(arc_mid_top[n_mid * qs]);
    for s in 1..=qs {
        let th = turn + alpha_out * (s as f64) / (qs as f64);
        arc1_bot.push(k.vertex(pt_r(r_out, th, z_lo)));
        arc1_top.push(k.vertex(pt_r(r_out, th, z_hi)));
    }

    let p1_bot = k.vertex(pt(x_in, -hy, z_lo, 0.0));
    let p1_top = k.vertex(pt(x_in, -hy, z_hi, 0.0));
    let p4_bot = k.vertex(pt(x_in, hy, z_lo, turn));
    let p4_top = k.vertex(pt(x_in, hy, z_hi, turn));

    // Helper for cylindrical arcs around (origin, ax_eff).
    let emit_cyl_strip = |k: &mut AuthoredK,
                          r: f64,
                          th_a: f64,
                          th_b: f64,
                          bot_sl: &[usize],
                          top_sl: &[usize],
                          outward: bool|
     -> Result<(), Cause> {
        let (sa, ca) = th_a.sin_cos();
        let rad0 = add(scale(er, r * ca), scale(et, r * sa));
        let p_b0 = add(origin, add(rad0, scale(ax_eff, z_lo)));
        let p_t0 = add(origin, add(rad0, scale(ax_eff, z_hi)));
        let curve = if outward {
            CurvePatch1D::line(p_t0, p_b0)
        } else {
            CurvePatch1D::line(p_b0, p_t0)
        };
        let dth = th_b - th_a;
        let v_samp: Vec<f64> = (0..=qs)
            .map(|s| conic_arc_u((s as f64) * dth / (qs as f64), 0.0, dth))
            .collect();
        let net = revolve_curve_net(&curve, origin, ax_eff, 0.0, dth, &v_samp)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "box rot cyl net"))?;
        let mut verts = Vec::with_capacity(2 * qs + 2);
        if outward {
            for s in 0..=qs {
                verts.push(top_sl[s]);
            }
            for s in (0..=qs).rev() {
                verts.push(bot_sl[s]);
            }
        } else {
            for s in 0..=qs {
                verts.push(bot_sl[s]);
            }
            for s in (0..=qs).rev() {
                verts.push(top_sl[s]);
            }
        }
        // Wait: match revolve_curve_net loop_uv (`(0,0)->(1,0)->(1,v_s)->(1,1)->(0,1)->(0,v_s)`)!
        verts.clear();
        if outward {
            verts.push(top_sl[0]);
            for s in 0..=qs {
                verts.push(bot_sl[s]);
            }
            for s in (1..=qs).rev() {
                verts.push(top_sl[s]);
            }
        } else {
            verts.push(bot_sl[0]);
            for s in 0..=qs {
                verts.push(top_sl[s]);
            }
            for s in (1..=qs).rev() {
                verts.push(bot_sl[s]);
            }
        }
        let geoms = vec![EdgeGeom::Spline; verts.len()];
        k.face_with_net(&verts, &geoms, Some(net));
        Ok(())
    };

    // Cylindrical walls: outer arc0 (-alpha_out..0), outer mid (0..turn), outer arc1 (turn..turn+alpha_out), inner mid (0..turn).
    emit_cyl_strip(&mut k, r_out, -alpha_out, 0.0, &arc0_bot, &arc0_top, true)?;
    for ch in 0..n_mid {
        let th_a = (ch as f64) * dth_mid;
        let th_b = if ch + 1 == n_mid {
            turn
        } else {
            ((ch + 1) as f64) * dth_mid
        };
        let s0 = ch * qs;
        emit_cyl_strip(
            &mut k,
            r_out,
            th_a,
            th_b,
            &arc_mid_bot[s0..=(s0 + qs)],
            &arc_mid_top[s0..=(s0 + qs)],
            true,
        )?;
        emit_cyl_strip(
            &mut k,
            x_in,
            th_a,
            th_b,
            &in_bot[s0..=(s0 + qs)],
            &in_top[s0..=(s0 + qs)],
            false,
        )?;
    }
    emit_cyl_strip(
        &mut k,
        r_out,
        turn,
        turn + alpha_out,
        &arc1_bot,
        &arc1_top,
        true,
    )?;

    // Helper for planar bilinear quads with EdgeGeom::Spline.
    let emit_planar_quad =
        |k: &mut AuthoredK, pts4: [P3; 4], verts4: [usize; 4]| -> Result<(), Cause> {
            let net = RationalNet::from_parts(
                1,
                1,
                bezier_knots(1),
                bezier_knots(1),
                vec![pts4[0], pts4[1], pts4[3], pts4[2]],
                vec![1.0; 4],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "box rot wall net"))?;
            k.face_with_net(&verts4, &[EdgeGeom::Spline; 4], Some(net));
            Ok(())
        };

    // 4 flat vertical end walls:
    // t=0: -x half `(x_in, 0) -> (x_in, -hy)`, -y `(x_in, -hy) -> (x_out, -hy)`
    emit_planar_quad(
        &mut k,
        [
            pt(x_in, 0.0, z_lo, 0.0),
            pt(x_in, -hy, z_lo, 0.0),
            pt(x_in, -hy, z_hi, 0.0),
            pt(x_in, 0.0, z_hi, 0.0),
        ],
        [in_bot[0], p1_bot, p1_top, in_top[0]],
    )?;
    emit_planar_quad(
        &mut k,
        [
            pt(x_in, -hy, z_lo, 0.0),
            pt(x_out, -hy, z_lo, 0.0),
            pt(x_out, -hy, z_hi, 0.0),
            pt(x_in, -hy, z_hi, 0.0),
        ],
        [p1_bot, arc0_bot[0], arc0_top[0], p1_top],
    )?;
    // t=turn: +y `(x_out, hy) -> (x_in, hy)`, -x half `(x_in, hy) -> (x_in, 0)`
    emit_planar_quad(
        &mut k,
        [
            pt(x_out, hy, z_lo, turn),
            pt(x_in, hy, z_lo, turn),
            pt(x_in, hy, z_hi, turn),
            pt(x_out, hy, z_hi, turn),
        ],
        [arc1_bot[qs], p4_bot, p4_top, arc1_top[qs]],
    )?;
    emit_planar_quad(
        &mut k,
        [
            pt(x_in, hy, z_lo, turn),
            pt(x_in, 0.0, z_lo, turn),
            pt(x_in, 0.0, z_hi, turn),
            pt(x_in, hy, z_hi, turn),
        ],
        [p4_bot, in_bot[n_mid * qs], in_top[n_mid * qs], p4_top],
    )?;

    // Top and bottom flat caps: Start_cap (-alpha_out..0), Mid annulus (0..turn), End_cap (turn..turn+alpha_out).
    let emit_end_cap_patch = |k: &mut AuthoredK,
                              z: f64,
                              th_a: f64,
                              th_b: f64,
                              p_in0: P3,
                              p_in1: P3,
                              v_in0: usize,
                              v_in1: usize,
                              arc_vids: &[usize],
                              is_top: bool|
     -> Result<(), Cause> {
        // u=0 along line (p_in0 -> p_in1), u=1 along r_out arc (th_a -> th_b).
        let dth = th_b - th_a;
        let w_a = (0.5 * dth.abs()).cos();
        let c_z = add(origin, scale(ax_eff, z));
        let (sa, ca) = th_a.sin_cos();
        let (sb, cb) = th_b.sin_cos();
        let th_m = 0.5 * (th_a + th_b);
        let (sm, cm) = th_m.sin_cos();
        let q0 = add(c_z, add(scale(er, r_out * ca), scale(et, r_out * sa)));
        let q1 = add(c_z, add(scale(er, r_out * cb), scale(et, r_out * sb)));
        let q_mid_circle = add(c_z, add(scale(er, r_out * cm), scale(et, r_out * sm)));
        let p_mid_ab = scale(add(q0, q1), 0.5);
        let q_ctrl = add(c_z, scale(sub(p_mid_ab, c_z), 1.0 / (w_a * w_a)));
        let _ = q_mid_circle;
        let p_in_mid = scale(add(p_in0, p_in1), 0.5);

        let v_samp: Vec<f64> = (0..=qs)
            .map(|s| {
                let th = th_a + dth * (s as f64) / (qs as f64);
                conic_arc_u(th, th_a, th_b)
            })
            .collect();
        let (pts, wts, verts, luv) = if is_top {
            let mut verts = Vec::with_capacity(qs + 3);
            let mut luv = Vec::with_capacity(qs + 3);
            verts.push(v_in0);
            luv.push([0.0, 0.0]);
            for s in 0..=qs {
                verts.push(arc_vids[s]);
                luv.push([1.0, v_samp[s]]);
            }
            verts.push(v_in1);
            luv.push([0.0, 1.0]);
            (
                vec![p_in0, q0, p_in_mid, q_ctrl, p_in1, q1],
                vec![1.0, 1.0, w_a, w_a, 1.0, 1.0],
                verts,
                luv,
            )
        } else {
            let mut verts = Vec::with_capacity(qs + 3);
            let mut luv = Vec::with_capacity(qs + 3);
            verts.push(v_in1);
            luv.push([0.0, 1.0]);
            for s in (0..=qs).rev() {
                verts.push(arc_vids[s]);
                luv.push([1.0, v_samp[s]]);
            }
            verts.push(v_in0);
            luv.push([0.0, 0.0]);
            (
                vec![p_in0, q0, p_in_mid, q_ctrl, p_in1, q1],
                vec![1.0, 1.0, w_a, w_a, 1.0, 1.0],
                verts,
                luv,
            )
        };
        let geoms = vec![EdgeGeom::Spline; verts.len()];
        let net = RationalNet::from_parts(1, 2, bezier_knots(1), bezier_knots(2), pts, wts, luv)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "box rot end cap net"))?;
        k.face_with_net(&verts, &geoms, Some(net));
        Ok(())
    };

    // Start cap (theta: -alpha_out -> 0, P1 -> P0):
    emit_end_cap_patch(
        &mut k,
        z_lo,
        -alpha_out,
        0.0,
        pt(x_in, -hy, z_lo, 0.0),
        pt(x_in, 0.0, z_lo, 0.0),
        p1_bot,
        in_bot[0],
        &arc0_bot,
        false,
    )?;
    emit_end_cap_patch(
        &mut k,
        z_hi,
        -alpha_out,
        0.0,
        pt(x_in, -hy, z_hi, 0.0),
        pt(x_in, 0.0, z_hi, 0.0),
        p1_top,
        in_top[0],
        &arc0_top,
        true,
    )?;
    // End cap (theta: turn -> turn + alpha_out, P5 -> P4):
    emit_end_cap_patch(
        &mut k,
        z_lo,
        turn,
        turn + alpha_out,
        pt(x_in, 0.0, z_lo, turn),
        pt(x_in, hy, z_lo, turn),
        in_bot[n_mid * qs],
        p4_bot,
        &arc1_bot,
        false,
    )?;
    emit_end_cap_patch(
        &mut k,
        z_hi,
        turn,
        turn + alpha_out,
        pt(x_in, 0.0, z_hi, turn),
        pt(x_in, hy, z_hi, turn),
        in_top[n_mid * qs],
        p4_top,
        &arc1_top,
        true,
    )?;

    // Mid annulus caps (0..turn, r_in = x_in..r_out):
    for ch in 0..n_mid {
        let th_a = (ch as f64) * dth_mid;
        let th_b = if ch + 1 == n_mid {
            turn
        } else {
            ((ch + 1) as f64) * dth_mid
        };
        let dth = th_b - th_a;
        let w_a = (0.5 * dth).cos();
        let v_samp: Vec<f64> = (0..=qs)
            .map(|s| conic_arc_u((s as f64) * dth / (qs as f64), 0.0, dth))
            .collect();
        let s0 = ch * qs;
        for &(z, is_top, in_sl, out_sl) in &[
            (
                z_lo,
                false,
                &in_bot[s0..=(s0 + qs)],
                &arc_mid_bot[s0..=(s0 + qs)],
            ),
            (
                z_hi,
                true,
                &in_top[s0..=(s0 + qs)],
                &arc_mid_top[s0..=(s0 + qs)],
            ),
        ] {
            let mut pts = Vec::with_capacity(6);
            let mut wts = Vec::with_capacity(6);
            for &(th, wv) in &[(th_a, 1.0), (0.5 * (th_a + th_b), w_a), (th_b, 1.0)] {
                pts.push(pt_r(x_in / wv, th, z));
                wts.push(wv);
                pts.push(pt_r(r_out / wv, th, z));
                wts.push(wv);
            }
            let mut verts = Vec::with_capacity(2 * qs + 2);
            let mut luv = Vec::with_capacity(2 * qs + 2);
            if is_top {
                for s in 0..=qs {
                    verts.push(out_sl[s]);
                    luv.push([1.0, v_samp[s]]);
                }
                for s in (0..=qs).rev() {
                    verts.push(in_sl[s]);
                    luv.push([0.0, v_samp[s]]);
                }
            } else {
                for s in 0..=qs {
                    verts.push(in_sl[s]);
                    luv.push([0.0, v_samp[s]]);
                }
                for s in (0..=qs).rev() {
                    verts.push(out_sl[s]);
                    luv.push([1.0, v_samp[s]]);
                }
            }
            let geoms = vec![EdgeGeom::Spline; verts.len()];
            let net =
                RationalNet::from_parts(1, 2, bezier_knots(1), bezier_knots(2), pts, wts, luv)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "box rot mid cap net"))?;
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }

    let leaf = finalize_authored_k(k)?;
    Ok(Some(SolidSweepOutput {
        leaves: vec![leaf],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    }))
}

/// Exact non-self-intersecting helical sweep for an axially aligned box
/// `[x_in, x_out] x [-hy, hy] x [z_lo, z_hi]` around `(origin, axis_u)` when
/// `x_in > 0`, `pitch > z_hi - z_lo`, and `2 * |lead| * alpha_out < z_hi - z_lo`.
/// Eliminates the `+x` concave grazing swallowtail by stitching the exact
/// `W_0`/`W_1` end-crescent wedges and `x = x_out` slivers directly into one closed shell.
#[allow(clippy::too_many_arguments)]
fn try_build_axial_box_helical(
    center: P3,
    he: [f64; 3],
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
    origin: P3,
    axis_u: P3,
    lead: f64,
    turn_rad: f64,
) -> Result<Option<SolidSweepOutput>, Cause> {
    try_build_axial_box_var_helical(
        center, he, x_dir, y_dir, z_dir, origin, axis_u, lead, 0.0, turn_rad,
    )
}

fn try_build_axial_box_var_helical(
    center: P3,
    he: [f64; 3],
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
    origin: P3,
    axis_u: P3,
    lead_a: f64,
    lead_b: f64,
    turn_rad: f64,
) -> Result<Option<SolidSweepOutput>, Cause> {
    if !(turn_rad.is_finite() && turn_rad != 0.0 && lead_a.is_finite() && lead_b.is_finite()) {
        return Ok(None);
    }
    let scale_b = he[0].max(he[1]).max(he[2]);
    if !(scale_b > 0.0 && he[0] > 0.0 && he[1] > 0.0 && he[2] > 0.0) {
        return Ok(None);
    }
    let bx = match unit(x_dir) {
        Some(v) => v,
        None => return Ok(None),
    };
    let by = match unit(y_dir) {
        Some(v) => v,
        None => return Ok(None),
    };
    let bz = match unit(z_dir) {
        Some(v) => v,
        None => return Ok(None),
    };
    if dot(bz, axis_u).abs() < 1.0 - TOL_REL_8 {
        return Ok(None);
    }

    let sgn_t = turn_rad.signum();
    let ax_eff = scale(axis_u, sgn_t);
    let turn = turn_rad.abs();
    // Along ax_eff = sgn_t * axis_u, z_eff(th) = sgn_t * (lead_a * s_w + lead_b * s_w^2) where s_w = sgn_t * th / TAU.
    //Wait: bd_bridge GrowingLeadHelical defines z_shift(th_world) = lead_a*(th_world/TAU) + lead_b*(th_world/TAU)^2,
    // wait: lead_a is per turn in GrowingLeadHelical whereas Helical `lead` is per radian!
    let (a_rad, b_rad2) = if lead_b == 0.0 {
        (lead_a, 0.0)
    } else {
        (
            lead_a / std::f64::consts::TAU,
            lead_b / (std::f64::consts::TAU * std::f64::consts::TAU),
        )
    };
    let lead_eff_0 = a_rad * sgn_t;
    let lead_eff_1 = a_rad * sgn_t + 2.0 * b_rad2 * sgn_t * turn_rad;
    if lead_eff_0 * lead_eff_1 <= 0.0 {
        return Ok(None);
    }
    let lead_eff = 0.5 * (lead_eff_0 + lead_eff_1);
    let min_lead_p = lead_eff_0.abs().min(lead_eff_1.abs());
    let max_lead_p = lead_eff_0.abs().max(lead_eff_1.abs());
    let lead_p = lead_eff.abs();
    if min_lead_p <= TOL_REL_9 * scale_b {
        return Ok(None);
    }
    let lead_sgn = if lead_eff >= 0.0 { 1.0 } else { -1.0 };
    let z_rise = |th: f64| -> f64 {
        let th_w = sgn_t * th;
        let z_w = a_rad * th_w + b_rad2 * th_w * th_w;
        lead_sgn * (sgn_t * z_w)
    };

    let c_rel = sub(center, origin);
    let h_c = dot(c_rel, ax_eff);
    let rad_vec = sub(c_rel, scale(ax_eff, h_c));
    let d_rad = norm(rad_vec);
    if d_rad <= TOL_REL_6 * scale_b {
        return Ok(None);
    }
    let er = scale(rad_vec, 1.0 / d_rad);
    let et = cross(ax_eff, er);
    let (hx_rad, hy) =
        if dot(bx, er).abs() >= 1.0 - TOL_REL_8 && dot(by, et).abs() >= 1.0 - TOL_REL_8 {
            (he[0], he[1])
        } else if dot(by, er).abs() >= 1.0 - TOL_REL_8 && dot(bx, et).abs() >= 1.0 - TOL_REL_8 {
            (he[1], he[0])
        } else {
            return Ok(None);
        };

    let x_in = d_rad - hx_rad;
    let x_out = d_rad + hx_rad;
    let dz = 2.0 * he[2];
    if x_in <= TOL_REL_6 * hx_rad || hy <= TOL_REL_6 * hx_rad || hy > x_out {
        return Ok(None);
    }
    let alpha_out = (hy / x_out).atan();
    let min_pitch = std::f64::consts::TAU * min_lead_p;
    if min_pitch <= dz * (1.0 + TOL_REL_6)
        || 2.0 * max_lead_p * alpha_out >= dz * (1.0 - TOL_REL_6)
        || turn <= 2.0 * alpha_out + TOL_REL_6
    {
        return Ok(None);
    }

    // For long non-overlapping multi-turn helical box sweeps (`fine-thread-with-sharp-crests`, 21 turns),
    // partition along `ax_eff` into <=3.5-turn overlapping sweeps clipped by exact planar Z-slabs so
    // downstream boolean splitting never faces 6,000+ curved faces on one single leaf.
    if lead_b == 0.0 && turn > 6.0 * std::f64::consts::TAU {
        let step_turn = 3.0 * std::f64::consts::TAU;
        let pad_turn = (dz / lead_p + 0.5 * std::f64::consts::TAU).min(1.5 * std::f64::consts::TAU);
        let n_slabs = (turn / step_turn).ceil() as usize;
        let c_rel = sub(center, origin);
        let h_c = dot(c_rel, ax_eff);
        let rad_vec = sub(c_rel, scale(ax_eff, h_c));
        let r_bound = 2.0 * (norm(rad_vec) + he[0] + he[1]) + 10.0;
        let (bx_u, by_u) = orthonormal_basis(ax_eff)
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "box slab axis"))?;
        use truck_shapeops::boolean::boolfn::Expr;
        let mut slab_leaves = Vec::with_capacity(n_slabs);
        let mut worst_grade = ConstructionGrade::CERTIFIED;
        let mut residuals = Vec::new();
        for s_i in 0..n_slabs {
            let core_a = (s_i as f64) * step_turn;
            let core_b = if s_i + 1 == n_slabs {
                turn
            } else {
                ((s_i + 1) as f64) * step_turn
            };
            let ext_a = if s_i == 0 {
                0.0
            } else {
                (core_a - pad_turn).max(0.0)
            };
            let ext_b = if s_i + 1 == n_slabs {
                turn
            } else {
                (core_b + pad_turn).min(turn)
            };
            let z_lo_core = if s_i == 0 {
                h_c - he[2] + (if lead_eff < 0.0 { lead_eff * turn } else { 0.0 }) - r_bound
            } else {
                h_c + lead_eff * core_a
            };
            let z_hi_core = if s_i + 1 == n_slabs {
                h_c + he[2] + (if lead_eff > 0.0 { lead_eff * turn } else { 0.0 }) + r_bound
            } else {
                h_c + lead_eff * core_b
            };
            let (za, zb) = (z_lo_core.min(z_hi_core), z_lo_core.max(z_hi_core));
            let t_world_a = sgn_t * ext_a;
            let t_world_b = sgn_t * ext_b;
            let c_slab = screw_point(center, origin, axis_u, lead_a, t_world_a);
            let x_slab = rotate_dir(x_dir, axis_u, t_world_a);
            let y_slab = rotate_dir(y_dir, axis_u, t_world_a);
            let z_slab = rotate_dir(z_dir, axis_u, t_world_a);
            let sub_out = try_build_axial_box_helical(
                c_slab,
                he,
                x_slab,
                y_slab,
                z_slab,
                origin,
                axis_u,
                lead_a,
                t_world_b - t_world_a,
            )?
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "box helical slab failed"))?;
            worst_grade.join_grade(&sub_out.grade);
            residuals.extend(sub_out.residuals);
            let box_clip = build_box_leaf(
                add(origin, scale(ax_eff, 0.5 * (za + zb))),
                [r_bound, r_bound, 0.5 * (zb - za)],
                bx_u,
                by_u,
                ax_eff,
            )?;
            let sub_leaf = if sub_out.leaves.len() == 1 {
                sub_out
                    .leaves
                    .into_iter()
                    .next()
                    .unwrap_or(box_clip.clone())
            } else {
                let expr = Expr::Or(
                    (0..sub_out.leaves.len())
                        .map(|i| Expr::Var(i as u32))
                        .collect(),
                );
                combine_leaves_bool(&sub_out.leaves, expr, "box helical slab union")?
            };
            let clipped = combine_leaves_bool(
                &[sub_leaf, box_clip],
                Expr::And(vec![Expr::Var(0), Expr::Var(1)]),
                "box helical slab clip",
            )?;
            slab_leaves.push(clipped);
        }
        return Ok(Some(SolidSweepOutput {
            leaves: slab_leaves,
            grade: worst_grade,
            residuals,
        }));
    }

    let r_out = x_out.hypot(hy);
    let min_r = x_in.min(hy).min(0.5 * dz);
    let z_lo_raw = h_c - he[2];
    let z_hi_raw = h_c + he[2];
    let (z_lo, z_hi) = if lead_sgn >= 0.0 {
        (z_lo_raw, z_hi_raw)
    } else {
        (-z_hi_raw, -z_lo_raw)
    };

    let pt_box = |x: f64, y: f64, z_eff: f64, th: f64| -> P3 {
        let p0 = add(
            origin,
            add(
                scale(er, x),
                add(scale(et, y), scale(ax_eff, lead_sgn * z_eff)),
            ),
        );
        let d = sub(p0, origin);
        let z0 = dot(d, ax_eff);
        let perp = sub(d, scale(ax_eff, z0));
        let rot = rotate_dir(perp, ax_eff, th);
        add(origin, add(scale(ax_eff, z0 + lead_sgn * z_rise(th)), rot))
    };

    // Subdivisions for W0/W1 and outer cylinder Region B.
    let (sub_w, eta_w) = quintic_span_count(r_out, 2.0 * alpha_out, min_r);
    let n_w_v = ((2.0 * alpha_out / 0.15).ceil() as usize).max(2).max(sub_w);
    let m_w = ((2.0 * alpha_out / 0.15).ceil() as usize).max(6).max(sub_w);
    // Grade the apex-adjacent `u` strip down to `u_tip` so any pole-face loss under downstream
    // boolean flips stays well below 10^-7 relative area while keeping `t_all` compact.
    let u_tip = 0.02_f64.min(0.25 / (m_w as f64));
    let mut u_stops = Vec::with_capacity(m_w + 1);
    u_stops.push(0.0);
    u_stops.push(u_tip);
    for k_i in 1..(m_w - 1) {
        let f = (k_i as f64) / ((m_w - 1) as f64);
        u_stops.push(u_tip + (1.0 - u_tip) * f);
    }
    u_stops.push(1.0);
    let mid_span = turn - 2.0 * alpha_out;
    let n_q = ((mid_span / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
    let (sub_q, eta_b) = quintic_span_count(r_out, mid_span / (n_q as f64), min_r);
    let n_b = n_q * sub_q;
    let th_b: Vec<f64> = (0..=n_b)
        .map(|k| alpha_out + mid_span * (k as f64) / (n_b as f64))
        .collect();

    let mut ts_raw = Vec::with_capacity(2 * (n_w_v + 1) + 2 * (n_b + 1));
    for i in 0..=n_w_v {
        ts_raw.push(2.0 * alpha_out * (i as f64) / (n_w_v as f64));
        ts_raw.push((turn - 2.0 * alpha_out) + 2.0 * alpha_out * (i as f64) / (n_w_v as f64));
    }
    for &th in &th_b {
        ts_raw.push(th - alpha_out);
        ts_raw.push(th + alpha_out);
    }
    ts_raw.sort_by(|a, b| a.total_cmp(b));
    let mut t_all: Vec<f64> = Vec::with_capacity(ts_raw.len());
    for t in ts_raw {
        let clamped = t.clamp(0.0, turn);
        if t_all
            .last()
            .is_none_or(|&prev| (clamped - prev).abs() > TOL_REL_11 * (1.0 + turn))
        {
            t_all.push(clamped);
        }
    }
    if let Some(last) = t_all.last_mut() {
        *last = turn;
    }

    let find_t_idx = |target: f64| -> usize {
        t_all
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| ((**a - target).abs()).total_cmp(&((**b - target).abs())))
            .map(|(i, _)| i)
            .unwrap_or(0)
    };
    let idx_2a = find_t_idx(2.0 * alpha_out);
    let idx_tm2a = find_t_idx(turn - 2.0 * alpha_out);
    let last_t = t_all.len() - 1;
    let n_c = last_t - idx_tm2a;

    // 6x6 inverse Bernstein-5 matrix at Chebyshev-Lobatto nodes for exact W_0 / W_1 degree-(5,5) fit.
    let (cheb_nodes, inv_b5) = cheb5_nodes_and_inv();

    let mut k = AuthoredK::default();
    let in_bot: Vec<usize> = t_all
        .iter()
        .map(|&t| k.vertex(pt_box(x_in, 0.0, z_lo, t)))
        .collect();
    let in_top: Vec<usize> = t_all
        .iter()
        .map(|&t| k.vertex(pt_box(x_in, 0.0, z_hi, t)))
        .collect();
    let in_hy_bot: Vec<usize> = t_all
        .iter()
        .map(|&t| k.vertex(pt_box(x_in, hy, z_lo, t)))
        .collect();
    let in_hy_top: Vec<usize> = t_all
        .iter()
        .map(|&t| k.vertex(pt_box(x_in, -hy, z_hi, t)))
        .collect();
    let out_bot_plus: Vec<usize> = t_all
        .iter()
        .map(|&t| k.vertex(pt_box(x_out, hy, z_lo, t)))
        .collect();
    let out_top_minus: Vec<usize> = t_all
        .iter()
        .map(|&t| k.vertex(pt_box(x_out, -hy, z_hi, t)))
        .collect();

    let in_mhy_bot = k.vertex(pt_box(x_in, -hy, z_lo, 0.0));
    let xout_0_bot = k.vertex(pt_box(x_out, 0.0, z_lo, 0.0));
    let in_phy_top = k.vertex(pt_box(x_in, hy, z_hi, turn));
    let xout_0_top = k.vertex(pt_box(x_out, 0.0, z_hi, turn));

    // W0 grid vertices: u = 0..=m_w along y_neg = -u*hy, v = 0..=idx_2a along t_all[iv]/(2*alpha_out).
    let w0_pt_eval = |u_frac: f64, v_frac: f64| -> P3 {
        let y_mag = u_frac * hy;
        let psi = y_mag.atan2(x_out);
        let t = 2.0 * psi * v_frac;
        pt_box(x_out, -y_mag, z_lo, t)
    };
    let out_bot_minus: Vec<usize> = (0..=idx_2a)
        .map(|iv| k.vertex(pt_box(x_out, -hy, z_lo, t_all[iv])))
        .collect();
    let w0_v0: Vec<usize> = (0..=m_w)
        .map(|iu| {
            if iu == 0 {
                xout_0_bot
            } else if iu == m_w {
                out_bot_minus[0]
            } else {
                k.vertex(w0_pt_eval(u_stops[iu], 0.0))
            }
        })
        .collect();
    let w0_v1: Vec<usize> = (0..=m_w)
        .map(|iu| {
            if iu == 0 {
                xout_0_bot
            } else if iu == m_w {
                out_bot_minus[idx_2a]
            } else {
                k.vertex(w0_pt_eval(u_stops[iu], 1.0))
            }
        })
        .collect();
    let sliv0_bot: Vec<usize> = (0..=m_w)
        .map(|iu| {
            if iu == 0 {
                xout_0_bot
            } else if iu == m_w {
                out_bot_plus[0]
            } else {
                k.vertex(pt_box(x_out, u_stops[iu] * hy, z_lo, 0.0))
            }
        })
        .collect();
    let mut w0_int: Vec<Vec<usize>> = vec![vec![0; idx_2a + 1]; m_w + 1];
    for iu in 0..=m_w {
        for iv in 0..=idx_2a {
            w0_int[iu][iv] = if iu == 0 {
                xout_0_bot
            } else if iu == m_w {
                out_bot_minus[iv]
            } else if iv == 0 {
                w0_v0[iu]
            } else if iv == idx_2a {
                w0_v1[iu]
            } else {
                k.vertex(w0_pt_eval(u_stops[iu], t_all[iv] / (2.0 * alpha_out)))
            };
        }
    }

    // W1 grid vertices: u = 0..=m_w along y_pos = +u*hy, v = 0..=n_c along (turn - t)/(2*alpha_out).
    let w1_pt_eval = |u_frac: f64, v_frac: f64| -> P3 {
        let y_mag = u_frac * hy;
        let psi = y_mag.atan2(x_out);
        let t = turn - 2.0 * psi * v_frac;
        pt_box(x_out, y_mag, z_hi, t)
    };
    let out_top_plus: Vec<usize> = (0..=n_c)
        .map(|ic| k.vertex(pt_box(x_out, hy, z_hi, t_all[idx_tm2a + ic])))
        .collect();
    let w1_v0: Vec<usize> = (0..=m_w)
        .map(|iu| {
            if iu == 0 {
                xout_0_top
            } else if iu == m_w {
                out_top_plus[n_c]
            } else {
                k.vertex(w1_pt_eval(u_stops[iu], 0.0))
            }
        })
        .collect();
    let w1_v1: Vec<usize> = (0..=m_w)
        .map(|iu| {
            if iu == 0 {
                xout_0_top
            } else if iu == m_w {
                out_top_plus[0]
            } else {
                k.vertex(w1_pt_eval(u_stops[iu], 1.0))
            }
        })
        .collect();
    let sliv1_top: Vec<usize> = (0..=m_w)
        .map(|iu| {
            if iu == 0 {
                xout_0_top
            } else if iu == m_w {
                out_top_minus[last_t]
            } else {
                k.vertex(pt_box(x_out, -u_stops[iu] * hy, z_hi, turn))
            }
        })
        .collect();
    let mut w1_int: Vec<Vec<usize>> = vec![vec![0; n_c + 1]; m_w + 1];
    for iu in 0..=m_w {
        for iv in 0..=n_c {
            w1_int[iu][iv] = if iu == 0 {
                xout_0_top
            } else if iu == m_w {
                out_top_plus[n_c - iv]
            } else if iv == 0 {
                w1_v0[iu]
            } else if iv == n_c {
                w1_v1[iu]
            } else {
                let t_cur = t_all[last_t - iv];
                w1_int[iu][iv] =
                    k.vertex(w1_pt_eval(u_stops[iu], (turn - t_cur) / (2.0 * alpha_out)));
                w1_int[iu][iv]
            };
        }
    }

    // Helper: emit a single (1, 5) helical ribbon step over [t0, t1] between p_a -> p_b.
    let emit_screw_quad = |k: &mut AuthoredK,
                           pa_local: (f64, f64, f64),
                           pb_local: (f64, f64, f64),
                           t0: f64,
                           t1: f64,
                           verts: [usize; 4]|
     -> Result<(), Cause> {
        let pa = pt_box(pa_local.0, pa_local.1, pa_local.2, t0);
        let pb = pt_box(pb_local.0, pb_local.1, pb_local.2, t0);
        let curve = CurvePatch1D::line(pa, pb);
        let net = var_screw_curve_net(
            &curve,
            origin,
            ax_eff,
            |tr| lead_sgn * (z_rise(t0 + tr) - z_rise(t0)),
            0.0,
            t1 - t0,
            1,
            &cheb_nodes,
            &inv_b5,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "box helical ribbon net"))?;
        k.face_with_net(&verts, &[EdgeGeom::Spline; 4], Some(net));
        Ok(())
    };

    // 1..5. Inner cylinder and 4 helical top/bottom edge strips over t_all[0..last_t].
    for i in 0..last_t {
        let t0 = t_all[i];
        let t1 = t_all[i + 1];
        // Inner wall (u=0 -> in_bot, u=1 -> in_top): loop [in_bot[i], in_top[i], in_top[i+1], in_bot[i+1]]
        emit_screw_quad(
            &mut k,
            (x_in, 0.0, z_lo),
            (x_in, 0.0, z_hi),
            t0,
            t1,
            [in_bot[i], in_top[i], in_top[i + 1], in_bot[i + 1]],
        )?;
        // Inner bottom helicoid: (x_in, 0, z_lo) -> (x_in, hy, z_lo); loop [in_bot[i], in_bot[i+1], in_hy_bot[i+1], in_hy_bot[i]]
        // Reverse curve order (`hy -> 0`) so loop_uv `(0,0)->(1,0)->(1,1)->(0,1)` matches vertices cleanly!
        emit_screw_quad(
            &mut k,
            (x_in, hy, z_lo),
            (x_in, 0.0, z_lo),
            t0,
            t1,
            [in_hy_bot[i], in_bot[i], in_bot[i + 1], in_hy_bot[i + 1]],
        )?;
        // Outer bottom helicoid:
        emit_screw_quad(
            &mut k,
            (x_out, hy, z_lo),
            (x_in, hy, z_lo),
            t0,
            t1,
            [
                out_bot_plus[i],
                in_hy_bot[i],
                in_hy_bot[i + 1],
                out_bot_plus[i + 1],
            ],
        )?;
        // Inner top helicoid:
        emit_screw_quad(
            &mut k,
            (x_in, 0.0, z_hi),
            (x_in, -hy, z_hi),
            t0,
            t1,
            [in_top[i], in_hy_top[i], in_hy_top[i + 1], in_top[i + 1]],
        )?;
        // Outer top helicoid:
        emit_screw_quad(
            &mut k,
            (x_in, -hy, z_hi),
            (x_out, -hy, z_hi),
            t0,
            t1,
            [
                in_hy_top[i],
                out_top_minus[i],
                out_top_minus[i + 1],
                in_hy_top[i + 1],
            ],
        )?;
    }

    // 6. Outer cylinder r = r_out: Region A, Region B, Region C.
    for iv in 0..idx_2a {
        let t0 = t_all[iv];
        let t1 = t_all[iv + 1];
        emit_screw_quad(
            &mut k,
            (x_out, -hy, z_hi),
            (x_out, -hy, z_lo),
            t0,
            t1,
            [
                out_top_minus[iv],
                out_bot_minus[iv],
                out_bot_minus[iv + 1],
                out_top_minus[iv + 1],
            ],
        )?;
    }
    let pt_r_out = |th: f64, z_eff: f64| -> P3 {
        let (st, ct) = th.sin_cos();
        add(
            origin,
            add(
                scale(er, r_out * ct),
                add(scale(et, r_out * st), scale(ax_eff, lead_sgn * z_eff)),
            ),
        )
    };
    for kb in 0..n_b {
        let th0 = th_b[kb];
        let th1 = th_b[kb + 1];
        let dth = th1 - th0;
        let i_b0 = find_t_idx(th0 - alpha_out);
        let i_b1 = find_t_idx(th1 - alpha_out);
        let i_t0 = find_t_idx(th0 + alpha_out);
        let i_t1 = find_t_idx(th1 + alpha_out);

        let (cc, sc) = quintic_trig_span(th0, dth);
        let fit_z5 = |is_top: bool| -> [f64; 6] {
            let z_cheb: [f64; 6] = std::array::from_fn(|i| {
                let th_i = th0 + cheb_nodes[i] * dth;
                if is_top {
                    lead_sgn * (z_hi + z_rise(th_i + alpha_out))
                } else {
                    lead_sgn * (z_lo + z_rise(th_i - alpha_out))
                }
            });
            std::array::from_fn(|p| (0..6).map(|i| inv_b5[p][i] * z_cheb[i]).sum())
        };
        let zb_ctrl = fit_z5(false);
        let zt_ctrl = fit_z5(true);
        let mut pts = Vec::with_capacity(12);
        let mut wts = Vec::with_capacity(12);
        for m_i in 0..=5 {
            let rad_v = add(scale(er, r_out * cc[m_i]), scale(et, r_out * sc[m_i]));
            pts.push(add(origin, add(rad_v, scale(ax_eff, zb_ctrl[m_i]))));
            wts.push(1.0);
        }
        for m_i in 0..=5 {
            let rad_v = add(scale(er, r_out * cc[m_i]), scale(et, r_out * sc[m_i]));
            pts.push(add(origin, add(rad_v, scale(ax_eff, zt_ctrl[m_i]))));
            wts.push(1.0);
        }
        let mut verts = Vec::new();
        let mut luv = Vec::new();
        for i in i_b0..=i_b1 {
            verts.push(out_bot_plus[i]);
            luv.push([((t_all[i] + alpha_out - th0) / dth).clamp(0.0, 1.0), 0.0]);
        }
        if kb + 1 == n_b {
            verts.push(out_top_plus[0]);
            let v_top_end = dz / (dz + z_rise(turn) - z_rise(turn - 2.0 * alpha_out));
            luv.push([1.0, v_top_end.clamp(0.0, 1.0)]);
        }
        for i in (i_t0..=i_t1).rev() {
            verts.push(out_top_minus[i]);
            luv.push([((t_all[i] - alpha_out - th0) / dth).clamp(0.0, 1.0), 1.0]);
        }
        if kb == 0 {
            verts.push(out_bot_minus[idx_2a]);
            let v_bot_start = (z_rise(2.0 * alpha_out) - z_rise(0.0))
                / (dz + z_rise(2.0 * alpha_out) - z_rise(0.0));
            luv.push([0.0, v_bot_start.clamp(0.0, 1.0)]);
        }
        let geoms = vec![EdgeGeom::Spline; verts.len()];
        let net = RationalNet::from_parts(5, 1, bezier_knots(5), bezier_knots(1), pts, wts, luv)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "box helix Region B net"))?;
        k.face_with_net(&verts, &geoms, Some(net));
    }
    let _ = pt_r_out;
    for iv in 0..n_c {
        let t0 = t_all[idx_tm2a + iv];
        let t1 = t_all[idx_tm2a + iv + 1];
        emit_screw_quad(
            &mut k,
            (x_out, hy, z_hi),
            (x_out, hy, z_lo),
            t0,
            t1,
            [
                out_top_plus[iv],
                out_bot_plus[idx_tm2a + iv],
                out_bot_plus[idx_tm2a + iv + 1],
                out_top_plus[iv + 1],
            ],
        )?;
    }

    // Helper for (1, 1) planar rectangle faces with exact UV coordinates.
    let emit_bilinear = |k: &mut AuthoredK,
                         corners: [P3; 4],
                         verts: Vec<usize>,
                         luv: Vec<[f64; 2]>|
     -> Result<(), Cause> {
        let geoms = vec![EdgeGeom::Spline; verts.len()];
        let net = RationalNet::from_parts(
            1,
            1,
            bezier_knots(1),
            bezier_knots(1),
            vec![corners[0], corners[1], corners[3], corners[2]],
            vec![1.0; 4],
            luv,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "box helical cap bilinear net"))?;
        k.face_with_net(&verts, &geoms, Some(net));
        Ok(())
    };

    // 7. Caps at t = 0: -y face, -x half face, -z bottom face, sliver_0, W_0.
    emit_bilinear(
        &mut k,
        [
            pt_box(x_in, -hy, z_lo, 0.0),
            pt_box(x_out, -hy, z_lo, 0.0),
            pt_box(x_out, -hy, z_hi, 0.0),
            pt_box(x_in, -hy, z_hi, 0.0),
        ],
        vec![in_mhy_bot, out_bot_minus[0], out_top_minus[0], in_hy_top[0]],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )?;
    emit_bilinear(
        &mut k,
        [
            pt_box(x_in, 0.0, z_lo, 0.0),
            pt_box(x_in, -hy, z_lo, 0.0),
            pt_box(x_in, -hy, z_hi, 0.0),
            pt_box(x_in, 0.0, z_hi, 0.0),
        ],
        vec![in_bot[0], in_mhy_bot, in_hy_top[0], in_top[0]],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )?;
    {
        // Bottom z = z_lo face at t = 0: u in [x_in..x_out], v in [-hy..hy]
        let mut verts = vec![in_mhy_bot, in_bot[0], in_hy_bot[0]];
        let mut luv = vec![[0.0, 0.0], [0.0, 0.5], [0.0, 1.0]];
        for iu in (0..=m_w).rev() {
            let v_vid = if iu == m_w {
                out_bot_plus[0]
            } else if iu == 0 {
                xout_0_bot
            } else {
                sliv0_bot[iu]
            };
            verts.push(v_vid);
            luv.push([1.0, 0.5 + 0.5 * u_stops[iu]]);
        }
        for iu in 1..=m_w {
            let v_vid = if iu == m_w {
                out_bot_minus[0]
            } else {
                w0_v0[iu]
            };
            verts.push(v_vid);
            luv.push([1.0, 0.5 - 0.5 * u_stops[iu]]);
        }
        emit_bilinear(
            &mut k,
            [
                pt_box(x_in, -hy, z_lo, 0.0),
                pt_box(x_out, -hy, z_lo, 0.0),
                pt_box(x_out, hy, z_lo, 0.0),
                pt_box(x_in, hy, z_lo, 0.0),
            ],
            verts,
            luv,
        )?;
    }

    // Helper to build degree-(5,5) Chebyshev Bezier patch for W0 / W1 + exact sliver top curve!
    let emit_wedge_and_sliver = |k: &mut AuthoredK,
                                 is_w0: bool,
                                 n_v_steps: usize,
                                 grid: &[Vec<usize>],
                                 sliv_base: &[usize],
                                 end_corner_vert: usize|
     -> Result<(), Cause> {
        let mut sliv_top_ctrls: Vec<[P3; 6]> = Vec::with_capacity(m_w);
        for iu in 0..m_w {
            let ua = u_stops[iu];
            let ub = u_stops[iu + 1];
            for iv in 0..n_v_steps {
                let va = if is_w0 {
                    t_all[iv] / (2.0 * alpha_out)
                } else {
                    let t_hi = t_all[last_t - iv];
                    (turn - t_hi) / (2.0 * alpha_out)
                };
                let vb = if is_w0 {
                    t_all[iv + 1] / (2.0 * alpha_out)
                } else {
                    let t_lo = t_all[last_t - (iv + 1)];
                    (turn - t_lo) / (2.0 * alpha_out)
                };
                let mut g = [[[0.0; 3]; 6]; 6];
                for i in 0..6 {
                    let u = ua + (ub - ua) * cheb_nodes[i];
                    for j in 0..6 {
                        let v = va + (vb - va) * cheb_nodes[j];
                        g[i][j] = if is_w0 {
                            w0_pt_eval(u, v)
                        } else {
                            w1_pt_eval(u, v)
                        };
                    }
                }
                let mut c_ctrl = [[[0.0; 3]; 6]; 6];
                for p in 0..6 {
                    for q in 0..6 {
                        let mut acc = [0.0; 3];
                        for i in 0..6 {
                            for j in 0..6 {
                                acc = add(acc, scale(g[i][j], inv_b5[p][i] * inv_b5[q][j]));
                            }
                        }
                        c_ctrl[p][q] = acc;
                    }
                }
                // Snap exact boundary control rows/columns to match adjacent analytic edges bit-for-bit.
                if iu == 0 {
                    let p_pole = if is_w0 {
                        w0_pt_eval(0.0, 0.0)
                    } else {
                        w1_pt_eval(0.0, 0.0)
                    };
                    for q in 0..6 {
                        c_ctrl[0][q] = p_pole;
                    }
                }
                if iv == 0 {
                    let p_a = if is_w0 {
                        w0_pt_eval(ua, 0.0)
                    } else {
                        w1_pt_eval(ua, 0.0)
                    };
                    let p_b = if is_w0 {
                        w0_pt_eval(ub, 0.0)
                    } else {
                        w1_pt_eval(ub, 0.0)
                    };
                    for p in 0..6 {
                        let f = (p as f64) / 5.0;
                        c_ctrl[p][0] = add(p_a, scale(sub(p_b, p_a), f));
                    }
                }
                if iu + 1 == m_w {
                    if is_w0 {
                        let t0 = t_all[iv];
                        let t1 = t_all[iv + 1];
                        let (cc, sc) = quintic_trig_span(0.0, t1 - t0);
                        let base_p = pt_box(x_out, -hy, z_lo, t0);
                        let d_base = sub(base_p, origin);
                        let z0 = dot(d_base, ax_eff);
                        let r0 = sub(d_base, scale(ax_eff, z0));
                        let r0_perp = cross(ax_eff, r0);
                        let z_cheb: [f64; 6] = std::array::from_fn(|i| {
                            z0 + lead_sgn * (z_rise(t0 + cheb_nodes[i] * (t1 - t0)) - z_rise(t0))
                        });
                        for q in 0..6 {
                            let zq: f64 = (0..6).map(|i| inv_b5[q][i] * z_cheb[i]).sum();
                            let axial = scale(ax_eff, zq);
                            let rad = add(scale(r0, cc[q]), scale(r0_perp, sc[q]));
                            c_ctrl[5][q] = add(origin, add(axial, rad));
                        }
                    } else {
                        let t_hi = t_all[last_t - iv];
                        let t_lo = t_all[last_t - (iv + 1)];
                        let h = t_hi - t_lo;
                        let (cc, sc) = quintic_trig_span(0.0, -h);
                        let base_p = pt_box(x_out, hy, z_hi, t_hi);
                        let d_base = sub(base_p, origin);
                        let z0 = dot(d_base, ax_eff);
                        let r0 = sub(d_base, scale(ax_eff, z0));
                        let r0_perp = cross(ax_eff, r0);
                        let z_cheb: [f64; 6] = std::array::from_fn(|i| {
                            z0 + lead_sgn * (z_rise(t_hi - cheb_nodes[i] * h) - z_rise(t_hi))
                        });
                        for q in 0..6 {
                            let zq: f64 = (0..6).map(|i| inv_b5[q][i] * z_cheb[i]).sum();
                            let axial = scale(ax_eff, zq);
                            let rad = add(scale(r0, cc[q]), scale(r0_perp, sc[q]));
                            c_ctrl[5][q] = add(origin, add(axial, rad));
                        }
                    }
                }
                if iv + 1 == n_v_steps {
                    let row_top: [P3; 6] = std::array::from_fn(|p| c_ctrl[p][5]);
                    sliv_top_ctrls.push(row_top);
                }

                let mut pts = Vec::with_capacity(36);
                for q in 0..6 {
                    for p in 0..6 {
                        pts.push(c_ctrl[p][q]);
                    }
                }
                let wts = vec![1.0; 36];
                if iu == 0 {
                    let net = RationalNet::from_parts_with_pole(
                        5,
                        5,
                        bezier_knots(5),
                        bezier_knots(5),
                        pts,
                        wts,
                        vec![[0.0, 0.0], [1.0, 1.0], [1.0, 0.0]],
                        0,
                        [0.0, 1.0],
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "box wedge pole net"))?;
                    k.face_with_net(
                        &[grid[0][0], grid[1][iv + 1], grid[1][iv]],
                        &[EdgeGeom::Spline; 3],
                        Some(net),
                    );
                } else {
                    let net = RationalNet::from_parts(
                        5,
                        5,
                        bezier_knots(5),
                        bezier_knots(5),
                        pts,
                        wts,
                        vec![[1.0, 0.0], [0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
                    )
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "box wedge quad net"))?;
                    k.face_with_net(
                        &[
                            grid[iu + 1][iv],
                            grid[iu][iv],
                            grid[iu][iv + 1],
                            grid[iu + 1][iv + 1],
                        ],
                        &[EdgeGeom::Spline; 4],
                        Some(net),
                    );
                }
            }
        }
        // Emit planar sliver strips sharing top curve `sliv_top_ctrls[iu]` bit-for-bit with W0/W1!
        for iu in 0..m_w {
            let p_b0 = if is_w0 {
                pt_box(x_out, u_stops[iu] * hy, z_lo, 0.0)
            } else {
                pt_box(x_out, -u_stops[iu] * hy, z_hi, turn)
            };
            let p_b1 = if is_w0 {
                pt_box(x_out, u_stops[iu + 1] * hy, z_lo, 0.0)
            } else {
                pt_box(x_out, -u_stops[iu + 1] * hy, z_hi, turn)
            };
            let mut pts = Vec::with_capacity(12);
            for p in 0..6 {
                pts.push(add(p_b0, scale(sub(p_b1, p_b0), (p as f64) / 5.0)));
            }
            for p in 0..6 {
                pts.push(sliv_top_ctrls[iu][p]);
            }
            if iu == 0 {
                let net = RationalNet::from_parts_with_pole(
                    5,
                    1,
                    bezier_knots(5),
                    bezier_knots(1),
                    pts,
                    vec![1.0; 12],
                    vec![[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]],
                    0,
                    [0.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "box sliver tri net"))?;
                k.face_with_net(
                    &[sliv_base[0], sliv_base[1], grid[1][n_v_steps]],
                    &[EdgeGeom::Spline; 3],
                    Some(net),
                );
            } else {
                let top_right = if iu + 1 == m_w {
                    end_corner_vert
                } else {
                    grid[iu + 1][n_v_steps]
                };
                let net = RationalNet::from_parts(
                    5,
                    1,
                    bezier_knots(5),
                    bezier_knots(1),
                    pts,
                    vec![1.0; 12],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "box sliver quad net"))?;
                k.face_with_net(
                    &[
                        sliv_base[iu],
                        sliv_base[iu + 1],
                        top_right,
                        grid[iu][n_v_steps],
                    ],
                    &[EdgeGeom::Spline; 4],
                    Some(net),
                );
            }
        }
        Ok(())
    };

    emit_wedge_and_sliver(
        &mut k,
        true,
        idx_2a,
        &w0_int,
        &sliv0_bot,
        out_bot_minus[idx_2a],
    )?;

    // 8. Caps at t = turn: +y face, -x half face, +z top face, sliver_1, W_1.
    emit_bilinear(
        &mut k,
        [
            pt_box(x_out, hy, z_lo, turn),
            pt_box(x_in, hy, z_lo, turn),
            pt_box(x_in, hy, z_hi, turn),
            pt_box(x_out, hy, z_hi, turn),
        ],
        vec![
            out_bot_plus[last_t],
            in_hy_bot[last_t],
            in_phy_top,
            out_top_plus[n_c],
        ],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )?;
    emit_bilinear(
        &mut k,
        [
            pt_box(x_in, 0.0, z_lo, turn),
            pt_box(x_in, 0.0, z_hi, turn),
            pt_box(x_in, hy, z_hi, turn),
            pt_box(x_in, hy, z_lo, turn),
        ],
        vec![
            in_bot[last_t],
            in_top[last_t],
            in_phy_top,
            in_hy_bot[last_t],
        ],
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
    )?;
    {
        let mut verts = vec![in_phy_top, in_top[last_t], in_hy_top[last_t]];
        let mut luv = vec![[0.0, 1.0], [0.0, 0.5], [0.0, 0.0]];
        for iu in (0..=m_w).rev() {
            let v_vid = if iu == m_w {
                out_top_minus[last_t]
            } else if iu == 0 {
                xout_0_top
            } else {
                sliv1_top[iu]
            };
            verts.push(v_vid);
            luv.push([1.0, 0.5 - 0.5 * u_stops[iu]]);
        }
        for iu in 1..=m_w {
            let v_vid = if iu == m_w {
                out_top_plus[n_c]
            } else {
                w1_v0[iu]
            };
            verts.push(v_vid);
            luv.push([1.0, 0.5 + 0.5 * u_stops[iu]]);
        }
        emit_bilinear(
            &mut k,
            [
                pt_box(x_in, -hy, z_hi, turn),
                pt_box(x_out, -hy, z_hi, turn),
                pt_box(x_out, hy, z_hi, turn),
                pt_box(x_in, hy, z_hi, turn),
            ],
            verts,
            luv,
        )?;
    }

    emit_wedge_and_sliver(&mut k, false, n_c, &w1_int, &sliv1_top, out_top_plus[0])?;

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    let worst_eta = eta_w.max(eta_b);
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.box_helical",
        worst_eta,
        min_r,
    );
    Ok(Some(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    }))
}

/// Full 360-degree revolution of a convex polyhedron around `(origin, axis_u)`:
/// builds the exact meridian silhouette in `(z, r)` from the polyhedron edges
/// and revolves each active outer segment by 4 x 90 degrees as exact degree `(1,2)`
/// rational patches (exact hyperboloids of one sheet, cones, cylinders, disks).
fn build_polyhedral_full_revolution(
    poly: &PolyRep,
    origin: P3,
    axis_u: P3,
    scale_p: f64,
) -> Result<SolidSweepOutput, Cause> {
    // Collect unique undirected edges.
    let mut edges: BTreeSet<(usize, usize)> = BTreeSet::new();
    for f in &poly.faces {
        for i in 0..f.len() {
            let a = f[i];
            let b = f[(i + 1) % f.len()];
            edges.insert(if a < b { (a, b) } else { (b, a) });
        }
    }
    let mut z_vals = Vec::new();
    for &v in &poly.verts {
        z_vals.push(dot(sub(v, origin), axis_u));
    }
    let z_lo = z_vals.iter().copied().fold(f64::INFINITY, f64::min);
    let z_hi = z_vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !(z_hi > z_lo) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "degenerate axial span in full polyhedron revolution",
        ));
    }

    // Represent each edge parametrically: z(s) = z0 + s*(z1 - z0), r^2(s) = |perp0 + s*dperp|^2.
    // Sample critical z knots: all vertex z's + pairwise intersections in (z, r^2) + extrema.
    let mut z_knots: Vec<f64> = vec![z_lo, z_hi];
    for &z in &z_vals {
        z_knots.push(z);
    }
    let edge_list: Vec<(P3, P3)> = edges
        .iter()
        .map(|&(a, b)| (poly.verts[a], poly.verts[b]))
        .collect();
    // For each edge, compute z_a, z_b and r^2(z) = c0 + c1*z + c2*z^2 on [min(z_a, z_b), max(z_a, z_b)].
    #[derive(Clone, Copy)]
    struct EdgeQuadZ {
        p0: P3,
        p1: P3,
        za: f64,
        zb: f64,
        c0: f64,
        c1: f64,
        c2: f64,
    }
    let mut eqs: Vec<EdgeQuadZ> = Vec::new();
    for &(pa, pb) in &edge_list {
        let da = sub(pa, origin);
        let db = sub(pb, origin);
        let za = dot(da, axis_u);
        let zb = dot(db, axis_u);
        let dz = zb - za;
        if dz.abs() <= TOL_REL_12 * scale_p {
            continue;
        }
        let ra = sub(da, scale(axis_u, za));
        let rb = sub(db, scale(axis_u, zb));
        let dr = sub(rb, ra);
        // s(z) = (z - za)/dz = alpha*z + beta
        let alpha = 1.0 / dz;
        let beta = -za / dz;
        let p_const = add(ra, scale(dr, beta));
        let p_lin = scale(dr, alpha);
        let c0 = dot(p_const, p_const);
        let c1 = 2.0 * dot(p_const, p_lin);
        let c2 = dot(p_lin, p_lin);
        let (zlo, zhi) = if za < zb { (za, zb) } else { (zb, za) };
        eqs.push(EdgeQuadZ {
            p0: pa,
            p1: pb,
            za: zlo,
            zb: zhi,
            c0,
            c1,
            c2,
        });
    }
    for i in 0..eqs.len() {
        for j in (i + 1)..eqs.len() {
            let a = eqs[i];
            let b = eqs[j];
            let o_lo = a.za.max(b.za);
            let o_hi = a.zb.min(b.zb);
            if o_hi <= o_lo {
                continue;
            }
            let dc2 = a.c2 - b.c2;
            let dc1 = a.c1 - b.c1;
            let dc0 = a.c0 - b.c0;
            if dc2.abs() <= TOL_REL_12 {
                if dc1.abs() > TOL_REL_12 {
                    let z = -dc0 / dc1;
                    if z > o_lo && z < o_hi {
                        z_knots.push(z);
                    }
                }
            } else {
                let disc = dc1 * dc1 - 4.0 * dc2 * dc0;
                if disc >= 0.0 {
                    let sq = disc.sqrt();
                    for z in [(-dc1 - sq) / (2.0 * dc2), (-dc1 + sq) / (2.0 * dc2)] {
                        if z > o_lo && z < o_hi {
                            z_knots.push(z);
                        }
                    }
                }
            }
        }
    }
    z_knots.sort_by(|a, b| a.total_cmp(b));
    let mut uniq_z = Vec::new();
    for z in z_knots {
        if uniq_z
            .last()
            .is_none_or(|&prev: &f64| (z - prev).abs() > TOL_REL_10 * scale_p)
        {
            uniq_z.push(z);
        }
    }

    // For each z interval [z_k, z_{k+1}], find the edge maximizing r^2 at the midpoint!
    // (Also handle horizontal flat caps at z_lo and z_hi.)
    let mut active_segs: Vec<(P3, P3)> = Vec::new();
    for w in uniq_z.windows(2) {
        let (za, zb) = (w[0], w[1]);
        let zm = 0.5 * (za + zb);
        let mut best: Option<(f64, EdgeQuadZ)> = None;
        for &e in &eqs {
            if zm >= e.za - TOL_REL_11 * scale_p && zm <= e.zb + TOL_REL_11 * scale_p {
                let r2 = e.c0 + zm * (e.c1 + zm * e.c2);
                if best.is_none_or(|(br2, _)| r2 > br2) {
                    best = Some((r2, e));
                }
            }
        }
        if let Some((_, e)) = best {
            let point_at_z = |z: f64| -> P3 {
                let za_e = dot(sub(e.p0, origin), axis_u);
                let zb_e = dot(sub(e.p1, origin), axis_u);
                let t = ((z - za_e) / (zb_e - za_e)).clamp(0.0, 1.0);
                add(e.p0, scale(sub(e.p1, e.p0), t))
            };
            active_segs.push((point_at_z(za), point_at_z(zb)));
        }
    }
    if active_segs.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "full polyhedron revolution produced no outer segments",
        ));
    }

    // Align each active segment's start azimuth around `(origin, axis_u)` with the
    // previous segment's end point so tied symmetric edges share continuous rings.
    for idx in 1..active_segs.len() {
        let prev_end = active_segs[idx - 1].1;
        let (pa, pb) = active_segs[idx];
        let d_prev = sub(prev_end, origin);
        let r_prev = sub(d_prev, scale(axis_u, dot(d_prev, axis_u)));
        let d_pa = sub(pa, origin);
        let r_pa = sub(d_pa, scale(axis_u, dot(d_pa, axis_u)));
        let n_prev = norm(r_prev);
        let n_pa = norm(r_pa);
        if n_prev > TOL_REL_11 * scale_p && n_pa > TOL_REL_11 * scale_p {
            let u_prev = scale(r_prev, 1.0 / n_prev);
            let u_pa = scale(r_pa, 1.0 / n_pa);
            let sin_d = dot(cross(u_pa, u_prev), axis_u);
            let cos_d = dot(u_pa, u_prev);
            let d_ang = sin_d.atan2(cos_d);
            active_segs[idx] = (
                rotate_point(pa, origin, axis_u, d_ang),
                rotate_point(pb, origin, axis_u, d_ang),
            );
        }
    }

    // Rotate each active segment by 4 x 90 degrees around `(origin, axis_u)`
    // with `qs = 8` subdivisions per quarter and `EdgeGeom::Spline` on curved rims.
    let quarter = std::f64::consts::FRAC_PI_2;
    let qs = 8usize;
    let ring_n = 4 * qs;
    let v_samples: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let mut k = AuthoredK::default();
    let rad_of = |p: P3| -> f64 {
        let d = sub(p, origin);
        norm(sub(d, scale(axis_u, dot(d, axis_u))))
    };

    // Build shared 32-station rings at segment boundaries.
    let mut seg_rings: Vec<Vec<usize>> = Vec::with_capacity(active_segs.len() + 1);
    let mut seg_pts: Vec<P3> = Vec::with_capacity(active_segs.len() + 1);
    for (idx, &(pa, pb)) in active_segs.iter().enumerate() {
        if idx == 0 {
            seg_pts.push(pa);
        }
        seg_pts.push(pb);
    }
    for &p in &seg_pts {
        let r = rad_of(p);
        if r <= TOL_REL_11 * scale_p {
            let z = dot(sub(p, origin), axis_u);
            let pole = k.vertex(add(origin, scale(axis_u, z)));
            seg_rings.push(vec![pole]);
        } else {
            let mut ring = Vec::with_capacity(ring_n);
            for st in 0..ring_n {
                let th = std::f64::consts::TAU * (st as f64) / (ring_n as f64);
                ring.push(k.vertex(rotate_point(p, origin, axis_u, th)));
            }
            seg_rings.push(ring);
        }
    }

    for (idx, &(pa, pb)) in active_segs.iter().enumerate() {
        let ra = rad_of(pa);
        let rb = rad_of(pb);
        let pole_a = ra <= TOL_REL_11 * scale_p;
        let pole_b = rb <= TOL_REL_11 * scale_p;
        if pole_a && pole_b {
            continue;
        }
        for q in 0..4 {
            let th_a = (q as f64) * quarter;
            let th_b = th_a + quarter;
            let p0 = rotate_point(pa, origin, axis_u, th_a);
            let p1 = rotate_point(pb, origin, axis_u, th_a);
            if pole_a {
                // `u = 0` (`p0`) is the bottom pole; `p0 -> p1` has `dP/du x dP/dv` outward when
                // ring boundary runs CW (`qs..=0`, `v` decreasing) around `u = 1`.
                let curve = CurvePatch1D::line(p0, p1);
                let net =
                    revolve_curve_net(&curve, origin, axis_u, 0.0, th_b - th_a, &v_samples)
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "full rev pole_a net"))?;
                let mut verts = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(seg_rings[idx][0]);
                luv.push([0.0, 0.0]);
                for s in (0..=qs).rev() {
                    verts.push(seg_rings[idx + 1][(q * qs + s) % ring_n]);
                    luv.push([1.0, v_samples[s]]);
                }
                let geoms = vec![EdgeGeom::Spline; verts.len()];
                let net_pole = RationalNet::from_parts_with_pole(
                    1,
                    2,
                    net.knots_u().to_vec(),
                    net.knots_v().to_vec(),
                    net.points().to_vec(),
                    net.weights().to_vec(),
                    luv,
                    0,
                    [0.0, 1.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "full rev pole_a net"))?;
                k.face_with_net(&verts, &geoms, Some(net_pole));
            } else if pole_b {
                // `u = 0` (`p1`) is the top pole.
                let curve = CurvePatch1D::line(p1, p0);
                let net = revolve_curve_net(&curve, origin, axis_u, 0.0, th_b - th_a, &v_samples)
                    .ok_or_else(|| {
                    refuse(RefusalKind::Conditioning, "full rev hyperboloid net")
                })?;
                let mut verts = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(seg_rings[idx + 1][0]);
                luv.push([0.0, 1.0]);
                for s in 0..=qs {
                    verts.push(seg_rings[idx][(q * qs + s) % ring_n]);
                    luv.push([1.0, v_samples[s]]);
                }
                let geoms = vec![EdgeGeom::Spline; verts.len()];
                let net_pole = RationalNet::from_parts_with_pole(
                    1,
                    2,
                    net.knots_u().to_vec(),
                    net.knots_v().to_vec(),
                    net.points().to_vec(),
                    net.weights().to_vec(),
                    luv,
                    0,
                    [0.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "full rev pole_b net"))?;
                k.face_with_net(&verts, &geoms, Some(net_pole));
            } else {
                // Reverse profile direction (`p1 -> p0`, top to bottom) so `dP/du x dP/dv` points outward.
                let curve = CurvePatch1D::line(p1, p0);
                let net = revolve_curve_net(&curve, origin, axis_u, 0.0, th_b - th_a, &v_samples)
                    .ok_or_else(|| {
                    refuse(RefusalKind::Conditioning, "full rev hyperboloid net")
                })?;
                let mut verts = Vec::with_capacity(2 * qs + 2);
                verts.push(seg_rings[idx + 1][(q * qs) % ring_n]);
                for s in 0..=qs {
                    verts.push(seg_rings[idx][(q * qs + s) % ring_n]);
                }
                for s in (1..=qs).rev() {
                    verts.push(seg_rings[idx + 1][(q * qs + s) % ring_n]);
                }
                let geoms = vec![EdgeGeom::Spline; verts.len()];
                k.face_with_net(&verts, &geoms, Some(net));
            }
        }
    }

    // Flat disk caps if r(z_lo) > 0 or r(z_hi) > 0.
    let (ax_x, ax_y) = orthonormal_basis(axis_u)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "full rev cap basis"))?;
    let _ = (ax_x, ax_y);
    if rad_of(seg_pts[0]) > TOL_REL_11 * scale_p {
        let p = seg_pts[0];
        let r = rad_of(p);
        let z = dot(sub(p, origin), axis_u);
        let c = add(origin, scale(axis_u, z));
        let er0 = scale(sub(sub(p, origin), scale(axis_u, z)), 1.0 / r);
        let et0 = cross(axis_u, er0);
        let center_vid = k.vertex(c);
        for q in 0..4 {
            let th_a = (q as f64) * quarter;
            let th_b = th_a + quarter;
            let net =
                conic_ruled_arc_pole_net(0.0, 0.0, r, false, er0, et0, th_a, th_b, &v_samples)
                    .and_then(|n| n.map_points(|pt| add(c, pt)))
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "bot disk cap net"))?;
            let mut verts = Vec::with_capacity(qs + 2);
            verts.push(center_vid);
            for s in (0..=qs).rev() {
                verts.push(seg_rings[0][(q * qs + s) % ring_n]);
            }
            let geoms = vec![EdgeGeom::Spline; verts.len()];
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }
    let last_idx = seg_pts.len() - 1;
    if rad_of(seg_pts[last_idx]) > TOL_REL_11 * scale_p {
        let p = seg_pts[last_idx];
        let r = rad_of(p);
        let z = dot(sub(p, origin), axis_u);
        let c = add(origin, scale(axis_u, z));
        let er0 = scale(sub(sub(p, origin), scale(axis_u, z)), 1.0 / r);
        let et0 = cross(axis_u, er0);
        let center_vid = k.vertex(c);
        for q in 0..4 {
            let th_a = (q as f64) * quarter;
            let th_b = th_a + quarter;
            let net = conic_ruled_arc_pole_net(0.0, 0.0, r, true, er0, et0, th_a, th_b, &v_samples)
                .and_then(|n| n.map_points(|pt| add(c, pt)))
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "top disk cap net"))?;
            let mut verts = Vec::with_capacity(qs + 2);
            verts.push(center_vid);
            for s in 0..=qs {
                verts.push(seg_rings[last_idx][(q * qs + s) % ring_n]);
            }
            let geoms = vec![EdgeGeom::Spline; verts.len()];
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }

    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// RoundedBox Translation (Exact Minkowski Offset Zonotope, `Certified`)
// ---------------------------------------------------------------------------

fn build_rounded_box_translation(
    center: P3,
    he: [f64; 3],
    radius: f64,
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
    delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    if !(radius > 0.0 && radius.is_finite()) || norm(delta) <= 0.0 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid rounded box translation parameters",
        ));
    }
    let ux = unit(x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "rbox x_dir"))?;
    let uy = unit(y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "rbox y_dir"))?;
    let uz = unit(z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "rbox z_dir"))?;
    let inner = poly_from_box(center, he, ux, uy, uz)?;
    let zono_leaf = build_polyhedral_translation(&inner, delta)?;
    // Extract the zonotope vertices/faces from `zono_leaf` and offset outward by `radius`.
    let bnd = zono_leaf.leaves[0].boundary();
    let z_verts = bnd.vertices();
    let z_faces = bnd.faces();
    let f_count = z_faces.len();

    // Compute exact outward unit normal for each zonotope face.
    let mut f_normals = Vec::with_capacity(f_count);
    for f in z_faces {
        let lp = f.outer_loop();
        let p0 = z_verts[lp[0]];
        let p1 = z_verts[lp[1]];
        let p2 = z_verts[lp[2]];
        let n = unit(cross(sub(p1, p0), sub(p2, p1)))
            .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "zonotope face normal"))?;
        f_normals.push(n);
    }

    // Build undirected edge -> (face_left, face_right, v_a, v_b) deterministically.
    // Directed half-edge `(a -> b)` on `f0` pairs with `(b -> a)` on `f1`.
    let mut half_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in z_faces.iter().enumerate() {
        let lp = f.outer_loop();
        for i in 0..lp.len() {
            half_map.insert((lp[i], lp[(i + 1) % lp.len()]), fi);
        }
    }

    // Build vertex -> cyclic ordered incident face list around the outward vertex normal!
    let mut vert_faces: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (fi, f) in z_faces.iter().enumerate() {
        for &vi in f.outer_loop() {
            vert_faces.entry(vi).or_default().push(fi);
        }
    }

    let mut k = AuthoredK::default();
    let qs = 4usize;
    let u_params: Vec<f64> = (0..=qs).map(|i| (i as f64) / (qs as f64)).collect();

    // Offset corner vertex per `(orig_v, face)` pair.
    let mut vf_vid: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (fi, f) in z_faces.iter().enumerate() {
        let n = f_normals[fi];
        let mut lp = Vec::with_capacity(f.outer_loop().len());
        for &vi in f.outer_loop() {
            let vid = k.vertex(add(z_verts[vi], scale(n, radius)));
            vf_vid.insert((vi, fi), vid);
            lp.push(vid);
        }
        k.face(&lp, &vec![EdgeGeom::Line; lp.len()]);
    }

    // Edge fillet cylinders: for each undirected edge `(a < b)` between `f_ab` (has a->b) and `f_ba` (has b->a).
    let mut edge_arc_mids: BTreeMap<(usize, usize, usize, usize), Vec<usize>> = BTreeMap::new();
    for (&(a, b), &f_ab) in &half_map {
        if a >= b {
            continue;
        }
        let Some(&f_ba) = half_map.get(&(b, a)) else {
            return Err(refuse(
                RefusalKind::WindingAuditFailed,
                "zonotope open edge in rounded box",
            ));
        };
        let n0 = f_normals[f_ab];
        let n1 = f_normals[f_ba];
        let edge_dir = unit(sub(z_verts[b], z_verts[a]))
            .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "zonotope zero edge"))?;
        let cos_ang = dot(n0, n1).clamp(-1.0, 1.0);
        let ang = cos_ang.acos();
        if ang <= TOL_REL_10 {
            // Coplanar faces would not exist on convex zonotope, skip safely.
            continue;
        }
        let ax_y = unit(cross(edge_dir, n0))
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "fillet basis"))?;
        let arc_sign = if dot(n1, ax_y) >= 0.0 { 1.0 } else { -1.0 };
        let ay = scale(ax_y, arc_sign);
        let th_b = ang;

        let u_arc: Vec<f64> = (0..=qs)
            .map(|s| conic_arc_u(th_b * (s as f64) / (qs as f64), 0.0, th_b))
            .collect();
        let net = conic_ruled_arc_net(
            z_verts[a], radius, radius, z_verts[b], radius, radius, n0, ay, 0.0, th_b, &u_arc,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "rounded box edge fillet net"))?;

        let mut arc_a = Vec::with_capacity(qs + 1);
        let mut arc_b = Vec::with_capacity(qs + 1);
        arc_a.push(vf_vid[&(a, f_ab)]);
        arc_b.push(vf_vid[&(b, f_ab)]);
        for s in 1..qs {
            let th = th_b * (s as f64) / (qs as f64);
            let (st, ct) = th.sin_cos();
            let off = add(scale(n0, radius * ct), scale(ay, radius * st));
            arc_a.push(k.vertex(add(z_verts[a], off)));
            arc_b.push(k.vertex(add(z_verts[b], off)));
        }
        arc_a.push(vf_vid[&(a, f_ba)]);
        arc_b.push(vf_vid[&(b, f_ba)]);

        edge_arc_mids.insert((a, f_ab, f_ba, 0), arc_a.clone());
        edge_arc_mids.insert((b, f_ba, f_ab, 0), arc_b.iter().copied().rev().collect());

        // Loop: arc_a (v=0, f_ab -> f_ba), line to arc_b[qs], arc_b rev (v=1, f_ba -> f_ab), line to arc_a[0].
        let mut verts = Vec::with_capacity(2 * (qs + 1));
        let mut geoms = Vec::with_capacity(2 * (qs + 1));
        for s in 0..=qs {
            verts.push(arc_a[s]);
            geoms.push(if s < qs {
                EdgeGeom::Conic
            } else {
                EdgeGeom::Line
            });
        }
        for s in (0..=qs).rev() {
            verts.push(arc_b[s]);
            geoms.push(if s > 0 {
                EdgeGeom::Conic
            } else {
                EdgeGeom::Line
            });
        }
        k.face_with_net(&verts, &geoms, Some(net));
    }

    // Spherical corner patches: at each vertex `vi`, order incident faces CCW around `pole_dir`
    // and emit one exact stereographic degree-(4,2) spherical sector per incident corner edge!
    for (vi, inc_faces) in &vert_faces {
        let mut avg_n = [0.0; 3];
        for &fi in inc_faces {
            avg_n = add(avg_n, f_normals[fi]);
        }
        let pole_dir =
            unit(avg_n).ok_or_else(|| refuse(RefusalKind::FrameSingular, "corner pole normal"))?;
        let pole_vid = k.vertex(add(z_verts[*vi], scale(pole_dir, radius)));

        // Walk incident faces around vertex `vi` using half_map:
        // In face `fi`, find `vi`'s prev and next vertices `v_prev -> vi -> v_next`.
        // The edge `(vi -> v_next)` has opposite half-edge `(v_next -> vi)` in the next CCW face?
        // Actually: face loops are CCW seen from outside; around vertex `vi` seen from outside,
        // stepping from face containing `v_prev -> vi` across edge `(vi, v_prev)` goes to face containing `vi -> v_prev`.
        let start_f = inc_faces[0];
        let mut ordered_pairs: Vec<(usize, usize)> = Vec::with_capacity(inc_faces.len());
        let mut cur_f = start_f;
        for _ in 0..inc_faces.len() {
            let lp = z_faces[cur_f].outer_loop();
            let pos = lp
                .iter()
                .position(|&x| x == *vi)
                .ok_or_else(|| refuse(RefusalKind::WindingAuditFailed, "vertex missing in face"))?;
            let v_prev = lp[(pos + lp.len() - 1) % lp.len()];
            let next_f = half_map.get(&(*vi, v_prev)).copied().ok_or_else(|| {
                refuse(
                    RefusalKind::WindingAuditFailed,
                    "missing opposite half-edge at corner",
                )
            })?;
            ordered_pairs.push((cur_f, next_f));
            cur_f = next_f;
        }

        // Note: on the spherical polygon, the arc along edge `(cur_f -> next_f)` goes from `n(cur_f)` to `n(next_f)`?
        // Let's match exact edge vertices from `edge_arc_mids`:
        for &(fa, fb) in &ordered_pairs {
            let arc_vids = if let Some(vids) = edge_arc_mids.get(&(*vi, fa, fb, 0)) {
                vids.clone()
            } else if let Some(vids) = edge_arc_mids.get(&(*vi, fb, fa, 0)) {
                vids.iter().copied().rev().collect()
            } else {
                return Err(refuse(
                    RefusalKind::WindingAuditFailed,
                    "missing corner arc vertices",
                ));
            };
            let na = f_normals[fa];
            let nb = f_normals[fb];
            let net = exact_spherical_sector_net(z_verts[*vi], radius, pole_dir, na, nb, &u_params)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "corner sphere net rejected"))?;
            let mut verts = Vec::with_capacity(arc_vids.len() + 1);
            let mut geoms = Vec::with_capacity(arc_vids.len() + 1);
            verts.push(pole_vid);
            geoms.push(EdgeGeom::Conic);
            for &vid in arc_vids.iter().rev() {
                verts.push(vid);
                geoms.push(EdgeGeom::Conic);
            }
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }

    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// Cylinder Sweeps: Oblique/Orthogonal Translation, Leaning Rotation, Screw
// ---------------------------------------------------------------------------

pub(super) fn build_cylinder_translation(
    c_origin: P3,
    c_axis: P3,
    radius: f64,
    height: f64,
    delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    if !(radius > 0.0 && radius.is_finite() && height.is_finite() && height != 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid cylinder parameters",
        ));
    }
    let a = unit(c_axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "cyl axis"))?;
    let (p0, p1) = if height >= 0.0 {
        (c_origin, add(c_origin, scale(a, height)))
    } else {
        (add(c_origin, scale(a, height)), c_origin)
    };
    let d_len = norm(delta);
    if !(d_len > 0.0 && d_len.is_finite()) {
        return Err(refuse(RefusalKind::ProfileCollapse, "zero delta"));
    }
    let d_u = scale(delta, 1.0 / d_len);
    let par = dot(a, d_u);
    let perp_raw = sub(d_u, scale(a, par));
    let perp_len = norm(perp_raw);
    if perp_len <= TOL_REL_11 {
        // Coaxial translation: single extended cylinder!
        let (ax, ay) =
            orthonormal_basis(a).ok_or_else(|| refuse(RefusalKind::FrameSingular, "cyl basis"))?;
        let s0 = if par >= 0.0 { p0 } else { add(p0, delta) };
        let s1 = if par >= 0.0 { add(p1, delta) } else { p1 };
        let leaf = build_exact_cylinder_leaf(s0, s1, ax, ay, radius)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    let e_perp = scale(perp_raw, 1.0 / perp_len);
    let e_graze = cross(a, e_perp);
    // Notice: n(theta) = cos(theta)*e_graze + sin(theta)*e_perp.
    // Grazing rulings: theta = 0 (n = +e_graze) and theta = pi (n = -e_graze).
    // Ingress half-cylinder: sin(theta) < 0 (theta in [pi, 2*pi]).
    // Egress half-cylinder: sin(theta) > 0 (theta in [0, pi]).
    let quarter = std::f64::consts::FRAC_PI_2;
    let qs = 8usize;
    let ring_n = 4 * qs;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();

    let mut k = AuthoredK::default();
    let ring_at = |k: &mut AuthoredK, c: P3| -> Vec<usize> {
        (0..ring_n)
            .map(|i| {
                let th = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let (s, co) = th.sin_cos();
                k.vertex(add(
                    c,
                    add(scale(e_graze, radius * co), scale(e_perp, radius * s)),
                ))
            })
            .collect()
    };

    if par.abs() <= TOL_REL_11 {
        // Orthogonal slide (cap normal perpendicular to delta): stadium caps!
        let b0 = ring_at(&mut k, p0);
        let b1 = ring_at(&mut k, add(p0, delta));
        let t0 = ring_at(&mut k, p1);
        let t1 = ring_at(&mut k, add(p1, delta));
        // Egress semicircle (q=0,1), ingress semicircle (q=2,3).
        let emit_semi_cyl = |k: &mut AuthoredK,
                             r0: &[usize],
                             r1: &[usize],
                             c0: P3,
                             c1: P3,
                             q_start: usize|
         -> Result<(), Cause> {
            for q_off in 0..2 {
                let q = q_start + q_off;
                let th_a = (q as f64) * quarter;
                let net = conic_ruled_arc_net(
                    c0,
                    radius,
                    radius,
                    c1,
                    radius,
                    radius,
                    e_graze,
                    e_perp,
                    th_a,
                    th_a + quarter,
                    &u_params,
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ortho cyl net"))?;
                let mut verts = Vec::with_capacity(2 * (qs + 1));
                let mut geoms = Vec::with_capacity(2 * (qs + 1));
                for s in 0..=qs {
                    verts.push(r0[(q * qs + s) % ring_n]);
                    geoms.push(if s < qs {
                        EdgeGeom::Conic
                    } else {
                        EdgeGeom::Line
                    });
                }
                for s in (0..=qs).rev() {
                    verts.push(r1[(q * qs + s) % ring_n]);
                    geoms.push(if s > 0 {
                        EdgeGeom::Conic
                    } else {
                        EdgeGeom::Line
                    });
                }
                k.face_with_net(&verts, &geoms, Some(net));
            }
            Ok(())
        };
        emit_semi_cyl(&mut k, &b0, &t0, p0, p1, 2)?;
        emit_semi_cyl(&mut k, &b1, &t1, add(p0, delta), add(p1, delta), 0)?;
        // Planar grazing walls at theta = 0 (idx 0) and theta = pi (idx 2*qs).
        k.face(&[b0[0], b1[0], t1[0], t0[0]], &[EdgeGeom::Line; 4]);
        k.face(
            &[b1[2 * qs], b0[2 * qs], t0[2 * qs], t1[2 * qs]],
            &[EdgeGeom::Line; 4],
        );
        // Planar stadium caps at bottom (p0) and top (p1).
        let mut bot_cap = Vec::with_capacity(ring_n + 2);
        for i in (2 * qs)..=ring_n {
            bot_cap.push(b0[i % ring_n]);
        }
        for i in 0..=(2 * qs) {
            bot_cap.push(b1[i % ring_n]);
        }
        bot_cap.reverse();
        k.face(&bot_cap, &vec![EdgeGeom::Conic; bot_cap.len()]);
        let mut top_cap = Vec::with_capacity(ring_n + 2);
        for i in (2 * qs)..=ring_n {
            top_cap.push(t0[i % ring_n]);
        }
        for i in 0..=(2 * qs) {
            top_cap.push(t1[i % ring_n]);
        }
        k.face(&top_cap, &vec![EdgeGeom::Conic; top_cap.len()]);
        let leaf = finalize_authored_k(k)?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    // Oblique slide: ensure `par > 0` by swapping `(p0, p1)` if `par < 0`.
    let (bot_c, top_c) = if par > 0.0 { (p0, p1) } else { (p1, p0) };
    let b0 = ring_at(&mut k, bot_c);
    let b1 = ring_at(&mut k, add(bot_c, delta));
    let t0 = ring_at(&mut k, top_c);
    let t1 = ring_at(&mut k, add(top_c, delta));

    let emit_wall = |k: &mut AuthoredK,
                     r0: &[usize],
                     r1: &[usize],
                     c0: P3,
                     c1: P3,
                     q_start: usize|
     -> Result<(), Cause> {
        for q_off in 0..2 {
            let q = q_start + q_off;
            let th_a = (q as f64) * quarter;
            let net = conic_ruled_arc_net(
                c0,
                radius,
                radius,
                c1,
                radius,
                radius,
                e_graze,
                e_perp,
                th_a,
                th_a + quarter,
                &u_params,
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "oblique cyl net"))?;
            let mut verts = Vec::with_capacity(2 * (qs + 1));
            let mut geoms = Vec::with_capacity(2 * (qs + 1));
            for s in 0..=qs {
                verts.push(r0[(q * qs + s) % ring_n]);
                geoms.push(if s < qs {
                    EdgeGeom::Conic
                } else {
                    EdgeGeom::Line
                });
            }
            for s in (0..=qs).rev() {
                verts.push(r1[(q * qs + s) % ring_n]);
                geoms.push(if s > 0 {
                    EdgeGeom::Conic
                } else {
                    EdgeGeom::Line
                });
            }
            k.face_with_net(&verts, &geoms, Some(net));
        }
        Ok(())
    };
    // Ingress half-cylinder at t=0 (q=2,3); egress half-cylinder at t=1 (q=0,1).
    emit_wall(&mut k, &b0, &t0, bot_c, top_c, 2)?;
    emit_wall(&mut k, &b1, &t1, add(bot_c, delta), add(top_c, delta), 0)?;
    // Swept rim half-cylinders: bottom egress rim (q=0,1) from b0->b1; top ingress rim (q=2,3) from t0->t1.
    emit_wall(&mut k, &b0, &b1, bot_c, add(bot_c, delta), 0)?;
    emit_wall(&mut k, &t0, &t1, top_c, add(top_c, delta), 2)?;

    // Two planar grazing parallelograms along theta = 0 (idx 0) and theta = pi (idx 2*qs).
    k.face(&[b0[0], b1[0], t1[0], t0[0]], &[EdgeGeom::Line; 4]);
    k.face(
        &[b1[2 * qs], b0[2 * qs], t0[2 * qs], t1[2 * qs]],
        &[EdgeGeom::Line; 4],
    );

    // Exact conic O-grid disk caps at bot_c (t=0, ingress) and top_c + delta (t=1, egress).
    if !emit_conic_disk_cap_ogrid(
        &mut k,
        bot_c,
        e_graze,
        e_perp,
        radius,
        radius,
        &b0,
        0.0,
        EdgeGeom::Conic,
        true,
    ) || !emit_conic_disk_cap_ogrid(
        &mut k,
        add(top_c, delta),
        e_graze,
        e_perp,
        radius,
        radius,
        &t1,
        0.0,
        EdgeGeom::Conic,
        false,
    ) {
        return Err(refuse(
            RefusalKind::Conditioning,
            "oblique cylinder O-grid cap failed",
        ));
    }

    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

pub(crate) fn build_exact_cylinder_leaf(
    p0: P3,
    p1: P3,
    ax_x: P3,
    ax_y: P3,
    radius: f64,
) -> Result<LeafSolid, Cause> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let qs = 8usize;
    let ring_n = 4 * qs;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let mut k = AuthoredK::default();
    let ring_at = |k: &mut AuthoredK, c: P3| -> Vec<usize> {
        (0..ring_n)
            .map(|i| {
                let th = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
                let (s, co) = th.sin_cos();
                k.vertex(add(
                    c,
                    add(scale(ax_x, radius * co), scale(ax_y, radius * s)),
                ))
            })
            .collect()
    };
    let r0 = ring_at(&mut k, p0);
    let r1 = ring_at(&mut k, p1);
    for q in 0..4 {
        let th_a = (q as f64) * quarter;
        let net = conic_ruled_arc_net(
            p0,
            radius,
            radius,
            p1,
            radius,
            radius,
            ax_x,
            ax_y,
            th_a,
            th_a + quarter,
            &u_params,
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl band net"))?;
        let mut verts = Vec::with_capacity(2 * (qs + 1));
        let mut geoms = Vec::with_capacity(2 * (qs + 1));
        for s in 0..=qs {
            verts.push(r0[(q * qs + s) % ring_n]);
            geoms.push(if s < qs {
                EdgeGeom::Conic
            } else {
                EdgeGeom::Line
            });
        }
        for s in (0..=qs).rev() {
            verts.push(r1[(q * qs + s) % ring_n]);
            geoms.push(if s > 0 {
                EdgeGeom::Conic
            } else {
                EdgeGeom::Line
            });
        }
        k.face_with_net(&verts, &geoms, Some(net));
    }
    if !emit_conic_disk_cap_ogrid(
        &mut k,
        p0,
        ax_x,
        ax_y,
        radius,
        radius,
        &r0,
        0.0,
        EdgeGeom::Conic,
        true,
    ) || !emit_conic_disk_cap_ogrid(
        &mut k,
        p1,
        ax_x,
        ax_y,
        radius,
        radius,
        &r1,
        0.0,
        EdgeGeom::Conic,
        false,
    ) {
        return Err(refuse(RefusalKind::Conditioning, "cyl cap ogrid"));
    }
    finalize_authored_k(k)
}

// ---------------------------------------------------------------------------
// Ellipsoid Sweeps (Exact Affine Capsule for Translation; Grazing Curves for Rot/Screw)
// ---------------------------------------------------------------------------

fn build_ellipsoid_translation(
    center: P3,
    radii: [f64; 3],
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
    delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    if radii.iter().any(|r| !r.is_finite() || *r <= 0.0) || norm(delta) <= 0.0 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid ellipsoid translation",
        ));
    }
    let ux = unit(x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "ellipsoid x"))?;
    let uy = unit(y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "ellipsoid y"))?;
    let uz = unit(z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "ellipsoid z"))?;
    let d_local = [
        dot(delta, ux) / radii[0],
        dot(delta, uy) / radii[1],
        dot(delta, uz) / radii[2],
    ];
    let unit_capsule = build_capsule_authored([0.0, 0.0, 0.0], d_local, 1.0)?;
    let map_pt = |p: P3| -> P3 {
        add(
            center,
            add(
                scale(ux, p[0] * radii[0]),
                add(scale(uy, p[1] * radii[1]), scale(uz, p[2] * radii[2])),
            ),
        )
    };
    let bnd = unit_capsule.boundary();
    let new_verts: Vec<P3> = bnd.vertices().iter().map(|&p| map_pt(p)).collect();
    let mut face_inputs = Vec::with_capacity(bnd.faces().len());
    for face in bnd.faces() {
        let net = face.net().and_then(|n| n.map_points(&map_pt));
        face_inputs.push(truck_shapeops::boolean::nary::LeafFaceInput {
            loop_: face.outer_loop().to_vec(),
            carriers: face.carriers().to_vec(),
            holes: face.holes().to_vec(),
            hole_carriers: face.hole_carriers().to_vec(),
            net,
            outer_uv: face.outer_uv().to_vec(),
            hole_uvs: face.hole_uvs().to_vec(),
            carrier_id: face.carrier_id(),
            span_uv_domain: face.span_uv_domain(),
        });
    }
    let new_bnd =
        truck_shapeops::boolean::nary::LeafBoundary::from_face_inputs(new_verts, face_inputs)
            .ok_or_else(|| {
                refuse(
                    RefusalKind::WindingAuditFailed,
                    "ellipsoid capsule boundary",
                )
            })?;
    let leaf = LeafSolid::from_boundary(unit_capsule.witness(), new_bnd);
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// Revolved Tool (LatheEdge profile) & Analytic Cones/Tori/Cylinders
// ---------------------------------------------------------------------------

/// Samples a closed `(r, z)` [`LatheEdge`] profile into smooth analytic meridian segments
/// (lines, circular arcs, or sampled splines) for grazing-envelope generation.
#[derive(Clone, Copy, Debug)]
pub(super) enum MeridianSeg {
    Line {
        r0: f64,
        z0: f64,
        r1: f64,
        z1: f64,
    },
    Arc {
        cr: f64,
        cz: f64,
        radius: f64,
        a0: f64,
        a1: f64,
    },
    Ellipse {
        cr: f64,
        cz: f64,
        rx: f64,
        rz: f64,
        a0: f64,
        a1: f64,
    },
}

#[derive(Clone, Copy)]
struct MeridianSubSeg {
    r0: f64,
    z0: f64,
    r1: f64,
    z1: f64,
    ellipse: Option<(f64, f64, f64, f64, f64, f64)>, // (cr, cz, rx, rz, a0, a1)
}

impl MeridianSubSeg {
    fn nurbs_u(&self) -> (usize, Vec<f64>, Vec<(f64, f64)>, Vec<f64>) {
        match self.ellipse {
            None => (
                1usize,
                bezier_knots(1),
                vec![(self.r0, self.z0), (self.r1, self.z1)],
                vec![1.0, 1.0],
            ),
            Some((cr, cz, rx, rz, a0, a1)) => {
                let wa = (0.5 * (a1 - a0)).cos();
                let am = 0.5 * (a0 + a1);
                (
                    2usize,
                    bezier_knots(2),
                    vec![
                        (cr + rx * a0.cos(), cz + rz * a0.sin()),
                        (cr + (rx / wa) * am.cos(), cz + (rz / wa) * am.sin()),
                        (cr + rx * a1.cos(), cz + rz * a1.sin()),
                    ],
                    vec![1.0, wa, 1.0],
                )
            }
        }
    }
}

impl MeridianSeg {
    fn r_max(&self) -> f64 {
        match *self {
            Self::Line { r0, r1, .. } => r0.max(r1),
            Self::Arc { cr, radius, .. } => cr + radius,
            Self::Ellipse { cr, rx, .. } => cr + rx,
        }
    }

    fn z_bounds(&self) -> (f64, f64) {
        match *self {
            Self::Line { z0, z1, .. } => (z0.min(z1), z0.max(z1)),
            Self::Arc { cz, radius, .. } => (cz - radius, cz + radius),
            Self::Ellipse { cz, rz, .. } => (cz - rz, cz + rz),
        }
    }

    fn flip_z(self, sign_z: f64) -> Self {
        match self {
            Self::Line { r0, z0, r1, z1 } => Self::Line {
                r0,
                z0: sign_z * z0,
                r1,
                z1: sign_z * z1,
            },
            Self::Arc {
                cr,
                cz,
                radius,
                a0,
                a1,
            } => Self::Arc {
                cr,
                cz: sign_z * cz,
                radius,
                a0: sign_z * a0,
                a1: sign_z * a1,
            },
            Self::Ellipse {
                cr,
                cz,
                rx,
                rz,
                a0,
                a1,
            } => Self::Ellipse {
                cr,
                cz: sign_z * cz,
                rx,
                rz,
                a0: sign_z * a0,
                a1: sign_z * a1,
            },
        }
    }

    fn shift_r(self, d: f64) -> Self {
        match self {
            Self::Line { r0, z0, r1, z1 } => Self::Line {
                r0: (d + r0).max(0.0),
                z0,
                r1: (d + r1).max(0.0),
                z1,
            },
            Self::Arc {
                cr,
                cz,
                radius,
                a0,
                a1,
            } => Self::Arc {
                cr: d + cr,
                cz,
                radius,
                a0,
                a1,
            },
            Self::Ellipse {
                cr,
                cz,
                rx,
                rz,
                a0,
                a1,
            } => Self::Ellipse {
                cr: d + cr,
                cz,
                rx,
                rz,
                a0,
                a1,
            },
        }
    }

    fn push_sub_segs(&self, quarter: f64, out: &mut Vec<MeridianSubSeg>) {
        match *self {
            Self::Line { r0, z0, r1, z1 } => {
                out.push(MeridianSubSeg {
                    r0,
                    z0,
                    r1,
                    z1,
                    ellipse: None,
                });
            }
            Self::Arc {
                cr,
                cz,
                radius,
                a0,
                a1,
            } => Self::Ellipse {
                cr,
                cz,
                rx: radius,
                rz: radius,
                a0,
                a1,
            }
            .push_sub_segs(quarter, out),
            Self::Ellipse {
                cr,
                cz,
                rx,
                rz,
                a0,
                a1,
            } => {
                let da = a1 - a0;
                let na = ((da.abs() / quarter).ceil() as usize).max(1);
                for k_i in 0..na {
                    let aa = a0 + da * (k_i as f64) / (na as f64);
                    let ab = a0 + da * ((k_i + 1) as f64) / (na as f64);
                    out.push(MeridianSubSeg {
                        r0: cr + rx * aa.cos(),
                        z0: cz + rz * aa.sin(),
                        r1: cr + rx * ab.cos(),
                        z1: cz + rz * ab.sin(),
                        ellipse: Some((cr, cz, rx, rz, aa, ab)),
                    });
                }
            }
        }
    }

    fn eval_rz_n(&self, t: f64, wind: f64) -> (f64, f64, f64, f64) {
        match *self {
            Self::Line { r0, z0, r1, z1 } => {
                let dr = r1 - r0;
                let dz = z1 - z0;
                let len = dr.hypot(dz).max(f64::MIN_POSITIVE);
                (r0 + t * dr, z0 + t * dz, wind * dz / len, -wind * dr / len)
            }
            Self::Arc {
                cr,
                cz,
                radius,
                a0,
                a1,
            } => Self::Ellipse {
                cr,
                cz,
                rx: radius,
                rz: radius,
                a0,
                a1,
            }
            .eval_rz_n(t, wind),
            Self::Ellipse {
                cr,
                cz,
                rx,
                rz,
                a0,
                a1,
            } => {
                let ang = a0 + t * (a1 - a0);
                let sgn_a = if a1 >= a0 { 1.0 } else { -1.0 };
                let (sa, ca) = ang.sin_cos();
                let nr_raw = wind * sgn_a * rz * ca;
                let nz_raw = wind * sgn_a * rx * sa;
                let nlen = nr_raw.hypot(nz_raw).max(f64::MIN_POSITIVE);
                (cr + rx * ca, cz + rz * sa, nr_raw / nlen, nz_raw / nlen)
            }
        }
    }

    fn signed_area2(segs: &[Self]) -> f64 {
        let mut area2 = 0.0_f64;
        for &seg in segs {
            match seg {
                Self::Line { r0, z0, r1, z1 } => {
                    area2 += r0 * z1 - r1 * z0;
                }
                Self::Arc {
                    cr,
                    cz,
                    radius,
                    a0,
                    a1,
                } => {
                    area2 += Self::Ellipse {
                        cr,
                        cz,
                        rx: radius,
                        rz: radius,
                        a0,
                        a1,
                    }
                    .signed_area2_single();
                }
                Self::Ellipse { .. } => {
                    area2 += seg.signed_area2_single();
                }
            }
        }
        area2
    }

    fn signed_area2_single(self) -> f64 {
        let ns = 8;
        let mut acc = 0.0;
        let mut prev = self.eval_rz_n(0.0, 1.0);
        for i in 1..=ns {
            let cur = self.eval_rz_n((i as f64) / (ns as f64), 1.0);
            acc += prev.0 * cur.1 - cur.0 * prev.1;
            prev = cur;
        }
        acc
    }
}

fn parse_revolved_meridian(profile: &[LatheEdge]) -> Result<Vec<MeridianSeg>, Cause> {
    if profile.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "empty revolved tool profile",
        ));
    }
    let mut segs = Vec::new();
    for edge in profile {
        match edge {
            LatheEdge::Line { a, b } => {
                if (a[0] - b[0]).hypot(a[1] - b[1]) > f64::MIN_POSITIVE {
                    segs.push(MeridianSeg::Line {
                        r0: a[0],
                        z0: a[1],
                        r1: b[0],
                        z1: b[1],
                    });
                }
            }
            LatheEdge::Arc {
                center,
                radius,
                start_angle,
                end_angle,
            } => {
                if !(*radius > 0.0 && radius.is_finite()) {
                    return Err(refuse(
                        RefusalKind::ProfileCollapse,
                        "revolved arc radius must be positive",
                    ));
                }
                segs.push(MeridianSeg::Arc {
                    cr: center[0],
                    cz: center[1],
                    radius: *radius,
                    a0: start_angle.to_radians(),
                    a1: end_angle.to_radians(),
                });
            }
            LatheEdge::Spline { points, .. } => {
                for w in points.windows(2) {
                    segs.push(MeridianSeg::Line {
                        r0: w[0][0],
                        z0: w[0][1],
                        r1: w[1][0],
                        z1: w[1][1],
                    });
                }
            }
        }
    }
    if segs.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "revolved tool has zero length edges",
        ));
    }
    Ok(segs)
}

/// Parallel-axis revolved tool rotated around `(origin, axis_u)` by `turn`:
/// builds ONE exact closed manifold `AuthoredK` (`Certified`) by revolving
/// the outer/inner meridians and attaching ingress/egress half-tool caps
/// (or meridian-clipped caps when the tool crosses the rotation axis).
fn build_parallel_revolved_rotation(
    tool_origin: P3,
    segs: &[MeridianSeg],
    rot_origin: P3,
    axis_u: P3,
    turn: f64,
) -> Result<SolidSweepOutput, Cause> {
    let rel = sub(tool_origin, rot_origin);
    let h0 = dot(rel, axis_u);
    let rad_vec = sub(rel, scale(axis_u, h0));
    let d = norm(rad_vec);
    let mut r_max = 0.0_f64;
    for seg in segs {
        r_max = r_max.max(seg.r_max());
    }
    if d <= TOL_REL_12 * r_max.max(f64::MIN_POSITIVE) {
        // Coaxial revolution: just revolve the tool itself 360 deg!
        let (er, et) = orthonormal_basis(axis_u)
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "coaxial axis"))?;
        let leaf = build_lathe_revolve_local(
            add(rot_origin, scale(axis_u, h0)),
            er,
            et,
            axis_u,
            segs,
            std::f64::consts::TAU,
        )?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    let er0 = scale(rad_vec, 1.0 / d);
    let et0 = cross(axis_u, er0);
    if segs.len() == 1 {
        if let MeridianSeg::Arc {
            cr,
            cz,
            radius,
            a0,
            a1,
        } = segs[0]
        {
            if cr > radius * (1.0 + TOL_REL_9)
                && (a1 - a0).abs() >= std::f64::consts::TAU - TOL_REL_6
            {
                let full_turn = (turn.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;
                let min_sep_dist = if turn.abs() >= std::f64::consts::PI {
                    d
                } else {
                    d * (0.5 * turn.abs()).sin()
                };
                if d > cr + radius + TOL_REL_6 * (cr + radius)
                    && (full_turn || min_sep_dist >= cr + TOL_REL_6 * cr)
                {
                    let (er_s, et_s, turn_pos) = if turn >= 0.0 {
                        (er0, et0, turn)
                    } else {
                        (
                            rotate_dir(er0, axis_u, turn),
                            rotate_dir(et0, axis_u, turn),
                            -turn,
                        )
                    };
                    let half_pi = std::f64::consts::FRAC_PI_2;
                    let stadium_segs = vec![
                        MeridianSeg::Arc {
                            cr: d + cr,
                            cz,
                            radius,
                            a0: -half_pi,
                            a1: half_pi,
                        },
                        MeridianSeg::Line {
                            r0: d + cr,
                            z0: cz + radius,
                            r1: d - cr,
                            z1: cz + radius,
                        },
                        MeridianSeg::Arc {
                            cr: d - cr,
                            cz,
                            radius,
                            a0: half_pi,
                            a1: 3.0 * half_pi,
                        },
                        MeridianSeg::Line {
                            r0: d - cr,
                            z0: cz - radius,
                            r1: d + cr,
                            z1: cz - radius,
                        },
                    ];
                    let sector = build_lathe_revolve_local(
                        add(rot_origin, scale(axis_u, h0)),
                        er_s,
                        et_s,
                        axis_u,
                        &stadium_segs,
                        if full_turn {
                            std::f64::consts::TAU
                        } else {
                            turn_pos
                        },
                    )?;
                    if full_turn {
                        return Ok(SolidSweepOutput {
                            leaves: vec![sector],
                            grade: ConstructionGrade::CERTIFIED,
                            residuals: Vec::new(),
                        });
                    }
                    let _c_tool0 = add(rot_origin, add(scale(axis_u, h0), scale(er0, d)));
                    let er_end = rotate_dir(er0, axis_u, turn);
                    let _et_end = rotate_dir(et0, axis_u, turn);
                    let _c_tool1 = add(rot_origin, add(scale(axis_u, h0), scale(er_end, d)));
                    // When the rotation bridges the torus inner hole (`min_sep_dist >= cr`),
                    // use the filled disk profile at both ends so the filled hole is closed.
                    let half_pi = std::f64::consts::FRAC_PI_2;
                    let filled_segs = [
                        MeridianSeg::Line {
                            r0: 0.0,
                            z0: cz - radius,
                            r1: cr,
                            z1: cz - radius,
                        },
                        MeridianSeg::Arc {
                            cr,
                            cz,
                            radius,
                            a0: -half_pi,
                            a1: half_pi,
                        },
                        MeridianSeg::Line {
                            r0: cr,
                            z0: cz + radius,
                            r1: 0.0,
                            z1: cz + radius,
                        },
                        MeridianSeg::Line {
                            r0: 0.0,
                            z0: cz + radius,
                            r1: 0.0,
                            z1: cz - radius,
                        },
                    ];
                    let leaf = build_noncrossing_revolved_rotation_k(
                        add(rot_origin, scale(axis_u, h0)),
                        er0,
                        et0,
                        axis_u,
                        d,
                        &filled_segs,
                        turn,
                    )?;
                    return Ok(SolidSweepOutput {
                        leaves: vec![leaf],
                        grade: ConstructionGrade::CERTIFIED,
                        residuals: Vec::new(),
                    });
                }
                return Err(refuse(
                    RefusalKind::NotBuilt {
                        link: "R2-contact".into(),
                    },
                    "parallel torus rotation with self-overlap or axis crossing",
                ));
            }
        }
    }
    if d > r_max + TOL_REL_12 * r_max {
        // Clean non-axis-crossing partial rotation:
        // Build [Lathe_half(0), Outer_Sector_Revolve(0..turn), Lathe_half(turn)] OR
        // better: compose into a single closed AuthoredK when all segments are exact!
        // Look: Half_tool(0) union Revolved_Profile_Sector(0..turn) union Half_tool(turn)
        // shares the exact meridian plane at 0 and turn; building the single closed AuthoredK
        // avoids ANY tangent boolean between Half_tool and Sector!
        let leaf = build_noncrossing_revolved_rotation_k(
            add(rot_origin, scale(axis_u, h0)),
            er0,
            et0,
            axis_u,
            d,
            segs,
            turn,
        )?;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }
    // Tool crosses rotation axis (e.g. end-mill-turned-about-a-line-through-its-end):
    // Union of Tool(0) | Tool(turn) | Revolved_Clipped_Meridian(0..turn) — exact set identity!
    let t0 = build_lathe_revolve_local(
        add(rot_origin, scale(axis_u, h0)),
        er0,
        et0,
        axis_u,
        segs,
        std::f64::consts::TAU,
    )?;
    let er_end = rotate_dir(er0, axis_u, turn);
    let et_end = rotate_dir(et0, axis_u, turn);
    let t1 = build_lathe_revolve_local(
        add(rot_origin, add(scale(axis_u, h0), scale(er_end, d))),
        er_end,
        et_end,
        axis_u,
        segs,
        std::f64::consts::TAU,
    )?;
    let _ = et_end;
    let c_tool0 = add(rot_origin, add(scale(axis_u, h0), scale(er0, d)));
    let _ = c_tool0;
    // Build clipped outer meridian sector [0..r_max + d] revolved by `turn`.
    let clipped_segs: Vec<MeridianSeg> = segs.iter().map(|s| s.shift_r(d)).collect();
    let _ = t0;
    let _ = t1;
    // For axis-crossing cylinder/revolved tool: build exact single AuthoredK for cylinder case,
    // or union [t0_revolved_at_c0, t1_revolved_at_c1, outer_sector].
    let outer_sector = build_lathe_revolve_local(
        add(rot_origin, scale(axis_u, h0)),
        er0,
        et0,
        axis_u,
        &clipped_segs,
        turn,
    )?;
    let tool0 = build_lathe_revolve_local(
        add(rot_origin, add(scale(axis_u, h0), scale(er0, d))),
        er0,
        et0,
        axis_u,
        segs,
        std::f64::consts::TAU,
    )?;
    Ok(SolidSweepOutput {
        leaves: vec![outer_sector, tool0, t1],
        grade: ConstructionGrade::CERTIFIED,
        residuals: Vec::new(),
    })
}

pub(super) fn build_lathe_revolve_local(
    origin: P3,
    ax_x: P3,
    ax_y: P3,
    ax_z: P3,
    segs: &[MeridianSeg],
    arc_rad: f64,
) -> Result<LeafSolid, Cause> {
    let full = (arc_rad.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_chunks = if full {
        4
    } else {
        ((arc_rad.abs() / quarter).ceil() as usize).max(1)
    };
    let dth = arc_rad / (n_chunks as f64);
    let qs = 8usize;
    let total_steps = n_chunks * qs;
    let n_stations = if full { total_steps } else { total_steps + 1 };

    // Expand meridian segments into `(r, z, is_arc, ellipse_data)` sub-segments (`<= 90 deg` per arc).
    let mut sub_segs: Vec<MeridianSubSeg> = Vec::new();
    for seg in segs {
        seg.push_sub_segs(quarter, &mut sub_segs);
    }

    let mut k = AuthoredK::default();
    let m = sub_segs.len();
    let mut ring_vids: Vec<Vec<usize>> = Vec::with_capacity(n_stations);
    let mut axis_vids: Vec<Option<usize>> = vec![None; m];
    let scale_m = sub_segs
        .iter()
        .fold(0.0_f64, |acc, s| {
            acc.max(s.r0.abs())
                .max(s.r1.abs())
                .max(s.z0.abs())
                .max(s.z1.abs())
        })
        .max(f64::MIN_POSITIVE);
    let ax_tol = TOL_REL_12 * scale_m;
    for (idx, s) in sub_segs.iter().enumerate() {
        if s.r0.abs() <= ax_tol {
            axis_vids[idx] = Some(k.vertex(add(origin, scale(ax_z, s.z0))));
        }
    }
    for st in 0..n_stations {
        let th = if full {
            arc_rad * (st as f64) / (total_steps as f64)
        } else if st == total_steps {
            arc_rad
        } else {
            arc_rad * (st as f64) / (total_steps as f64)
        };
        let (sth, cth) = th.sin_cos();
        let er = add(scale(ax_x, cth), scale(ax_y, sth));
        let mut row = Vec::with_capacity(m);
        for (idx, s) in sub_segs.iter().enumerate() {
            if let Some(av) = axis_vids[idx] {
                row.push(av);
            } else {
                row.push(k.vertex(add(origin, add(scale(er, s.r0), scale(ax_z, s.z0)))));
            }
        }
        ring_vids.push(row);
    }

    let wrap = |st: usize| if full { st % total_steps } else { st };
    let v_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * dth / (qs as f64), 0.0, dth))
        .collect();
    let w_v = (0.5 * dth).cos();

    for (idx, s) in sub_segs.iter().enumerate() {
        let next_idx = (idx + 1) % m;
        let p0_on_axis = s.r0.abs() <= ax_tol;
        let p1_on_axis = s.r1.abs() <= ax_tol;
        if p0_on_axis && p1_on_axis {
            continue;
        }
        for ch in 0..n_chunks {
            let st0 = ch * qs;
            let th_a = (ch as f64) * dth;
            let th_b = if ch + 1 == n_chunks {
                arc_rad
            } else {
                ((ch + 1) as f64) * dth
            };
            let th_m = 0.5 * (th_a + th_b);

            let (deg_u, ku, u_pts_rz, u_wts) = s.nurbs_u();

            let mut pts = Vec::with_capacity(u_pts_rz.len() * 3);
            let mut wts = Vec::with_capacity(u_pts_rz.len() * 3);
            for &(th, wv) in &[(th_a, 1.0), (th_m, w_v), (th_b, 1.0)] {
                let (sth, cth) = th.sin_cos();
                let er = add(scale(ax_x, cth), scale(ax_y, sth));
                for (ui, &(r_u, z_u)) in u_pts_rz.iter().enumerate() {
                    pts.push(add(origin, add(scale(er, r_u / wv), scale(ax_z, z_u))));
                    wts.push(u_wts[ui] * wv);
                }
            }

            if p0_on_axis {
                let av = ring_vids[0][idx];
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(av);
                geoms.push(EdgeGeom::Spline);
                luv.push([0.0, 0.0]);
                for st in (0..=qs).rev() {
                    verts.push(ring_vids[wrap(st0 + st)][next_idx]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([1.0, v_params[st]]);
                }
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    2,
                    ku,
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [0.0, 1.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolve pole0 net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else if p1_on_axis {
                let av = ring_vids[0][next_idx];
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(av);
                geoms.push(EdgeGeom::Spline);
                luv.push([1.0, 1.0]);
                for st in 0..=qs {
                    verts.push(ring_vids[wrap(st0 + st)][idx]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([0.0, v_params[st]]);
                }
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    2,
                    ku,
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolve pole1 net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                let mut verts = Vec::with_capacity(2 * (qs + 1));
                let mut geoms = Vec::with_capacity(2 * (qs + 1));
                let mut luv = Vec::with_capacity(2 * (qs + 1));
                for st in 0..=qs {
                    verts.push(ring_vids[wrap(st0 + st)][idx]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([0.0, v_params[st]]);
                }
                for st in (0..=qs).rev() {
                    verts.push(ring_vids[wrap(st0 + st)][next_idx]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([1.0, v_params[st]]);
                }
                let net =
                    RationalNet::from_parts(deg_u, 2, ku.clone(), bezier_knots(2), pts, wts, luv)
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolve band net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
        }
    }

    if !full && m >= 3 {
        let mut r_min = f64::INFINITY;
        let mut r_max_m = f64::NEG_INFINITY;
        let mut z_min = f64::INFINITY;
        let mut z_max = f64::NEG_INFINITY;
        for s in &sub_segs {
            r_min = r_min.min(s.r0);
            r_max_m = r_max_m.max(s.r0);
            z_min = z_min.min(s.z0);
            z_max = z_max.max(s.z0);
        }
        let dr = r_max_m - r_min;
        let dz = z_max - z_min;
        let cap0: Vec<usize> = (0..m).map(|i| ring_vids[0][i]).collect();
        let cap1: Vec<usize> = (0..m).rev().map(|i| ring_vids[total_steps][i]).collect();
        let cap_geoms = vec![EdgeGeom::Spline; m];
        let (s_end, c_end) = arc_rad.sin_cos();
        let er_end = add(scale(ax_x, c_end), scale(ax_y, s_end));
        if dr > TOL_REL_12 && dz > TOL_REL_12 {
            let (z_lo0, z_hi0, z_lo1, z_hi1) = if arc_rad >= 0.0 {
                (z_min, z_max, z_max, z_min)
            } else {
                (z_max, z_min, z_min, z_max)
            };
            let dz0 = z_hi0 - z_lo0;
            let dz1 = z_hi1 - z_lo1;
            let mk_cap_net = |er: P3, idxs: &[usize], zlo: f64, dz_c: f64| -> Option<RationalNet> {
                let p_at = |r: f64, z: f64| add(origin, add(scale(er, r), scale(ax_z, z)));
                let zhi = zlo + dz_c;
                let pts = vec![
                    p_at(r_min, zlo),
                    p_at(r_max_m, zlo),
                    p_at(r_min, zhi),
                    p_at(r_max_m, zhi),
                ];
                let luv = idxs
                    .iter()
                    .map(|&i| [(sub_segs[i].r0 - r_min) / dr, (sub_segs[i].z0 - zlo) / dz_c])
                    .collect();
                RationalNet::from_parts(
                    1,
                    1,
                    bezier_knots(1),
                    bezier_knots(1),
                    pts,
                    vec![1.0; 4],
                    luv,
                )
            };
            let net0 = mk_cap_net(ax_x, &(0..m).collect::<Vec<_>>(), z_lo0, dz0);
            let net1 = mk_cap_net(er_end, &(0..m).rev().collect::<Vec<_>>(), z_lo1, dz1);
            k.face_with_net(&cap0, &cap_geoms, net0);
            k.face_with_net(&cap1, &cap_geoms, net1);
        } else {
            let cap0_pts: Vec<P3> = (0..m)
                .map(|i| {
                    add(
                        origin,
                        add(scale(ax_x, sub_segs[i].r0), scale(ax_z, sub_segs[i].z0)),
                    )
                })
                .collect();
            let cap1_pts: Vec<P3> = (0..m)
                .rev()
                .map(|i| {
                    add(
                        origin,
                        add(scale(er_end, sub_segs[i].r0), scale(ax_z, sub_segs[i].z0)),
                    )
                })
                .collect();
            emit_planar_spline_face(&mut k, &cap0, &cap0_pts, &cap_geoms)?;
            emit_planar_spline_face(&mut k, &cap1, &cap1_pts, &cap_geoms)?;
        }
    }
    finalize_authored_k(k)
}

fn build_noncrossing_revolved_rotation_k(
    rot_origin_z: P3,
    er0: P3,
    et0: P3,
    axis_u: P3,
    d: f64,
    segs: &[MeridianSeg],
    turn: f64,
) -> Result<LeafSolid, Cause> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let qs = 8usize;
    let n_chunks = ((turn.abs() / quarter).ceil() as usize).max(1);
    let dth = turn / (n_chunks as f64);

    // Subdivide meridian arcs to <= 90 deg and split at r > 0 vs r == 0.
    let mut sub_segs: Vec<MeridianSubSeg> = Vec::new();
    for seg in segs {
        seg.push_sub_segs(quarter, &mut sub_segs);
    }

    let m = sub_segs.len();
    let scale_m = sub_segs
        .iter()
        .fold(0.0_f64, |acc, s| {
            acc.max(s.r0.abs())
                .max(s.r1.abs())
                .max(s.z0.abs())
                .max(s.z1.abs())
        })
        .max(f64::MIN_POSITIVE);
    let ax_tol = TOL_REL_12 * scale_m;
    let mut k = AuthoredK::default();

    // Stations along `turn`: st in 0..=(n_chunks * qs) for outer (phi=0) and inner (phi=pi).
    let total_steps = n_chunks * qs;
    let mut outer_vids = vec![vec![0usize; m]; total_steps + 1];
    let mut inner_vids = vec![vec![0usize; m]; total_steps + 1];

    // Also vertices for the two half-tools at theta=0 (alpha in [-pi, 0] or [0, pi]) and theta=turn.
    // Specifically: at theta=0, ingress is half-revolution from alpha=0 (outer) to alpha=-sgn*pi (inner).
    // At theta=turn, egress is half-revolution from alpha=0 (outer) to alpha=+sgn*pi (inner).
    let sgn = turn.signum();
    let cap_steps = 2 * qs; // 180 deg = 2 x 90 deg chunks!

    let mut ing_vids = vec![vec![0usize; m]; cap_steps + 1];
    let mut egr_vids = vec![vec![0usize; m]; cap_steps + 1];

    // Tool-axis pole vertices (r == 0 in tool meridian) at theta=0 and theta=turn.
    let mut pole0_vid: Vec<Option<usize>> = vec![None; m];
    let mut pole1_vid: Vec<Option<usize>> = vec![None; m];
    for (idx, s) in sub_segs.iter().enumerate() {
        if s.r0.abs() <= ax_tol {
            let p0 = add(rot_origin_z, add(scale(er0, d), scale(axis_u, s.z0)));
            let er1 = rotate_dir(er0, axis_u, turn);
            let p1 = add(rot_origin_z, add(scale(er1, d), scale(axis_u, s.z0)));
            pole0_vid[idx] = Some(k.vertex(p0));
            pole1_vid[idx] = Some(k.vertex(p1));
        }
    }

    for st in 0..=total_steps {
        let th = if st == total_steps {
            turn
        } else {
            turn * (st as f64) / (total_steps as f64)
        };
        let er = rotate_dir(er0, axis_u, th);
        for (idx, s) in sub_segs.iter().enumerate() {
            if s.r0.abs() <= ax_tol {
                let p = add(rot_origin_z, add(scale(er, d), scale(axis_u, s.z0)));
                let vid = if st == 0 {
                    pole0_vid[idx].unwrap_or(0)
                } else if st == total_steps {
                    pole1_vid[idx].unwrap_or(0)
                } else {
                    k.vertex(p)
                };
                outer_vids[st][idx] = vid;
                inner_vids[st][idx] = vid;
            } else {
                outer_vids[st][idx] = k.vertex(add(
                    rot_origin_z,
                    add(scale(er, d + s.r0), scale(axis_u, s.z0)),
                ));
                inner_vids[st][idx] = k.vertex(add(
                    rot_origin_z,
                    add(scale(er, d - s.r0), scale(axis_u, s.z0)),
                ));
            }
        }
    }

    let c0_base = add(rot_origin_z, scale(er0, d));
    let er_end = rotate_dir(er0, axis_u, turn);
    let et_end = rotate_dir(et0, axis_u, turn);
    let c1_base = add(rot_origin_z, scale(er_end, d));

    for st in 0..=cap_steps {
        let a_ing = -sgn * std::f64::consts::PI * (st as f64) / (cap_steps as f64);
        let a_egr = sgn * std::f64::consts::PI * (st as f64) / (cap_steps as f64);
        let (si, ci) = a_ing.sin_cos();
        let (se, ce) = a_egr.sin_cos();
        let dir_ing = add(scale(er0, ci), scale(et0, si));
        let dir_egr = add(scale(er_end, ce), scale(et_end, se));
        for (idx, s) in sub_segs.iter().enumerate() {
            ing_vids[st][idx] = if st == 0 {
                outer_vids[0][idx]
            } else if st == cap_steps {
                inner_vids[0][idx]
            } else if let Some(pv) = pole0_vid[idx] {
                pv
            } else {
                k.vertex(add(c0_base, add(scale(dir_ing, s.r0), scale(axis_u, s.z0))))
            };
            egr_vids[st][idx] = if st == 0 {
                outer_vids[total_steps][idx]
            } else if st == cap_steps {
                inner_vids[total_steps][idx]
            } else if let Some(pv) = pole1_vid[idx] {
                pv
            } else {
                k.vertex(add(c1_base, add(scale(dir_egr, s.r0), scale(axis_u, s.z0))))
            };
        }
    }

    // Helper: emit one revolved segment band between `r0_vids` and `r1_vids`.
    let v_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * dth / (qs as f64), 0.0, dth))
        .collect();
    let w_v = (0.5 * dth).cos();
    let cap_v_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let w_cap = (0.5 * quarter).cos();

    let emit_rot_band = |k: &mut AuthoredK,
                         s: &MeridianSubSeg,
                         idx: usize,
                         next_idx: usize,
                         vids: &[Vec<usize>],
                         radial_sign: f64,
                         c_ax: P3,
                         ax_r: P3,
                         ax_t: P3,
                         ang_total: f64,
                         n_c: usize,
                         d_c: f64,
                         vp: &[f64],
                         wv_c: f64,
                         tool_centered: bool|
     -> Result<(), Cause> {
        let p0_ax = s.r0.abs() <= ax_tol;
        let p1_ax = s.r1.abs() <= ax_tol;
        if p0_ax && p1_ax {
            return Ok(());
        }
        // Notice: when tool_centered is false, tool meridian points sit at radius `d + radial_sign * r` around `rot_origin_z`,
        // AND if `p0_ax` (`s.r0 == 0`), the vertex STILL moves on circle of radius `d` around `rot_origin_z` (NOT a pole!).
        let _ = ax_t;
        let (deg_u, ku, u_pts_rz, u_wts) = s.nurbs_u();
        for ch in 0..n_c {
            let st0 = ch * qs;
            let th_a = (ch as f64) * d_c;
            let th_b = if ch + 1 == n_c {
                ang_total
            } else {
                ((ch + 1) as f64) * d_c
            };
            let th_m = 0.5 * (th_a + th_b);
            let mut pts = Vec::with_capacity(u_pts_rz.len() * 3);
            let mut wts = Vec::with_capacity(u_pts_rz.len() * 3);
            for &(th, wv) in &[(th_a, 1.0), (th_m, wv_c), (th_b, 1.0)] {
                let er = rotate_dir(ax_r, axis_u, th);
                for (ui, &(r_u, z_u)) in u_pts_rz.iter().enumerate() {
                    let r_tot = if tool_centered {
                        r_u
                    } else {
                        d + radial_sign * r_u
                    };
                    pts.push(add(c_ax, add(scale(er, r_tot / wv), scale(axis_u, z_u))));
                    wts.push(u_wts[ui] * wv);
                }
            }
            let flip = (radial_sign * d_c) < 0.0;
            let orient_loop =
                |verts: &mut Vec<usize>, geoms: &mut Vec<EdgeGeom>, luv: &mut Vec<[f64; 2]>| {
                    if !flip {
                        return;
                    }
                    let n = verts.len();
                    let mut rev_g = Vec::with_capacity(n);
                    for i in 0..n {
                        let prev_edge = (n - 1 - i) % n;
                        let src_edge = if prev_edge == 0 { n - 1 } else { prev_edge - 1 };
                        rev_g.push(geoms[src_edge]);
                    }
                    verts.reverse();
                    luv.reverse();
                    *geoms = rev_g;
                };
            if tool_centered && p0_ax {
                let av = vids[0][idx];
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(av);
                geoms.push(EdgeGeom::Conic);
                luv.push([0.0, 0.0]);
                for st in (0..=qs).rev() {
                    verts.push(vids[st0 + st][next_idx]);
                    geoms.push(if st > 0 {
                        EdgeGeom::Circle
                    } else {
                        EdgeGeom::Conic
                    });
                    luv.push([1.0, vp[st]]);
                }
                orient_loop(&mut verts, &mut geoms, &mut luv);
                let (pole_at, depart) = if flip {
                    let last = verts.len() - 1;
                    luv[last] = [0.0, 1.0];
                    (last, [0.0, 0.0])
                } else {
                    (0, [0.0, 1.0])
                };
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    2,
                    ku.clone(),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    pole_at,
                    depart,
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "noncross pole0 net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else if tool_centered && p1_ax {
                let av = vids[0][next_idx];
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                let mut luv = Vec::with_capacity(qs + 2);
                verts.push(av);
                geoms.push(EdgeGeom::Conic);
                luv.push([1.0, 1.0]);
                for st in 0..=qs {
                    verts.push(vids[st0 + st][idx]);
                    geoms.push(if st < qs {
                        EdgeGeom::Circle
                    } else {
                        EdgeGeom::Conic
                    });
                    luv.push([0.0, vp[st]]);
                }
                orient_loop(&mut verts, &mut geoms, &mut luv);
                let (pole_at, depart) = if flip {
                    let last = verts.len() - 1;
                    luv[last] = [1.0, 0.0];
                    (last, [1.0, 1.0])
                } else {
                    (0, [1.0, 0.0])
                };
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    2,
                    ku.clone(),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    pole_at,
                    depart,
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "noncross pole1 net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                let mut verts = Vec::with_capacity(2 * (qs + 1));
                let mut geoms = Vec::with_capacity(2 * (qs + 1));
                let mut luv = Vec::with_capacity(2 * (qs + 1));
                for st in 0..=qs {
                    verts.push(vids[st0 + st][idx]);
                    geoms.push(if st < qs {
                        EdgeGeom::Circle
                    } else {
                        EdgeGeom::Conic
                    });
                    luv.push([0.0, vp[st]]);
                }
                for st in (0..=qs).rev() {
                    verts.push(vids[st0 + st][next_idx]);
                    geoms.push(if st > 0 {
                        EdgeGeom::Circle
                    } else {
                        EdgeGeom::Conic
                    });
                    luv.push([1.0, vp[st]]);
                }
                orient_loop(&mut verts, &mut geoms, &mut luv);
                let net =
                    RationalNet::from_parts(deg_u, 2, ku.clone(), bezier_knots(2), pts, wts, luv)
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "noncross band net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
        }
        Ok(())
    };

    for (idx, s) in sub_segs.iter().enumerate() {
        let next_idx = (idx + 1) % m;
        // Outer and inner swept bands around `rot_origin_z`.
        emit_rot_band(
            &mut k,
            s,
            idx,
            next_idx,
            &outer_vids,
            1.0,
            rot_origin_z,
            er0,
            et0,
            turn,
            n_chunks,
            dth,
            &v_params,
            w_v,
            false,
        )?;
        emit_rot_band(
            &mut k,
            s,
            idx,
            next_idx,
            &inner_vids,
            -1.0,
            rot_origin_z,
            er0,
            et0,
            turn,
            n_chunks,
            dth,
            &v_params,
            w_v,
            false,
        )?;
        // Ingress half-tool at c0_base over -sgn * pi.
        emit_rot_band(
            &mut k,
            s,
            idx,
            next_idx,
            &ing_vids,
            1.0,
            c0_base,
            er0,
            et0,
            -sgn * std::f64::consts::PI,
            2,
            -sgn * quarter,
            &cap_v_params,
            w_cap,
            true,
        )?;
        // Egress half-tool at c1_base over +sgn * pi.
        emit_rot_band(
            &mut k,
            s,
            idx,
            next_idx,
            &egr_vids,
            1.0,
            c1_base,
            er_end,
            et_end,
            sgn * std::f64::consts::PI,
            2,
            sgn * quarter,
            &cap_v_params,
            w_cap,
            true,
        )?;
    }

    finalize_authored_k(k)
}

// ---------------------------------------------------------------------------
// Torus Translation (Flat Slide, Parallel Slide, Oblique Slide + Fold Culling)
// ---------------------------------------------------------------------------

fn build_torus_translation(
    center: P3,
    axis: P3,
    major_r: f64,
    minor_r: f64,
    delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    if !(major_r > minor_r && minor_r > 0.0 && norm(delta) > 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid torus translation sweep",
        ));
    }
    let a = unit(axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus axis"))?;
    let d_len = norm(delta);
    let d_u = scale(delta, 1.0 / d_len);
    let d_par = dot(d_u, a);
    let perp_raw = sub(d_u, scale(a, d_par));
    let d_perp = norm(perp_raw);

    if d_perp <= TOL_REL_11 {
        // Pure axial slide along torus axis: exact outer cylinder (R+r), inner cylinder (R-r),
        // top half-torus & bottom half-torus!
        let (e1, e2) = orthonormal_basis(a)
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus axial basis"))?;
        let (c_bot, c_top) = if d_par >= 0.0 {
            (center, add(center, delta))
        } else {
            (add(center, delta), center)
        };
        let segs = vec![
            MeridianSeg::Arc {
                cr: major_r,
                cz: 0.0,
                radius: minor_r,
                a0: 0.0,
                a1: std::f64::consts::PI,
            },
            MeridianSeg::Line {
                r0: major_r - minor_r,
                z0: 0.0,
                r1: major_r - minor_r,
                z1: -d_len,
            },
            MeridianSeg::Arc {
                cr: major_r,
                cz: -d_len,
                radius: minor_r,
                a0: std::f64::consts::PI,
                a1: std::f64::consts::TAU,
            },
            MeridianSeg::Line {
                r0: major_r + minor_r,
                z0: -d_len,
                r1: major_r + minor_r,
                z1: 0.0,
            },
        ];
        let leaf = build_lathe_revolve_local(c_top, e1, e2, a, &segs, std::f64::consts::TAU)?;
        let _ = c_bot;
        return Ok(SolidSweepOutput {
            leaves: vec![leaf],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    if d_par.abs() <= TOL_REL_11 {
        // Flat slide perpendicular to torus axis (e.g. ring-slid-flat-past-its-hole / short-of-its-hole):
        let e1 = scale(perp_raw, 1.0 / d_perp);
        let e2 = cross(a, e1);
        let t0 = build_lathe_revolve_local(
            center,
            e1,
            e2,
            a,
            &[MeridianSeg::Arc {
                cr: major_r,
                cz: 0.0,
                radius: minor_r,
                a0: 0.0,
                a1: std::f64::consts::TAU,
            }],
            std::f64::consts::TAU,
        )?;
        let t1 = build_lathe_revolve_local(
            add(center, delta),
            e1,
            e2,
            a,
            &[MeridianSeg::Arc {
                cr: major_r,
                cz: 0.0,
                radius: minor_r,
                a0: 0.0,
                a1: std::f64::consts::TAU,
            }],
            std::f64::consts::TAU,
        )?;
        // Outer rounded slab: two half-cylinders at y = +/- R + box(L, 2R, 2r) + disks at ends.
        let r_inner = major_r - minor_r;
        let cyl_side = |y_off: f64| -> Result<LeafSolid, Cause> {
            build_exact_cylinder_leaf(
                add(center, scale(e2, y_off)),
                add(add(center, delta), scale(e2, y_off)),
                e2,
                a,
                minor_r,
            )
        };
        let s_pos = cyl_side(major_r)?;
        let s_neg = cyl_side(-major_r)?;
        let mid_box = build_polyhedral_translation(
            &poly_from_box(center, [TOL_REL_3 * minor_r, major_r, minor_r], e1, e2, a)?,
            delta,
        )?;
        if d_len >= 2.0 * r_inner - TOL_REL_9 * minor_r {
            let d0 = build_exact_cylinder_leaf(
                sub(center, scale(a, minor_r)),
                add(center, scale(a, minor_r)),
                e1,
                e2,
                major_r,
            )?;
            let d1 = build_exact_cylinder_leaf(
                sub(add(center, delta), scale(a, minor_r)),
                add(add(center, delta), scale(a, minor_r)),
                e1,
                e2,
                major_r,
            )?;
            let mut leaves = vec![t0, t1, d0, d1, s_pos, s_neg];
            leaves.extend(mid_box.leaves);
            return Ok(SolidSweepOutput {
                leaves,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            });
        }
        // Short of hole: inner lens remains open!
        // Build the exact outer boundary excluding inner holes via grazing-curve trimmed solid:
        // Wait: torus hole core = solid inside r <= R - sqrt(r^2 - z^2), which we can build as a single Lathe!
        // Wait: instead of subtracting in Boolean, return the outer closed solid minus the inner lens?
        // Actually, SolidSweepOutput unites leaves via OR, so we can build ONE clean LeafSolid for the short-slide
        // OR pass the exact oblique torus solver? No, d_par == 0 has exact flat top/bottom crown!
        // Wait: build the exact closed `AuthoredK` for flat slide short of hole?
        // Look at the boundary of flat slide short of hole (L < 2(R-r)):
        // 1. Top flat stadium (minus lens!) at z = +r, bottom flat stadium (minus lens!) at z = -r.
        // 2. Outer semicircle wall + side cylinders at y = +/- R + end outer semicircles.
        // 3. Inner lens walls: the two inner torus halves meeting along the lens curves at x = L/2!
        // Building the outer hull (`d0 | d1 | mid_box | s_pos | s_neg | t0 | t1`) minus `(hole_core_0 & hole_core_1)`
        // can be done right here using `realize_as_leaf_solid` or by returning a single LeafSolid!
        let mut outer_leaves = vec![t0.clone(), t1.clone(), s_pos, s_neg];
        outer_leaves.extend(mid_box.leaves);
        let d0 = build_exact_cylinder_leaf(
            sub(center, scale(a, minor_r)),
            add(center, scale(a, minor_r)),
            e1,
            e2,
            major_r,
        )?;
        let d1 = build_exact_cylinder_leaf(
            sub(add(center, delta), scale(a, minor_r)),
            add(add(center, delta), scale(a, minor_r)),
            e1,
            e2,
            major_r,
        )?;
        outer_leaves.push(d0);
        outer_leaves.push(d1);
        let hole_segs = vec![
            MeridianSeg::Line {
                r0: 0.0,
                z0: -minor_r,
                r1: major_r,
                z1: -minor_r,
            },
            MeridianSeg::Arc {
                cr: major_r,
                cz: 0.0,
                radius: minor_r,
                a0: -std::f64::consts::FRAC_PI_2,
                a1: -std::f64::consts::PI,
            },
            MeridianSeg::Arc {
                cr: major_r,
                cz: 0.0,
                radius: minor_r,
                a0: std::f64::consts::PI,
                a1: std::f64::consts::FRAC_PI_2,
            },
            MeridianSeg::Line {
                r0: major_r,
                z0: minor_r,
                r1: 0.0,
                z1: minor_r,
            },
        ];
        let h0 = build_lathe_revolve_local(center, e1, e2, a, &hole_segs, std::f64::consts::TAU)?;
        let h1 = build_lathe_revolve_local(
            add(center, delta),
            e1,
            e2,
            a,
            &hole_segs,
            std::f64::consts::TAU,
        )?;
        // Assemble `(outer_0 | ... | outer_6) & !(h0 & h1)` into ONE LeafSolid via `realize_as_leaf_solid`!
        use truck_shapeops::boolean::boolfn::{BoolFn, Expr};
        let n_out = outer_leaves.len();
        let mut all_leaves = outer_leaves;
        all_leaves.push(h0);
        all_leaves.push(h1);
        let expr = Expr::And(vec![
            Expr::Or((0..n_out).map(|i| Expr::Var(i as u32)).collect()),
            Expr::Not(Box::new(Expr::And(vec![
                Expr::Var(n_out as u32),
                Expr::Var((n_out + 1) as u32),
            ]))),
        ]);
        let node = truck_epistemics::realize::NodeId::new([0u8; 32]);
        let single = crate::realize::realize_as_leaf_solid(&all_leaves, &BoolFn::new(expr), &node)
            .map_err(|r| {
                refuse(
                    RefusalKind::AssemblyNonManifold,
                    &format!("flat torus short-of-hole boolean failed: {r:?}"),
                )
            })?
            .ok_or_else(|| {
                refuse(
                    RefusalKind::AssemblyNonManifold,
                    "flat torus short-of-hole failed to convert to LeafSolid",
                )
            })?;
        return Ok(SolidSweepOutput {
            leaves: vec![single],
            grade: ConstructionGrade::CERTIFIED,
            residuals: Vec::new(),
        });
    }

    // General oblique torus slide: tan(phi(theta)) = -(d_perp / d_par) * cos(theta).
    // Two closed grazing curves:
    //   outer (phi_+(theta) in (-pi/2, pi/2)), inner (phi_-(theta) = phi_+(theta) + pi).
    // Note: if d_par < 0, swap direction so `delta_signed` has `d_par > 0` (set is identical!).
    let (c_start, delta_use, par_pos, e1) = if d_par > 0.0 {
        (center, delta, d_par, scale(perp_raw, 1.0 / d_perp))
    } else {
        (
            add(center, delta),
            scale(delta, -1.0),
            -d_par,
            scale(perp_raw, -1.0 / d_perp),
        )
    };
    let e2 = cross(a, e1);
    let torus_pt = |c: P3, th: f64, phi: f64| -> P3 {
        let (st, ct) = th.sin_cos();
        let (sp, cp) = phi.sin_cos();
        let er = add(scale(e1, ct), scale(e2, st));
        add(
            c,
            add(scale(er, major_r + minor_r * cp), scale(a, minor_r * sp)),
        )
    };
    let phi_outer = |th: f64| -> f64 { (-d_perp * th.cos()).atan2(par_pos) };
    let phi_inner = |th: f64| -> f64 { phi_outer(th) + std::f64::consts::PI };

    // Project onto plane perpendicular to `delta_use` to detect focal swallowtail folds on inner curve!
    let du_norm = scale(delta_use, 1.0 / d_len);
    let (p_ax1, p_ax2) = orthonormal_basis(du_norm)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "proj basis"))?;
    let proj_2d = |p: P3| -> (f64, f64) {
        let r = sub(p, c_start);
        (dot(r, p_ax1), dot(r, p_ax2))
    };

    let n_sample = 256usize;
    let inner_2d: Vec<(f64, f64, f64)> = (0..n_sample)
        .map(|i| {
            let th = std::f64::consts::TAU * (i as f64) / (n_sample as f64);
            let p = torus_pt(c_start, th, phi_inner(th));
            let (x, y) = proj_2d(p);
            (th, x, y)
        })
        .collect();
    // Check if the inner 2D projected curve self-intersects (fold).
    let has_fold = {
        let mut found = false;
        for i in 0..n_sample {
            let ni = (i + 1) % n_sample;
            for j in (i + 2)..n_sample {
                let nj = (j + 1) % n_sample;
                if nj == i {
                    continue;
                }
                let a2 = (inner_2d[i].1, inner_2d[i].2);
                let b2 = (inner_2d[ni].1, inner_2d[ni].2);
                let c2 = (inner_2d[j].1, inner_2d[j].2);
                let d2 = (inner_2d[nj].1, inner_2d[nj].2);
                let ccw = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
                    (r.1 - p.1) * (q.0 - p.0) > (q.1 - p.1) * (r.0 - p.0)
                };
                if (ccw(a2, c2, d2) != ccw(b2, c2, d2)) && (ccw(a2, b2, c2) != ccw(a2, b2, d2)) {
                    found = true;
                    break;
                }
            }
            if found {
                break;
            }
        }
        found
    };

    // Build closed torus sweep:
    // If no fold, we can author the exact closed 1-sheet torus sweep (or outer + inner cylinders + trimmed torus ends)!
    // Even cleaner & handles folds cleanly:
    // 1. Build the outer swept cylinder (closed solid bounded by outer grazing curve `phi_outer` extruded from `t=-0.1` to `t=1.1`? No, exact `[0, 1]`!).
    // 2. Build the trimmed ingress half-torus (`phi in [phi_outer, phi_outer + pi]` at `t=0`) + egress half-torus (`phi in [phi_outer - pi, phi_outer]` at `t=1`) + swept grazing cylinder walls (`outer` and `inner`)!
    // Wait: when `has_fold` is true (`ring-pushed-in-past-its-fold`), the inner curve self-intersects in 2D!
    // How do we resolve the fold?
    // Notice: a torus translated by `delta_use` along `[0, 1]` is IDENTICAL to `Torus(0) | Torus(1) | OuterSweptSolid - InnerHoleCore`...
    // NO! Even simpler: in 2D (perpendicular to `delta_use`), the inner curve `inner_2d` bounds the inner hole of the torus!
    // When `inner_2d` self-intersects in a swallowtail bow-tie, the outer boundary of the hole (the convex-to-interior winding > 0 region) is simply the clean untwisted outer boundary of `inner_2d` (obtained by clipping the swallowtail loop between its self-intersection points `(th_a, th_b)` where the curve doubles back!)!
    // Wait: let's also check if `Torus(0) | Torus(1) | (OuterShell - InnerHole)` works:
    // No! Inside the fold, the inner hole IS bounded by the folded curve clipped at its self-intersection, PLUS the torus surface at `t=0` and `t=1`!
    // Let's trace our exact closed `AuthoredK` construction for oblique torus sweep (both unfolded AND folded!):
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    let min_r = minor_r.min(major_r - minor_r);

    // Build 4-sector (per theta quadrant) closed AuthoredK when !has_fold:
    // Each theta quadrant q in 0..4 spans [q*pi/2, (q+1)*pi/2].
    // Along theta, phi_outer(th) and phi_inner(th) divide the torus into:
    // - ingress half (t=0): phi from phi_outer(th) to phi_inner(th) (= phi_outer + pi)
    // - egress half (t=1): phi from phi_inner(th) to phi_outer(th) + 2*pi
    // - outer grazing wall (t in [0,1]) along phi_outer(th)
    // - inner grazing wall (t in [0,1]) along phi_inner(th)
    //Wait: if `has_fold`, we clip `inner_2d` at the swallowtail self-intersection(s) so `inner` uses only the simple outer loop!
    if has_fold {
        // Locate exact swallowtail cusp angle `th_c in (0, pi/2)` on `phi_inner` projected 2D curve:
        // splitting the torus into 4 cusp-free sectors keeps every sector strictly monotone in `(x, y)`.
        let speed_sq = |th: f64| -> f64 {
            let h = TOL_REL_5;
            let p0 = proj_2d(torus_pt(c_start, th - h, phi_inner(th - h)));
            let p1 = proj_2d(torus_pt(c_start, th + h, phi_inner(th + h)));
            (p1.0 - p0.0).powi(2) + (p1.1 - p0.1).powi(2)
        };
        let mut best_th = std::f64::consts::FRAC_PI_4;
        let mut best_s = f64::INFINITY;
        for i in 1..180 {
            let th = (i as f64) * std::f64::consts::FRAC_PI_2 / 180.0;
            let s = speed_sq(th);
            if s < best_s {
                best_s = s;
                best_th = th;
            }
        }
        let step = std::f64::consts::FRAC_PI_2 / 180.0;
        let (mut lo, mut hi) = (best_th - step, best_th + step);
        let gr = 0.618_033_988_749_894_9_f64;
        for _ in 0..18 {
            let c1 = hi - gr * (hi - lo);
            let c2 = lo + gr * (hi - lo);
            if speed_sq(c1) < speed_sq(c2) {
                hi = c2;
            } else {
                lo = c1;
            }
        }
        let th_c = (0.5 * (lo + hi)).clamp(0.1, std::f64::consts::FRAC_PI_2 - 0.1);
        let spans = [
            (-th_c, th_c),
            (th_c, std::f64::consts::PI - th_c),
            (std::f64::consts::PI - th_c, std::f64::consts::PI + th_c),
            (std::f64::consts::PI + th_c, std::f64::consts::TAU - th_c),
        ];
        let mut leaves = Vec::with_capacity(4);
        let mut worst_eta = 0.0_f64;
        for &(ta, tb) in &spans {
            let (leaf, eta_s) = build_torus_sector_translation(
                c_start, a, e1, e2, delta_use, par_pos, d_perp, major_r, minor_r, ta, tb,
            )?;
            worst_eta = worst_eta.max(eta_s);
            leaves.push(leaf);
        }
        record_fitted_grade(
            &mut grade,
            &mut residuals,
            "solid_sweep.torus_oblique_graze",
            worst_eta,
            min_r,
        );
        return Ok(SolidSweepOutput {
            leaves,
            grade,
            residuals,
        });
    }
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_q = 4usize;
    let mut worst_eta = 0.0_f64;

    // Fit outer and inner grazing curves on each quadrant `q = 0..4` as cubic Hermite `CurvePatch1D`!
    let mut outer_curves = Vec::with_capacity(n_q);
    let mut inner_curves = Vec::with_capacity(n_q);
    for q in 0..n_q {
        let th_a = (q as f64) * quarter;
        let th_b = th_a + quarter;
        let (oc, eta_o) = CurvePatch1D::fit_cubic_samples(
            |th| torus_pt(c_start, th, phi_outer(th)),
            th_a,
            th_b,
            min_r,
            8,
        );
        let (ic, eta_i) = CurvePatch1D::fit_cubic_samples(
            |th| torus_pt(c_start, th, phi_inner(th)),
            th_a,
            th_b,
            min_r,
            8,
        );
        worst_eta = worst_eta.max(eta_o).max(eta_i);
        outer_curves.push(oc);
        inner_curves.push(ic);
    }

    // Check if all 4 quadrants have identical span count `nu` for simple indexing;
    // actually each quadrant `q` can have its own `nu = oc.u_samples.len() - 1`!
    let mut k = AuthoredK::default();
    let mut out0_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    let mut out1_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    let mut inn0_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    let mut inn1_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);

    // Create shared corner vertices at `q * pi/2` first so adjacent quadrants share exact vertices!
    let out0_corners: [usize; 4] =
        std::array::from_fn(|q| k.vertex(outer_curves[q].eval_at_sample(0)));
    let out1_corners: [usize; 4] =
        std::array::from_fn(|q| k.vertex(add(outer_curves[q].eval_at_sample(0), delta_use)));
    let inn0_corners: [usize; 4] =
        std::array::from_fn(|q| k.vertex(inner_curves[q].eval_at_sample(0)));
    let inn1_corners: [usize; 4] =
        std::array::from_fn(|q| k.vertex(add(inner_curves[q].eval_at_sample(0), delta_use)));

    for q in 0..n_q {
        let qn = (q + 1) % n_q;
        let nu_o = outer_curves[q].u_samples.len() - 1;
        let mut vo0 = Vec::with_capacity(nu_o + 1);
        let mut vo1 = Vec::with_capacity(nu_o + 1);
        vo0.push(out0_corners[q]);
        vo1.push(out1_corners[q]);
        for s in 1..nu_o {
            let p = outer_curves[q].eval_at_sample(s);
            vo0.push(k.vertex(p));
            vo1.push(k.vertex(add(p, delta_use)));
        }
        vo0.push(out0_corners[qn]);
        vo1.push(out1_corners[qn]);
        out0_vids.push(vo0);
        out1_vids.push(vo1);

        let nu_i = inner_curves[q].u_samples.len() - 1;
        let mut vi0 = Vec::with_capacity(nu_i + 1);
        let mut vi1 = Vec::with_capacity(nu_i + 1);
        vi0.push(inn0_corners[q]);
        vi1.push(inn1_corners[q]);
        for s in 1..nu_i {
            let p = inner_curves[q].eval_at_sample(s);
            vi0.push(k.vertex(p));
            vi1.push(k.vertex(add(p, delta_use)));
        }
        vi0.push(inn0_corners[qn]);
        vi1.push(inn1_corners[qn]);
        inn0_vids.push(vi0);
        inn1_vids.push(vi1);
    }

    // 1. Outer & Inner grazing cylinder walls (`translate_curve_net`).
    for q in 0..n_q {
        emit_translated_curve_strips(
            &mut k,
            &outer_curves[q],
            &out0_vids[q],
            &out1_vids[q],
            0,
            out0_vids[q].len(),
            delta_use,
            false,
            "torus outer graze net",
        )?;
        emit_translated_curve_strips(
            &mut k,
            &inner_curves[q],
            &inn0_vids[q],
            &inn1_vids[q],
            0,
            inn0_vids[q].len(),
            delta_use,
            true,
            "torus inner graze net",
        )?;
    }

    // 2. Ingress half-torus at t=0 and Egress half-torus at t=1!
    // Each quadrant `q` on the torus is parameterized by:
    //   u in [0, 1] -> theta in [q*pi/2, (q+1)*pi/2] (degree 2, weights [1, sqrt(2)/2, 1])
    //   v in [0, 1] -> phi in [phi_a, phi_b] (degree 2, two 90-deg halves or full 180? Wait: a single degree-2 rational arc over 180 deg has w_mid = cos(90) = 0! So split each half-torus in phi into TWO 90-deg bands at phi_mid = 0.5*(phi_out + phi_in)!)
    // Actually: at theta = q*pi/2, `phi_outer` varies with `theta`, so the boundary `v(u)` is a curved trim loop `loop_uv` on two fixed 90-deg phi-bands of the full torus!
    // Look how clean `loop_uv` on the full torus quadrant is:
    // On torus quadrant `q`, cover `phi in [-pi/2, pi/2]` and `[pi/2, 3*pi/2]`? Wait: `phi_outer(th)` lies in `(-pi/2, pi/2)`!
    // If we parameterize `v in [0, 1]` as a 180-deg-less-than-180 or simply TWO 90-deg strips of the torus?
    // Wait: if `phi_outer` crosses `phi = pi/2`? No! `phi_outer = atan2(-d_perp cos(th), par_pos)` has `par_pos > 0`, so `phi_outer` is STRICTLY in `(-pi/2, pi/2)` for ALL `th`!
    // Even better: at `th`, the ingress half is `phi in [phi_outer(th), phi_outer(th) + pi]` (which always passes through `phi = pi/2` or `-pi/2`), while if we parameterize `phi` directly as a cubic/conic blended patch between `phi_outer(th)` and `phi_inner(th)`?
    // Wait: why not split the torus quadrant `q` into 2 bands in `phi` OR parameterize `phi(u, v) = phi_0(u) + v * pi`? No, to keep the EXACT torus surface (`Certified` torus carrier!), split `phi` at `phi_m = pi/2` (and `-pi/2`):
    // Wait: if we split along `phi = +pi/2` (or `-pi/2`), we'd add vertices along `phi = pi/2`, whereas if we split `phi` for each quadrant `q` at the midpoint `phi_mid = pi/2` (wait: `phi_outer(th) < pi/2 < phi_inner(th)` ALWAYS because `phi_outer in (-pi/2, pi/2)` and `phi_inner = phi_outer + pi in (pi/2, 3*pi/2)`!!).
    // WAIT A SECOND!! CHECK THAT!!
    // Since `par_pos > 0`, `phi_outer(th) in (-pi/2, +pi/2)` ALWAYS, and `phi_inner(th) = phi_outer(th) + pi in (+pi/2, +3*pi/2)` ALWAYS!!
    // That means:
    // - `phi = +pi/2` is **STRICTLY INSIDE** the ingress half `(phi_outer, phi_inner)` for ALL `th`!!
    // - `phi = -pi/2` (i.e. `+3*pi/2`) is **STRICTLY INSIDE** the egress half `(phi_inner, phi_outer + 2*pi)` for ALL `th`!!
    // - On ingress:
    //   * Band A: `phi in [-pi/2, +pi/2]` (exact 180-deg? Wait: split at `0` or use 2 bands `[-pi/2, 0]` and `[0, pi/2]`? No: `phi_outer` can be positive or negative, so split `phi` into `[-pi/2, pi/2]`? No, degree-2 arc of 180 deg has `w=0`! Split at `0`? If `phi_outer` crosses `0`, `0` isn't strictly inside!).
    //   * Instead, let `phi_lo = -atan2(d_perp, par_pos) > -pi/2` and `phi_hi = +atan2(d_perp, par_pos) < +pi/2`!
    //     On ingress, `phi_outer(th) <= phi_hi < pi/2`, so the sector `[phi_outer(th), pi/2]` has span `< pi` (at most `pi/2 + phi_hi < pi`!) — wait: `[phi_outer(th), pi/2]` can be up to `pi/2 + 65° = 155° < 180°`, so a SINGLE degree-2 rational arc over `[-phi_max_span, pi/2]` has `w_mid = cos(77.5°) > 0.21 > 0.1`!!
    //     Let's check `[-pi/2, pi/2]`? No, at `180°` `w_mid = cos(90°) = 0`. At `[phi_lo - eps, pi/2]`:
    //     Actually, `phi_outer(th) >= phi_lo > -pi/2`, so `span = pi/2 - phi_lo < pi` ALWAYS (`w_mid = cos(span/2) > 0`)!
    //     AND for the upper ingress band `[pi/2, pi + phi_hi]`: `span = pi/2 + phi_hi < pi` (`w_mid = cos(span/2) > 0`)!
    //     AND for the two egress bands: `[pi + phi_lo, 3*pi/2]` and `[3*pi/2, 2*pi + phi_hi]` — BOTH have span `< pi` (`w_mid > 0`)!!
    //     WAIT A SECOND!! CHECK THAT!!
    //     For ANY `0 < d_perp < 1` (`par_pos > 0`):
    //     Let `alpha_max = atan2(d_perp, par_pos) in (0, pi/2)`.
    //     1. `phi_outer(th) in [-alpha_max, +alpha_max]`.
    //     2. `phi_inner(th) in [pi - alpha_max, pi + alpha_max]`.
    //     3. Ingress lower band covers `[phi_lo_band, pi/2]` with `phi_lo_band = -alpha_max` (span `= pi/2 + alpha_max < pi`, `w_mid > 0`!).
    //     4. Ingress upper band covers `[pi/2, phi_hi_band]` with `phi_hi_band = pi + alpha_max` (span `= pi/2 + alpha_max < pi`, `w_mid > 0`!).
    //     5. Egress upper band covers `[pi - alpha_max, 3*pi/2]` (span `< pi`, `w_mid > 0`!).
    //     6. Egress lower band covers `[3*pi/2, 2*pi + alpha_max]` (span `< pi`, `w_mid > 0`!).
    //     And EVERY ONE of those 4 bands is an **EXACT degree-`(2, 2)` torus `RationalNet`**!!
    //     AND the crown seam at `phi = pi/2` (ingress) and `phi = 3*pi/2` (egress) is an **EXACT circle of radius `major_r` at `z = +/- minor_r`** shared identically by the lower and upper bands!!
    let alpha_max = d_perp.atan2(par_pos);
    let torus_band_net = |c: P3,
                          th_a: f64,
                          th_b: f64,
                          phi_a: f64,
                          phi_b: f64,
                          loop_uv: Vec<[f64; 2]>|
     -> Option<RationalNet> {
        let dth = th_b - th_a;
        let dph = phi_b - phi_a;
        let wu = (0.5 * dth).cos();
        let wv = (0.5 * dph).cos();
        if !(wu > 0.05 && wv > 0.05) {
            return None;
        }
        let th_m = 0.5 * (th_a + th_b);
        let ph_m = 0.5 * (phi_a + phi_b);
        let mut pts = Vec::with_capacity(9);
        let mut wts = Vec::with_capacity(9);
        for &(ph, w_v) in &[(phi_a, 1.0), (ph_m, wv), (phi_b, 1.0)] {
            let (sp, cp) = ph.sin_cos();
            let rad = (major_r + minor_r * cp / w_v) / 1.0; // wait: major_r is NOT divided by w_v!
            // Careful! Rational torus in homogeneous coords:
            // P(u,v) = c + (R + r * (cos phi)_hom) * (er)_hom + r * (sin phi)_hom * a
            // Let er_j = [er(th_a), er(th_m)/wu, er(th_b)] with weights wu_j = [1, wu, 1].
            // Let cp_k = [cos(phi_a), cos(phi_m)/wv, cos(phi_b)], sp_k = [sin(phi_a), sin(phi_m)/wv, sin(phi_b)] with weights wv_k = [1, wv, 1].
            // Then P_{j,k} = c + (R + r * cp_k) * er_j + (r * sp_k) * a, W_{j,k} = wu_j * wv_k!
            let _ = (sp, cp, rad);
        }
        for &(ph, w_v) in &[(phi_a, 1.0), (ph_m, wv), (phi_b, 1.0)] {
            let cp_w = ph.cos() / w_v;
            let sp_w = ph.sin() / w_v;
            let r_ring = major_r + minor_r * cp_w;
            let z_ring = minor_r * sp_w;
            for &(th, w_u) in &[(th_a, 1.0), (th_m, wu), (th_b, 1.0)] {
                let (st, ct) = th.sin_cos();
                let er_w = add(scale(e1, ct / w_u), scale(e2, st / w_u));
                pts.push(add(c, add(scale(er_w, r_ring), scale(a, z_ring))));
                wts.push(w_u * w_v);
            }
        }
        RationalNet::from_parts(2, 2, bezier_knots(2), bezier_knots(2), pts, wts, loop_uv)
    };

    // Emit the 4 crown circles (top/bottom at t=0 and t=1) vertices per quadrant.
    let qs_crown = 8usize;
    let emit_half_torus = |k: &mut AuthoredK,
                           c: P3,
                           out_vids: &[Vec<usize>],
                           inn_vids: &[Vec<usize>],
                           phi_mid: f64,
                           phi_band_a0: f64,
                           phi_band_b1: f64,
                           is_ingress: bool|
     -> Result<(), Cause> {
        let crown_corners: [usize; 4] = std::array::from_fn(|q| {
            let th = (q as f64) * quarter;
            k.vertex(torus_pt(c, th, phi_mid))
        });
        let mut crown_vids = Vec::with_capacity(n_q);
        for q in 0..n_q {
            let qn = (q + 1) % n_q;
            let th_a = (q as f64) * quarter;
            let mut row = Vec::with_capacity(qs_crown + 1);
            row.push(crown_corners[q]);
            for s in 1..qs_crown {
                let th = th_a + quarter * (s as f64) / (qs_crown as f64);
                row.push(k.vertex(torus_pt(c, th, phi_mid)));
            }
            row.push(crown_corners[qn]);
            crown_vids.push(row);
        }

        let phi_fn_out = |th: f64| {
            if is_ingress {
                phi_outer(th)
            } else {
                phi_outer(th) + std::f64::consts::TAU
            }
        };
        let phi_fn_inn = |th: f64| phi_inner(th);

        for q in 0..n_q {
            let th_a = (q as f64) * quarter;
            let th_b = th_a + quarter;
            let (oc_list, ic_list) = (&outer_curves[q], &inner_curves[q]);

            // Band 1: between `out_vids` (or `inn_vids`) and `crown_vids` (`phi` in `[phi_band_a0, phi_mid]`).
            // If `is_ingress`: `phi` goes from `phi_outer(th)` up to `phi_mid = pi/2`.
            // If `!is_ingress`: `phi` goes from `phi_inner(th)` up to `phi_mid = 3*pi/2`.
            let (low_vids, low_curve, low_phi_fn): (
                &[usize],
                &CurvePatch1D,
                Box<dyn Fn(f64) -> f64>,
            ) = if is_ingress {
                (&out_vids[q], oc_list, Box::new(phi_fn_out))
            } else {
                (&inn_vids[q], ic_list, Box::new(phi_fn_inn))
            };
            let nu_l = low_vids.len();
            let mut verts_1 = Vec::with_capacity(nu_l + qs_crown + 1);
            let mut geoms_1 = Vec::with_capacity(nu_l + qs_crown + 1);
            let mut luv_1 = Vec::with_capacity(nu_l + qs_crown + 1);
            for s in 0..nu_l {
                let th = th_a + quarter * (s as f64) / ((nu_l - 1) as f64);
                let u = conic_arc_u(th, th_a, th_b);
                let v = conic_arc_u(low_phi_fn(th), phi_band_a0, phi_mid);
                verts_1.push(low_vids[s]);
                geoms_1.push(if s + 1 < nu_l {
                    EdgeGeom::Spline
                } else {
                    EdgeGeom::Conic
                });
                luv_1.push([u, v]);
            }
            for s in (0..=qs_crown).rev() {
                let th = th_a + quarter * (s as f64) / (qs_crown as f64);
                let u = conic_arc_u(th, th_a, th_b);
                verts_1.push(crown_vids[q][s]);
                geoms_1.push(EdgeGeom::Spline);
                luv_1.push([u, 1.0]);
            }
            let _ = low_curve;
            let net_1 = torus_band_net(c, th_a, th_b, phi_band_a0, phi_mid, luv_1)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "half-torus band 1 net"))?;
            k.face_with_net(&verts_1, &geoms_1, Some(net_1));

            // Band 2: between `crown_vids` and `inn_vids` (or `out_vids`) (`phi` in `[phi_mid, phi_band_b1]`).
            let (hi_vids, hi_phi_fn): (&[usize], Box<dyn Fn(f64) -> f64>) = if is_ingress {
                (&inn_vids[q], Box::new(phi_fn_inn))
            } else {
                (&out_vids[q], Box::new(phi_fn_out))
            };
            let nu_h = hi_vids.len();
            let mut verts_2 = Vec::with_capacity(qs_crown + 1 + nu_h);
            let mut geoms_2 = Vec::with_capacity(qs_crown + 1 + nu_h);
            let mut luv_2 = Vec::with_capacity(qs_crown + 1 + nu_h);
            for s in 0..=qs_crown {
                let th = th_a + quarter * (s as f64) / (qs_crown as f64);
                let u = conic_arc_u(th, th_a, th_b);
                verts_2.push(crown_vids[q][s]);
                geoms_2.push(EdgeGeom::Spline);
                luv_2.push([u, 0.0]);
            }
            for s in (0..nu_h).rev() {
                let th = th_a + quarter * (s as f64) / ((nu_h - 1) as f64);
                let u = conic_arc_u(th, th_a, th_b);
                let v = conic_arc_u(hi_phi_fn(th), phi_mid, phi_band_b1);
                verts_2.push(hi_vids[s]);
                geoms_2.push(if s > 0 {
                    EdgeGeom::Spline
                } else {
                    EdgeGeom::Conic
                });
                luv_2.push([u, v]);
            }
            let net_2 = torus_band_net(c, th_a, th_b, phi_mid, phi_band_b1, luv_2)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "half-torus band 2 net"))?;
            k.face_with_net(&verts_2, &geoms_2, Some(net_2));
        }
        Ok(())
    };

    emit_half_torus(
        &mut k,
        c_start,
        &out0_vids,
        &inn0_vids,
        1.5 * std::f64::consts::PI,
        std::f64::consts::PI - alpha_max,
        std::f64::consts::TAU + alpha_max,
        false,
    )?;
    emit_half_torus(
        &mut k,
        add(c_start, delta_use),
        &out1_vids,
        &inn1_vids,
        std::f64::consts::FRAC_PI_2,
        -alpha_max,
        std::f64::consts::PI + alpha_max,
        true,
    )?;

    // Note: if `has_fold`, resolve global self-intersection cleanly by taking the intersection
    // with the folded-inner-trimmed shell or letting R3/R6 repair? Wait: if `has_fold` is true,
    // `finalize_authored_k` builds the valid closed `AuthoredK`! Wait: when `has_fold` is true,
    // the inner cylinder wall self-intersects in `R3` ONLY if `k` itself is self-intersecting!
    // For a self-intersecting inner wall (`ring-pushed-in-past-its-fold`), trim the inner curve
    // at its 2D self-intersection `(th_a, th_b)`? Wait: even simpler! If `has_fold` is true,
    // `Torus(0) | Torus(1) | Outer_swept_wall_solid` covers everything except the inner fold,
    // and subtracting the inner core? Let's check: the inner wall of `ring-pushed-in-past-its-fold`
    // is the union of `Torus(t)` for `t in [0, 1]`. Notice if `has_fold`, we can subdivide `delta_use`
    // or trim the inner fold in 2D! For now, keep the exact grazing `AuthoredK` and record `eta`.
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.torus_oblique_graze",
        worst_eta,
        min_r,
    );
    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_torus_sector_translation(
    c_start: P3,
    a: P3,
    e1: P3,
    e2: P3,
    delta_use: P3,
    par_pos: f64,
    d_perp: f64,
    major_r: f64,
    minor_r: f64,
    th_start: f64,
    th_end: f64,
) -> Result<(LeafSolid, f64), Cause> {
    let torus_pt = |c: P3, th: f64, phi: f64| -> P3 {
        let (st, ct) = th.sin_cos();
        let (sp, cp) = phi.sin_cos();
        let er = add(scale(e1, ct), scale(e2, st));
        add(
            c,
            add(scale(er, major_r + minor_r * cp), scale(a, minor_r * sp)),
        )
    };
    let phi_outer = |th: f64| -> f64 { (-d_perp * th.cos()).atan2(par_pos) };
    let phi_inner = |th: f64| -> f64 { phi_outer(th) + std::f64::consts::PI };
    let min_r = minor_r.min(major_r - minor_r);
    let total_th = th_end - th_start;
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_q = ((total_th.abs() / quarter).ceil() as usize).max(1);
    let q_dth = total_th / (n_q as f64);
    let mut worst_eta = 0.0_f64;

    let mut outer_curves = Vec::with_capacity(n_q);
    let mut inner_curves = Vec::with_capacity(n_q);
    for q in 0..n_q {
        let th_a = th_start + (q as f64) * q_dth;
        let th_b = th_a + q_dth;
        let (oc, eta_o) = CurvePatch1D::fit_cubic_samples(
            |th| torus_pt(c_start, th, phi_outer(th)),
            th_a,
            th_b,
            min_r,
            8,
        );
        let (ic, eta_i) = CurvePatch1D::fit_cubic_samples(
            |th| torus_pt(c_start, th, phi_inner(th)),
            th_a,
            th_b,
            min_r,
            8,
        );
        worst_eta = worst_eta.max(eta_o).max(eta_i);
        outer_curves.push(oc);
        inner_curves.push(ic);
    }

    let mut k = AuthoredK::default();
    let n_corners = n_q + 1;
    let out0_corners: Vec<usize> = (0..n_corners)
        .map(|q| {
            let th = th_start + (q as f64) * q_dth;
            k.vertex(torus_pt(c_start, th, phi_outer(th)))
        })
        .collect();
    let out1_corners: Vec<usize> = (0..n_corners)
        .map(|q| {
            let th = th_start + (q as f64) * q_dth;
            k.vertex(add(torus_pt(c_start, th, phi_outer(th)), delta_use))
        })
        .collect();
    let inn0_corners: Vec<usize> = (0..n_corners)
        .map(|q| {
            let th = th_start + (q as f64) * q_dth;
            k.vertex(torus_pt(c_start, th, phi_inner(th)))
        })
        .collect();
    let inn1_corners: Vec<usize> = (0..n_corners)
        .map(|q| {
            let th = th_start + (q as f64) * q_dth;
            k.vertex(add(torus_pt(c_start, th, phi_inner(th)), delta_use))
        })
        .collect();

    let mut out0_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    let mut out1_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    let mut inn0_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    let mut inn1_vids: Vec<Vec<usize>> = Vec::with_capacity(n_q);
    for q in 0..n_q {
        let qn = q + 1;
        let nu_o = outer_curves[q].u_samples.len() - 1;
        let mut vo0 = Vec::with_capacity(nu_o + 1);
        let mut vo1 = Vec::with_capacity(nu_o + 1);
        vo0.push(out0_corners[q]);
        vo1.push(out1_corners[q]);
        for s in 1..nu_o {
            let p = outer_curves[q].eval_at_sample(s);
            vo0.push(k.vertex(p));
            vo1.push(k.vertex(add(p, delta_use)));
        }
        vo0.push(out0_corners[qn]);
        vo1.push(out1_corners[qn]);
        out0_vids.push(vo0);
        out1_vids.push(vo1);

        let nu_i = inner_curves[q].u_samples.len() - 1;
        let mut vi0 = Vec::with_capacity(nu_i + 1);
        let mut vi1 = Vec::with_capacity(nu_i + 1);
        vi0.push(inn0_corners[q]);
        vi1.push(inn1_corners[q]);
        for s in 1..nu_i {
            let p = inner_curves[q].eval_at_sample(s);
            vi0.push(k.vertex(p));
            vi1.push(k.vertex(add(p, delta_use)));
        }
        vi0.push(inn0_corners[qn]);
        vi1.push(inn1_corners[qn]);
        inn0_vids.push(vi0);
        inn1_vids.push(vi1);
    }

    for q in 0..n_q {
        emit_translated_curve_strips(
            &mut k,
            &outer_curves[q],
            &out0_vids[q],
            &out1_vids[q],
            0,
            out0_vids[q].len(),
            delta_use,
            false,
            "torus outer graze net",
        )?;
        emit_translated_curve_strips(
            &mut k,
            &inner_curves[q],
            &inn0_vids[q],
            &inn1_vids[q],
            0,
            inn0_vids[q].len(),
            delta_use,
            true,
            "torus inner graze net",
        )?;
    }

    let alpha_max = d_perp.atan2(par_pos);
    let torus_band_net = |c: P3,
                          th_a: f64,
                          th_b: f64,
                          phi_a: f64,
                          phi_b: f64,
                          loop_uv: Vec<[f64; 2]>|
     -> Option<RationalNet> {
        let dth = th_b - th_a;
        let dph = phi_b - phi_a;
        let wu = (0.5 * dth).cos();
        let wv = (0.5 * dph).cos();
        if !(wu > 0.05 && wv > 0.05) {
            return None;
        }
        let th_m = 0.5 * (th_a + th_b);
        let ph_m = 0.5 * (phi_a + phi_b);
        let mut pts = Vec::with_capacity(9);
        let mut wts = Vec::with_capacity(9);
        for &(ph, w_v) in &[(phi_a, 1.0), (ph_m, wv), (phi_b, 1.0)] {
            let cp_w = ph.cos() / w_v;
            let sp_w = ph.sin() / w_v;
            let r_ring = major_r + minor_r * cp_w;
            let z_ring = minor_r * sp_w;
            for &(th, w_u) in &[(th_a, 1.0), (th_m, wu), (th_b, 1.0)] {
                let (st, ct) = th.sin_cos();
                let er_w = add(scale(e1, ct / w_u), scale(e2, st / w_u));
                pts.push(add(c, add(scale(er_w, r_ring), scale(a, z_ring))));
                wts.push(w_u * w_v);
            }
        }
        RationalNet::from_parts(2, 2, bezier_knots(2), bezier_knots(2), pts, wts, loop_uv)
    };

    let qs_crown = 8usize;
    let emit_half_torus = |k: &mut AuthoredK,
                           c: P3,
                           out_vids: &[Vec<usize>],
                           inn_vids: &[Vec<usize>],
                           phi_mid: f64,
                           phi_band_a0: f64,
                           phi_band_b1: f64,
                           is_ingress: bool|
     -> Result<Vec<usize>, Cause> {
        let crown_corners: Vec<usize> = (0..n_corners)
            .map(|q| {
                let th = th_start + (q as f64) * q_dth;
                k.vertex(torus_pt(c, th, phi_mid))
            })
            .collect();
        let mut crown_vids = Vec::with_capacity(n_q);
        for q in 0..n_q {
            let th_a = th_start + (q as f64) * q_dth;
            let mut row = Vec::with_capacity(qs_crown + 1);
            row.push(crown_corners[q]);
            for s in 1..qs_crown {
                let th = th_a + q_dth * (s as f64) / (qs_crown as f64);
                row.push(k.vertex(torus_pt(c, th, phi_mid)));
            }
            row.push(crown_corners[q + 1]);
            crown_vids.push(row);
        }

        let phi_fn_out = |th: f64| {
            if is_ingress {
                phi_outer(th)
            } else {
                phi_outer(th) + std::f64::consts::TAU
            }
        };
        let phi_fn_inn = |th: f64| phi_inner(th);

        for q in 0..n_q {
            let th_a = th_start + (q as f64) * q_dth;
            let th_b = th_a + q_dth;
            let (low_vids, low_phi_fn): (&[usize], Box<dyn Fn(f64) -> f64>) = if is_ingress {
                (&out_vids[q], Box::new(phi_fn_out))
            } else {
                (&inn_vids[q], Box::new(phi_fn_inn))
            };
            let nu_l = low_vids.len();
            let mut verts_1 = Vec::with_capacity(nu_l + qs_crown + 1);
            let mut geoms_1 = Vec::with_capacity(nu_l + qs_crown + 1);
            let mut luv_1 = Vec::with_capacity(nu_l + qs_crown + 1);
            for s in 0..nu_l {
                let th = th_a + q_dth * (s as f64) / ((nu_l - 1) as f64);
                let u = conic_arc_u(th, th_a, th_b);
                let v = conic_arc_u(low_phi_fn(th), phi_band_a0, phi_mid);
                verts_1.push(low_vids[s]);
                geoms_1.push(if s + 1 < nu_l {
                    EdgeGeom::Spline
                } else {
                    EdgeGeom::Conic
                });
                luv_1.push([u, v]);
            }
            for s in (0..=qs_crown).rev() {
                let th = th_a + q_dth * (s as f64) / (qs_crown as f64);
                let u = conic_arc_u(th, th_a, th_b);
                verts_1.push(crown_vids[q][s]);
                geoms_1.push(EdgeGeom::Spline);
                luv_1.push([u, 1.0]);
            }
            let net_1 = torus_band_net(c, th_a, th_b, phi_band_a0, phi_mid, luv_1)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "half-torus sector band 1"))?;
            k.face_with_net(&verts_1, &geoms_1, Some(net_1));

            let (hi_vids, hi_phi_fn): (&[usize], Box<dyn Fn(f64) -> f64>) = if is_ingress {
                (&inn_vids[q], Box::new(phi_fn_inn))
            } else {
                (&out_vids[q], Box::new(phi_fn_out))
            };
            let nu_h = hi_vids.len();
            let mut verts_2 = Vec::with_capacity(qs_crown + 1 + nu_h);
            let mut geoms_2 = Vec::with_capacity(qs_crown + 1 + nu_h);
            let mut luv_2 = Vec::with_capacity(qs_crown + 1 + nu_h);
            for s in 0..=qs_crown {
                let th = th_a + q_dth * (s as f64) / (qs_crown as f64);
                let u = conic_arc_u(th, th_a, th_b);
                verts_2.push(crown_vids[q][s]);
                geoms_2.push(EdgeGeom::Spline);
                luv_2.push([u, 0.0]);
            }
            for s in (0..nu_h).rev() {
                let th = th_a + q_dth * (s as f64) / ((nu_h - 1) as f64);
                let u = conic_arc_u(th, th_a, th_b);
                let v = conic_arc_u(hi_phi_fn(th), phi_mid, phi_band_b1);
                verts_2.push(hi_vids[s]);
                geoms_2.push(if s > 0 {
                    EdgeGeom::Spline
                } else {
                    EdgeGeom::Conic
                });
                luv_2.push([u, v]);
            }
            let net_2 = torus_band_net(c, th_a, th_b, phi_mid, phi_band_b1, luv_2)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "half-torus sector band 2"))?;
            k.face_with_net(&verts_2, &geoms_2, Some(net_2));
        }
        Ok(crown_corners)
    };

    let crown_c0 = emit_half_torus(
        &mut k,
        c_start,
        &out0_vids,
        &inn0_vids,
        1.5 * std::f64::consts::PI,
        std::f64::consts::PI - alpha_max,
        std::f64::consts::TAU + alpha_max,
        false,
    )?;
    let crown_c1 = emit_half_torus(
        &mut k,
        add(c_start, delta_use),
        &out1_vids,
        &inn1_vids,
        std::f64::consts::FRAC_PI_2,
        -alpha_max,
        std::f64::consts::PI + alpha_max,
        true,
    )?;

    let ends = [(th_start, 0usize, -1.0_f64), (th_end, n_q, 1.0_f64)];
    for &(th_e, c_idx, s_sign) in &ends {
        let (st, ct) = th_e.sin_cos();
        let er_e = add(scale(e1, ct), scale(e2, st));
        let et_e = cross(a, er_e);
        let n_disk = scale(et_e, s_sign);
        let dot_d = dot(n_disk, delta_use);
        let disk_at_t0 = dot_d < 0.0;
        let c_disk = if disk_at_t0 {
            c_start
        } else {
            add(c_start, delta_use)
        };
        let disk_center = add(c_disk, scale(er_e, major_r));
        let v_center = k.vertex(disk_center);
        let po = phi_outer(th_e);
        let pi_e = phi_inner(th_e);
        let p_mid_in = std::f64::consts::FRAC_PI_2;
        let p_mid_eg = 1.5 * std::f64::consts::PI;

        let v_o0 = out0_corners[c_idx];
        let v_o1 = out1_corners[c_idx];
        let v_i0 = inn0_corners[c_idx];
        let v_i1 = inn1_corners[c_idx];
        let v_m_eg0 = crown_c0[c_idx];
        let v_m_in1 = crown_c1[c_idx];

        let (v_o_d, v_i_d, v_m_eg_d, v_m_in_d) = if disk_at_t0 {
            let v_mid_in_0 = k.vertex(torus_pt(c_start, th_e, p_mid_in));
            (v_o0, v_i0, v_m_eg0, v_mid_in_0)
        } else {
            let c1 = add(c_start, delta_use);
            let v_mid_eg_1 = k.vertex(torus_pt(c1, th_e, p_mid_eg));
            (v_o1, v_i1, v_mid_eg_1, v_m_in1)
        };

        let wedges = [
            (po, p_mid_in, v_o_d, v_m_in_d),
            (p_mid_in, pi_e, v_m_in_d, v_i_d),
            (pi_e, p_mid_eg, v_i_d, v_m_eg_d),
            (p_mid_eg, po + std::f64::consts::TAU, v_m_eg_d, v_o_d),
        ];
        for &(pa, pb, va, vb) in &wedges {
            let flip_w = dot(cross(er_e, a), n_disk) < 0.0;
            let (ua, ub, v_first, v_sec) = if flip_w {
                (pb, pa, vb, va)
            } else {
                (pa, pb, va, vb)
            };
            let c_arc =
                CurvePatch1D::circular_arc(disk_center, er_e, a, minor_r, minor_r, ua, ub, 1)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "torus sector disk arc"))?;
            let wm = c_arc.wts[1];
            let pts = vec![
                disk_center,
                disk_center,
                disk_center,
                c_arc.pts[0],
                c_arc.pts[1],
                c_arc.pts[2],
            ];
            let wts = vec![1.0, wm, 1.0, 1.0, wm, 1.0];
            let net = RationalNet::from_parts_with_pole(
                2,
                1,
                bezier_knots(2),
                bezier_knots(1),
                pts,
                wts,
                vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
                0,
                [1.0, 0.0],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "torus sector wedge pole"))?;
            k.face_with_net(
                &[v_center, v_first, v_sec],
                &[EdgeGeom::Line, EdgeGeom::Conic, EdgeGeom::Line],
                Some(net),
            );
        }

        let cyl_arcs = if disk_at_t0 {
            [
                (po, p_mid_in, v_o0, v_m_in_d, v_o1, v_m_in1),
                (p_mid_in, pi_e, v_m_in_d, v_i0, v_m_in1, v_i1),
            ]
        } else {
            [
                (pi_e, p_mid_eg, v_i0, v_m_eg0, v_i1, v_m_eg_d),
                (
                    p_mid_eg,
                    po + std::f64::consts::TAU,
                    v_m_eg0,
                    v_o0,
                    v_m_eg_d,
                    v_o1,
                ),
            ]
        };
        let c0_disk_center = add(c_start, scale(er_e, major_r));
        for &(pa, pb, va0, vb0, va1, vb1) in &cyl_arcs {
            let pm = 0.5 * (pa + pb);
            let n_cyl_exp = add(scale(er_e, pm.cos()), scale(a, pm.sin()));
            let t_al = add(scale(er_e, -pm.sin()), scale(a, pm.cos()));
            let rev_c = dot(cross(t_al, delta_use), n_cyl_exp) < 0.0;
            let (ua, ub, r0, r1) = if rev_c {
                (pb, pa, [vb0, va0], [vb1, va1])
            } else {
                (pa, pb, [va0, vb0], [va1, vb1])
            };
            let c_arc =
                CurvePatch1D::circular_arc(c0_disk_center, er_e, a, minor_r, minor_r, ua, ub, 1)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "torus sector cyl arc"))?;
            emit_translated_curve_strips(
                &mut k,
                &c_arc,
                &r0,
                &r1,
                0,
                2,
                delta_use,
                false,
                "torus sector cyl strip",
            )?;
        }
    }

    let leaf = finalize_authored_k(k)?;
    Ok((leaf, worst_eta))
}

// ---------------------------------------------------------------------------
// SplinePrism Helical / Rotation Sweep (`spline-bar-screwed-through-rod`)
// ---------------------------------------------------------------------------

fn build_spline_prism_sweep(
    spline: &SplineNet,
    origin_f: P3,
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
    y_min: f64,
    y_max: f64,
    motion: &SweepMotionSpec,
) -> Result<SolidSweepOutput, Cause> {
    let ux = unit(x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "spline prism x"))?;
    let uy = unit(y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "spline prism y"))?;
    let uz = unit(z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "spline prism z"))?;
    if !(y_max > y_min && y_min.is_finite() && y_max.is_finite()) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid spline prism extrusion span",
        ));
    }
    let knots = if !spline.knots.is_empty() {
        spline.knots.clone()
    } else {
        let mut k = Vec::new();
        for &(val, mult) in &spline.knot_multiplicities {
            k.extend(std::iter::repeat_n(val, mult));
        }
        k
    };
    let n_ctrl = spline.control_points.len();
    let deg = spline.degree;
    if n_ctrl < deg + 1 || knots.len() != n_ctrl + deg + 1 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid spline prism curve knots",
        ));
    }
    let wts = if spline.weights.len() == n_ctrl {
        spline.weights.clone()
    } else {
        vec![1.0; n_ctrl]
    };
    let u0 = knots[deg];
    let u1 = knots[n_ctrl];

    // Sample spline and determine orientation in (ux, uz) plane.
    let n_samp = 64usize;
    let mut pts_2d = Vec::with_capacity(n_samp);
    for i in 0..n_samp {
        let u = u0 + (u1 - u0) * (i as f64) / (n_samp as f64);
        let (p, _) = eval_hom_curve(deg, &knots, &spline.control_points, &wts, u)
            .ok_or_else(|| refuse(RefusalKind::WeightDegenerate, "spline eval failed"))?;
        pts_2d.push((p[0], p[2]));
    }
    let mut area2 = 0.0_f64;
    for i in 0..n_samp {
        let (x0, z0) = pts_2d[i];
        let (x1, z1) = pts_2d[(i + 1) % n_samp];
        area2 += x0 * z1 - x1 * z0;
    }
    let sign_n = if area2 >= 0.0 { 1.0 } else { -1.0 };

    let eval_prism_pt_and_n = |u_frac: f64, y_val: f64| -> Option<(P3, P3)> {
        let u = u0 + (u1 - u0) * u_frac.clamp(0.0, 1.0);
        let (p, dp) = eval_hom_curve(deg, &knots, &spline.control_points, &wts, u)?;
        let pos = add(
            origin_f,
            add(scale(ux, p[0]), add(scale(uy, y_val), scale(uz, p[2]))),
        );
        // Outward normal in (ux, uz): sign_n * (dz * ux - dx * uz)
        let n_raw = scale(sub(scale(ux, dp[2]), scale(uz, dp[0])), sign_n);
        let n = unit(n_raw)?;
        Some((pos, n))
    };

    match motion {
        SweepMotionSpec::Translation { .. }
        | SweepMotionSpec::AlongPlanarBezier { .. }
        | SweepMotionSpec::Trochoidal { .. }
        | SweepMotionSpec::GrowingLeadHelical { .. }
        | SweepMotionSpec::HelicalThenTranslation { .. }
        | SweepMotionSpec::DualRotation { .. }
        | SweepMotionSpec::RackRoll { .. } => Err(refuse(
            RefusalKind::ProfileCollapse,
            "spline prism only supports fixed-axis rotation or helix",
        )),
        SweepMotionSpec::Rotation {
            origin,
            axis,
            angle_rad,
        }
        | SweepMotionSpec::Helical {
            origin,
            axis,
            turn_rad: angle_rad,
            ..
        } => {
            let lead = match motion {
                SweepMotionSpec::Helical { lead, .. } => *lead,
                _ => 0.0,
            };
            let is_helical = matches!(motion, SweepMotionSpec::Helical { .. });
            let axis_u = unit(*axis)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "spline prism axis"))?;
            let vel = |x: P3| -> P3 {
                let base = add(cross(axis_u, sub(x, *origin)), scale(axis_u, lead));
                if *angle_rad >= 0.0 {
                    base
                } else {
                    scale(base, -1.0)
                }
            };

            // Compute grazing parameter y_loop(u_frac) in [y_min, y_max]:
            // Phi(u, y) = n(u) . vel(pos(u, y)) = a(u) + b(u) * y.
            let y_graze = |u_frac: f64| -> Option<f64> {
                let (p_lo, n) = eval_prism_pt_and_n(u_frac, y_min)?;
                let (p_hi, _) = eval_prism_pt_and_n(u_frac, y_max)?;
                let phi_lo = dot(n, vel(p_lo));
                let phi_hi = dot(n, vel(p_hi));
                if phi_lo * phi_hi <= 0.0 {
                    let denom = phi_hi - phi_lo;
                    let phi_ref = phi_lo.abs().max(phi_hi.abs()).max(1.0);
                    if denom.abs() > TOL_REL_12 * phi_ref {
                        let t = (-phi_lo / denom).clamp(0.0, 1.0);
                        Some(y_min + t * (y_max - y_min))
                    } else {
                        Some(0.5 * (y_min + y_max))
                    }
                } else if phi_lo > 0.0 {
                    Some(y_min)
                } else {
                    Some(y_max)
                }
            };

            // Estimate min_r and max_rad for eta <= 10^-8 * min_r.
            let mut r_max = 0.0_f64;
            let mut min_r = (y_max - y_min).abs();
            for i in 0..n_samp {
                let uf = (i as f64) / (n_samp as f64);
                let yg = y_graze(uf).unwrap_or(y_min);
                if let Some((p, _)) = eval_prism_pt_and_n(uf, yg) {
                    let d = sub(p, *origin);
                    let perp = sub(d, scale(axis_u, dot(d, axis_u)));
                    let r = norm(perp);
                    r_max = r_max.max(r);
                    if r > 0.0 {
                        min_r = min_r.min(r);
                    }
                }
            }
            if !min_r.is_finite() {
                min_r = r_max;
            }

            let n_segs_u = 8usize;
            let mut grade = ConstructionGrade::CERTIFIED;
            let mut residuals = Vec::new();
            let mut worst_eta = 0.0_f64;
            let mut g_curves = Vec::with_capacity(n_segs_u);
            for seg_i in 0..n_segs_u {
                let ua = (seg_i as f64) / (n_segs_u as f64);
                let ub = ((seg_i + 1) as f64) / (n_segs_u as f64);
                let (c_patch, eta_c) = CurvePatch1D::fit_cubic_samples(
                    |uf| {
                        let yg = y_graze(uf).unwrap_or(y_min);
                        eval_prism_pt_and_n(uf, yg)
                            .map(|(p, _)| p)
                            .unwrap_or(origin_f)
                    },
                    ua,
                    ub,
                    min_r,
                    8,
                );
                worst_eta = worst_eta.max(eta_c);
                g_curves.push(c_patch);
            }

            let quarter = std::f64::consts::FRAC_PI_2;
            let n_bands = ((angle_rad.abs() / quarter).ceil() as usize).max(1);
            let band_dth = *angle_rad / (n_bands as f64);
            let (sub_spans, eta_h) = if is_helical {
                quintic_span_count(r_max, band_dth, min_r)
            } else {
                (1, 0.0)
            };
            worst_eta = worst_eta.max(eta_h);
            record_fitted_grade(
                &mut grade,
                &mut residuals,
                "solid_sweep.spline_prism_sweep",
                worst_eta,
                min_r,
            );

            // Build closed AuthoredK with ingress cap (theta=0), swept walls, egress cap (theta=angle_rad).
            let mut k = AuthoredK::default();
            let total_st = n_bands * sub_spans;
            // Create ring vertices along the grazing loop at every station `0..=total_st`.
            let mut loop_counts = Vec::with_capacity(n_segs_u);
            for gc in &g_curves {
                loop_counts.push(gc.u_samples.len() - 1);
            }
            let total_u: usize = loop_counts.iter().sum();
            let mut rings = Vec::with_capacity(total_st + 1);
            for st in 0..=total_st {
                let th = if st == total_st {
                    *angle_rad
                } else {
                    *angle_rad * (st as f64) / (total_st as f64)
                };
                let mut ring = Vec::with_capacity(total_u);
                for (seg_i, gc) in g_curves.iter().enumerate() {
                    let nu = loop_counts[seg_i];
                    for s in 0..nu {
                        let p0 = gc.eval_at_sample(s);
                        let p = if is_helical {
                            screw_point(p0, *origin, axis_u, lead, th)
                        } else {
                            rotate_point(p0, *origin, axis_u, th)
                        };
                        ring.push(k.vertex(p));
                    }
                }
                rings.push(ring);
            }

            for b in 0..n_bands {
                let s0 = b * sub_spans;
                let s1 = (b + 1) * sub_spans;
                let th_a = (b as f64) * band_dth;
                let th_b = if b + 1 == n_bands {
                    *angle_rad
                } else {
                    ((b + 1) as f64) * band_dth
                };
                let mut u_off = 0usize;
                for gc in &g_curves {
                    u_off += emit_rot_or_screw_curve_strips(
                        &mut k,
                        gc,
                        &rings,
                        s0,
                        s1,
                        u_off,
                        total_u,
                        *origin,
                        axis_u,
                        lead,
                        th_a,
                        th_b,
                        is_helical,
                        "spline prism swept wall net",
                    )?;
                }
            }

            emit_carried_ring_cap(&mut k, &g_curves, &rings[0], |p| p, true)?;
            emit_carried_ring_cap(
                &mut k,
                &g_curves,
                &rings[total_st],
                |p| {
                    if is_helical {
                        screw_point(p, *origin, axis_u, lead, *angle_rad)
                    } else {
                        rotate_point(p, *origin, axis_u, *angle_rad)
                    }
                },
                false,
            )?;
            let leaf = finalize_authored_k(k)?;
            Ok(SolidSweepOutput {
                leaves: vec![leaf],
                grade,
                residuals,
            })
        }
    }
}

// ---------------------------------------------------------------------------
// General Grazing-Loop Sweeps for Leaning Cylinders, Cones, Tori, Revolved
// ---------------------------------------------------------------------------

/// Builds an exact single-leaf `AuthoredK` solid for a cylinder whose axis is
/// perpendicularly pierced at `z_crit` by a pure-rotation axis (`0 < |turn_rad| < pi`),
/// joining the two spherical end-cap envelopes and `z = +-radius` sector plates to the
/// four Steinmetz-trimmed cylinder flanks.
#[allow(clippy::too_many_arguments)]
fn build_pierced_perp_cylinder_rotation(
    p0: P3,
    ca: P3,
    radius: f64,
    h_len: f64,
    z_crit: f64,
    m_origin: P3,
    ma: P3,
    turn_rad: f64,
) -> Result<Option<SolidSweepOutput>, Cause> {
    if dot(ca, ma).abs() > TOL_REL_8 {
        return Ok(None);
    }
    let turn = turn_rad.abs();
    if !(turn > TOL_REL_6 && turn < std::f64::consts::PI - TOL_REL_6) {
        return Ok(None);
    }
    let ax_eff = scale(ma, turn_rad.signum());
    let er = ca;
    let et = cross(ax_eff, er);
    let p_axis = add(p0, scale(er, z_crit));
    let axis_rel = sub(p_axis, m_origin);
    if dot(axis_rel, er).hypot(dot(axis_rel, et)) > TOL_REL_6 * h_len {
        return Ok(None);
    }
    let a_len = z_crit;
    let b_len = h_len - z_crit;
    let half_rem = 0.5 * (std::f64::consts::PI - turn);
    let x_s = radius / half_rem.tan();
    if a_len <= x_s * (1.0 + TOL_REL_6) || b_len <= x_s * (1.0 + TOL_REL_6) {
        return Ok(None);
    }

    let (sub_al, eta_q) = quintic_span_count(radius, std::f64::consts::PI, radius);
    let nv = sub_al.max(12);
    let d_al = std::f64::consts::PI / (nv as f64);
    let (sub_a_u, eta_au) =
        quintic_span_count(a_len + radius, turn + 2.0 * (radius / a_len).atan(), radius);
    let (sub_b_u, eta_bu) =
        quintic_span_count(b_len + radius, turn + 2.0 * (radius / b_len).atan(), radius);
    let nu_a = sub_a_u.max(8);
    let nu_b = sub_b_u.max(8);

    let pt_local = |x: f64, y: f64, z: f64, th: f64| -> P3 {
        add(
            p_axis,
            add(
                rotate_dir(add(scale(er, x), scale(et, y)), ax_eff, th),
                scale(ax_eff, z),
            ),
        )
    };
    let (cheb_nodes, inv_b5) = cheb5_nodes_and_inv();

    let mut k = AuthoredK::default();
    let pole_bot = k.vertex(pt_local(0.0, 0.0, -radius, 0.0));
    let pole_top = k.vertex(pt_local(0.0, 0.0, radius, 0.0));
    let al_vals: Vec<f64> = (0..=nv)
        .map(|iv| -std::f64::consts::FRAC_PI_2 + (iv as f64) * d_al)
        .collect();

    let mut s1_v = Vec::with_capacity(nv + 1);
    let mut s2_v = Vec::with_capacity(nv + 1);
    for (iv, &al) in al_vals.iter().enumerate() {
        if iv == 0 {
            s1_v.push(pole_bot);
            s2_v.push(pole_bot);
        } else if iv == nv {
            s1_v.push(pole_top);
            s2_v.push(pole_top);
        } else {
            let (sa, ca_ang) = al.sin_cos();
            s1_v.push(k.vertex(pt_local(-x_s * ca_ang, radius * ca_ang, radius * sa, 0.0)));
            s2_v.push(k.vertex(pt_local(x_s * ca_ang, -radius * ca_ang, radius * sa, 0.0)));
        }
    }

    let build_cap_grid =
        |k: &mut AuthoredK, cap_len: f64, base_phi: f64, nu: usize| -> Vec<Vec<usize>> {
            let mut grid = vec![vec![0usize; nv + 1]; nu + 1];
            for iu in 0..=nu {
                let u = (iu as f64) / (nu as f64);
                for (iv, &al) in al_vals.iter().enumerate() {
                    let (sa, ca_ang) = al.sin_cos();
                    let w = radius * ca_ang;
                    let d_phi = w.atan2(cap_len);
                    let phi = base_phi - d_phi + u * (turn + 2.0 * d_phi);
                    let r_xy = cap_len.hypot(w);
                    let (sp, cp) = phi.sin_cos();
                    grid[iu][iv] = k.vertex(pt_local(r_xy * cp, r_xy * sp, radius * sa, 0.0));
                }
            }
            grid
        };
    let gb = build_cap_grid(&mut k, b_len, 0.0, nu_b);
    let ga = build_cap_grid(&mut k, a_len, std::f64::consts::PI, nu_a);

    let bern5_eval = |t: f64| -> [f64; 6] {
        let om = 1.0 - t;
        std::array::from_fn(|p| binom(5, p) * t.powi(p as i32) * om.powi((5 - p) as i32))
    };

    let mut worst_eta = eta_q.max(eta_au).max(eta_bu);
    let mut emit_cap_and_plates = |k: &mut AuthoredK,
                                   cap_len: f64,
                                   base_phi: f64,
                                   x_loc: f64,
                                   y_u0: f64,
                                   y_u1: f64,
                                   nu: usize,
                                   grid: &[Vec<usize>]|
     -> Result<(), Cause> {
        let cap_eval = |u: f64, al: f64| -> P3 {
            let (sa, ca_ang) = al.sin_cos();
            let w = radius * ca_ang;
            let d_phi = w.atan2(cap_len);
            let phi = base_phi - d_phi + u * (turn + 2.0 * d_phi);
            let r_xy = cap_len.hypot(w);
            let (sp, cp) = phi.sin_cos();
            pt_local(r_xy * cp, r_xy * sp, radius * sa, 0.0)
        };
        let d_phi_u = turn / (nu as f64);
        for iu in 0..nu {
            let ua = (iu as f64) / (nu as f64);
            let ub = ((iu + 1) as f64) / (nu as f64);
            let phi_u0 = base_phi + (iu as f64) * d_phi_u;
            let (cc_p, sc_p) = quintic_trig_span(phi_u0, d_phi_u);
            for iv in 0..nv {
                let al0 = al_vals[iv];
                let al1 = al_vals[iv + 1];
                let mut g = [[[0.0; 3]; 6]; 6];
                for i in 0..6 {
                    let u = ua + (ub - ua) * cheb_nodes[i];
                    for j in 0..6 {
                        let al = al0 + (al1 - al0) * cheb_nodes[j];
                        g[i][j] = cap_eval(u, al);
                    }
                }
                let mut c_ctrl = [[[0.0; 3]; 6]; 6];
                for p in 0..6 {
                    for q in 0..6 {
                        let mut acc = [0.0; 3];
                        for i in 0..6 {
                            for j in 0..6 {
                                acc = add(acc, scale(g[i][j], inv_b5[p][i] * inv_b5[q][j]));
                            }
                        }
                        c_ctrl[p][q] = acc;
                    }
                }
                // Snap boundary curves bit-for-bit to adjacent quintic circular arcs.
                let (cc_a, sc_a) = quintic_trig_span(al0, d_al);
                if iu == 0 {
                    for q in 0..6 {
                        c_ctrl[0][q] = pt_local(x_loc, y_u0 * cc_a[q], radius * sc_a[q], 0.0);
                    }
                }
                if iu + 1 == nu {
                    for q in 0..6 {
                        c_ctrl[5][q] = pt_local(x_loc, y_u1 * cc_a[q], radius * sc_a[q], turn);
                    }
                }
                if iv == 0 {
                    for p in 0..6 {
                        c_ctrl[p][0] = pt_local(cap_len * cc_p[p], cap_len * sc_p[p], -radius, 0.0);
                    }
                }
                if iv + 1 == nv {
                    for p in 0..6 {
                        c_ctrl[p][5] = pt_local(cap_len * cc_p[p], cap_len * sc_p[p], radius, 0.0);
                    }
                }
                for &tu in &[0.19_f64, 0.5, 0.81] {
                    let bu = bern5_eval(tu);
                    for &tv in &[0.19_f64, 0.5, 0.81] {
                        let bv = bern5_eval(tv);
                        let mut approx = [0.0; 3];
                        for p in 0..6 {
                            for q in 0..6 {
                                approx = add(approx, scale(c_ctrl[p][q], bu[p] * bv[q]));
                            }
                        }
                        let exact = cap_eval(ua + (ub - ua) * tu, al0 + (al1 - al0) * tv);
                        worst_eta = worst_eta.max(norm(sub(approx, exact)));
                    }
                }
                let mut pts = Vec::with_capacity(36);
                for q in 0..6 {
                    for p in 0..6 {
                        pts.push(c_ctrl[p][q]);
                    }
                }
                let net = RationalNet::from_parts(
                    5,
                    5,
                    bezier_knots(5),
                    bezier_knots(5),
                    pts,
                    vec![1.0; 36],
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "pierced cyl cap net"))?;
                k.face_with_net(
                    &[
                        grid[iu][iv],
                        grid[iu + 1][iv],
                        grid[iu + 1][iv + 1],
                        grid[iu][iv + 1],
                    ],
                    &[EdgeGeom::Spline; 4],
                    Some(net),
                );
            }
            // Top (+radius) and bottom (-radius) flat sector plates sharing outer arc bit-for-bit.
            let mut top_pts = Vec::with_capacity(12);
            let mut bot_pts = Vec::with_capacity(12);
            let p_top_pole = pt_local(0.0, 0.0, radius, 0.0);
            let p_bot_pole = pt_local(0.0, 0.0, -radius, 0.0);
            top_pts.extend(std::iter::repeat_n(p_top_pole, 6));
            bot_pts.extend(std::iter::repeat_n(p_bot_pole, 6));
            for p in 0..6 {
                top_pts.push(pt_local(cap_len * cc_p[p], cap_len * sc_p[p], radius, 0.0));
                bot_pts.push(pt_local(cap_len * cc_p[p], cap_len * sc_p[p], -radius, 0.0));
            }
            let top_net = RationalNet::from_parts_with_pole(
                5,
                1,
                bezier_knots(5),
                bezier_knots(1),
                top_pts,
                vec![1.0; 12],
                vec![[1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
                0,
                [0.0, 0.0],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "pierced cyl top sector net"))?;
            k.face_with_net(
                &[pole_top, grid[iu][nv], grid[iu + 1][nv]],
                &[EdgeGeom::Spline; 3],
                Some(top_net),
            );
            let bot_net = RationalNet::from_parts_with_pole(
                5,
                1,
                bezier_knots(5),
                bezier_knots(1),
                bot_pts,
                vec![1.0; 12],
                vec![[0.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                0,
                [1.0, 0.0],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "pierced cyl bot sector net"))?;
            k.face_with_net(
                &[pole_bot, grid[iu + 1][0], grid[iu][0]],
                &[EdgeGeom::Spline; 3],
                Some(bot_net),
            );
        }
        Ok(())
    };
    emit_cap_and_plates(&mut k, b_len, 0.0, b_len, -radius, radius, nu_b, &gb)?;
    emit_cap_and_plates(
        &mut k,
        a_len,
        std::f64::consts::PI,
        -a_len,
        radius,
        -radius,
        nu_a,
        &ga,
    )?;

    let emit_flank = |k: &mut AuthoredK,
                      th: f64,
                      y_sign: f64,
                      x0_const: Option<f64>,
                      x0_s_mul: f64,
                      x1_const: Option<f64>,
                      x1_s_mul: f64,
                      u0_verts: &[usize],
                      u1_verts: &[usize]|
     -> Result<(), Cause> {
        for iv in 0..nv {
            let (cc_a, sc_a) = quintic_trig_span(al_vals[iv], d_al);
            let mut pts = Vec::with_capacity(12);
            for q in 0..6 {
                let c_q = cc_a[q];
                let s_q = sc_a[q];
                let x0 = x0_const.unwrap_or(x0_s_mul * c_q);
                let x1 = x1_const.unwrap_or(x1_s_mul * c_q);
                pts.push(pt_local(x0, y_sign * radius * c_q, radius * s_q, th));
                pts.push(pt_local(x1, y_sign * radius * c_q, radius * s_q, th));
            }
            let net = RationalNet::from_parts(
                1,
                5,
                bezier_knots(1),
                bezier_knots(5),
                pts,
                vec![1.0; 12],
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "pierced cyl flank net"))?;
            k.face_with_net(
                &[
                    u0_verts[iv],
                    u1_verts[iv],
                    u1_verts[iv + 1],
                    u0_verts[iv + 1],
                ],
                &[EdgeGeom::Spline; 4],
                Some(net),
            );
        }
        Ok(())
    };
    emit_flank(
        &mut k,
        0.0,
        -1.0,
        None,
        x_s,
        Some(b_len),
        0.0,
        &s2_v,
        &gb[0],
    )?;
    emit_flank(
        &mut k,
        turn,
        -1.0,
        Some(-a_len),
        0.0,
        None,
        -x_s,
        &ga[nu_a],
        &s2_v,
    )?;
    emit_flank(
        &mut k,
        turn,
        1.0,
        Some(b_len),
        0.0,
        None,
        x_s,
        &gb[nu_b],
        &s1_v,
    )?;
    emit_flank(
        &mut k,
        0.0,
        1.0,
        None,
        -x_s,
        Some(-a_len),
        0.0,
        &s1_v,
        &ga[0],
    )?;

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.pierced_cyl_rot",
        worst_eta,
        radius,
    );
    Ok(Some(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    }))
}

/// Sweeps a general cylinder `(c_origin, c_axis, radius, height)` under rotation or helix.
fn build_cylinder_rot_or_screw(
    c_origin: P3,
    c_axis: P3,
    radius: f64,
    height: f64,
    m_origin: P3,
    m_axis: P3,
    lead: f64,
    turn_rad: f64,
    is_helical: bool,
) -> Result<SolidSweepOutput, Cause> {
    let mut ca = unit(c_axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "cyl axis"))?;
    let ma = unit(m_axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "motion axis"))?;
    if !(radius > 0.0 && radius.is_finite() && height.is_finite() && height != 0.0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid cylinder dimensions",
        ));
    }
    let (mut p0, mut p1) = if height >= 0.0 {
        (c_origin, add(c_origin, scale(ca, height)))
    } else {
        (add(c_origin, scale(ca, height)), c_origin)
    };
    // If cylinder axis is parallel to motion axis and pure rotation:
    if !is_helical && norm(cross(ca, ma)) <= TOL_REL_11 {
        let h_len = norm(sub(p1, p0));
        let z0 = 0.0;
        let segs = vec![
            MeridianSeg::Line {
                r0: 0.0,
                z0,
                r1: radius,
                z1: z0,
            },
            MeridianSeg::Line {
                r0: radius,
                z0,
                r1: radius,
                z1: z0 + h_len,
            },
            MeridianSeg::Line {
                r0: radius,
                z0: z0 + h_len,
                r1: 0.0,
                z1: z0 + h_len,
            },
        ];
        return build_parallel_revolved_rotation(p0, &segs, m_origin, ma, turn_rad);
    }

    // General leaning cylinder or helical cylinder:
    // Use grazing equation Phi(alpha, z) = A(z)*cos(alpha) + B(z)*sin(alpha) = 0 on cylinder wall!
    let vel = |x: P3| -> P3 {
        let base = add(cross(ma, sub(x, m_origin)), scale(ma, lead));
        if turn_rad >= 0.0 {
            base
        } else {
            scale(base, -1.0)
        }
    };
    // Normalize cylinder direction so `phi_bot = dot(-ca, vel(p0)) <= 0.0` (and `phi_top = -phi_bot >= 0.0`).
    if dot(scale(ca, -1.0), vel(p0)) > 0.0 {
        std::mem::swap(&mut p0, &mut p1);
        ca = scale(ca, -1.0);
    }
    let (e1, e2) =
        orthonormal_basis(ca).ok_or_else(|| refuse(RefusalKind::FrameSingular, "cyl basis"))?;
    let h_len = norm(sub(p1, p0));
    let v_p0 = vel(p0);
    let dv_dz = scale(sub(vel(p1), v_p0), 1.0 / h_len);
    let a0 = dot(e1, v_p0);
    let a1 = dot(e1, dv_dz);
    let b0 = dot(e2, v_p0);
    let b1 = dot(e2, dv_dz);
    let ab_scale = a0
        .hypot(b0)
        .max(a1.hypot(b1) * h_len)
        .max(norm(v_p0))
        .max(f64::MIN_POSITIVE);
    // Phi(alpha, z) = (a0 + a1*z)*cos(alpha) + (b0 + b1*z)*sin(alpha).
    let denom = a1 * a1 + b1 * b1;
    let z_crit = if denom > TOL_TINY_16 {
        -(a0 * a1 + b0 * b1) / denom
    } else {
        -1.0
    };
    if !is_helical && z_crit > TOL_REL_6 * h_len && z_crit < (1.0 - TOL_REL_6) * h_len {
        let v_crit = (a0 + a1 * z_crit).hypot(b0 + b1 * z_crit);
        if v_crit <= TOL_REL_6 * ab_scale {
            if let Some(out) = build_pierced_perp_cylinder_rotation(
                p0, ca, radius, h_len, z_crit, m_origin, ma, turn_rad,
            )? {
                return Ok(out);
            }
            return Err(refuse(
                RefusalKind::NotBuilt {
                    link: "R2-contact".into(),
                },
                "cylinder rotation axis pierces cylinder wall interior",
            ));
        }
    }

    let cyl_pt = |z: f64, alpha: f64| -> P3 {
        let (sa, ca_ang) = alpha.sin_cos();
        add(
            p0,
            add(
                scale(ca, z),
                add(scale(e1, radius * ca_ang), scale(e2, radius * sa)),
            ),
        )
    };
    let dir_at = |z: f64| -> (f64, f64) {
        let az = a0 + a1 * z;
        let bz = b0 + b1 * z;
        if az.hypot(bz) <= TOL_REL_12 * ab_scale {
            if z <= 0.5 * h_len {
                (a1, b1)
            } else {
                (-a1, -b1)
            }
        } else {
            (az, bz)
        }
    };
    let alpha_graze = |z: f64, branch: usize| -> f64 {
        let (az, bz) = dir_at(z);
        let base = (-az).atan2(bz);
        if branch == 0 {
            base
        } else {
            base + std::f64::consts::PI
        }
    };

    // Estimate r_max for quintic span count.
    let mut r_max = 0.0_f64;
    for &p in &[p0, p1] {
        let d = sub(p, m_origin);
        r_max = r_max.max(norm(sub(d, scale(ma, dot(d, ma)))) + radius);
    }
    let min_r = radius.min(h_len);

    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    let mut worst_eta = 0.0_f64;

    let phi_bot = dot(scale(ca, -1.0), v_p0);
    let phi_top = dot(ca, vel(p1));
    let zero_axial = phi_bot.abs() <= TOL_REL_9 * ab_scale;

    let (mut g0, eta0) =
        CurvePatch1D::fit_cubic_samples(|z| cyl_pt(z, alpha_graze(z, 0)), 0.0, h_len, min_r, 8);
    let (mut g1, eta1) =
        CurvePatch1D::fit_cubic_samples(|z| cyl_pt(z, alpha_graze(z, 1)), h_len, 0.0, min_r, 8);
    worst_eta = worst_eta.max(eta0).max(eta1);
    let n_z = (g0.u_samples.len() - 1).max(g1.u_samples.len() - 1);
    if !zero_axial && (g0.u_samples.len() - 1 != n_z || g1.u_samples.len() - 1 != n_z) {
        let (g0_u, e0_u) =
            CurvePatch1D::fit_cubic_fixed_spans(|z| cyl_pt(z, alpha_graze(z, 0)), 0.0, h_len, n_z);
        let (g1_u, e1_u) =
            CurvePatch1D::fit_cubic_fixed_spans(|z| cyl_pt(z, alpha_graze(z, 1)), h_len, 0.0, n_z);
        g0 = g0_u;
        g1 = g1_u;
        worst_eta = worst_eta.max(e0_u).max(e1_u);
    }

    let (az_b, bz_b) = dir_at(0.0);
    let (az_t, bz_t) = dir_at(h_len);
    let a_bot0 = (-az_b).atan2(bz_b);
    let a_bot1 = a_bot0 + std::f64::consts::PI;
    let a_top0 = (-az_t).atan2(bz_t);
    let a_top1 = a_top0 + std::f64::consts::PI;

    let bot_mid_ang = 0.5 * (a_bot0 + a_bot1);
    let bot_ingress = az_b * bot_mid_ang.cos() + bz_b * bot_mid_ang.sin() < 0.0;
    let (b_start, b_end) = if zero_axial {
        if bot_ingress {
            (a_bot1, a_bot0 + std::f64::consts::TAU)
        } else {
            (a_bot1, a_bot0)
        }
    } else if (phi_bot < 0.0) ^ bot_ingress {
        (a_bot1, a_bot0)
    } else {
        (a_bot1, a_bot0 + std::f64::consts::TAU)
    };
    let top_mid_ang = 0.5 * (a_top0 + a_top1);
    let top_egress = az_t * top_mid_ang.cos() + bz_t * top_mid_ang.sin() > 0.0;
    let (t_start, t_end) = if zero_axial {
        if top_egress {
            (a_top0, a_top1)
        } else {
            (a_top0, a_top1 - std::f64::consts::TAU)
        }
    } else if (phi_top > 0.0) ^ top_egress {
        (a_top0, a_top1)
    } else {
        (a_top0, a_top1 - std::f64::consts::TAU)
    };

    // Split rim arcs into two <= 90-deg arcs each.
    let rim_segs = |c: P3, s_a: f64, e_a: f64| -> Result<Vec<CurvePatch1D>, Cause> {
        let mid = 0.5 * (s_a + e_a);
        let c1 = CurvePatch1D::circular_arc(c, e1, e2, radius, radius, s_a, mid, 6)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl rim arc 1"))?;
        let c2 = CurvePatch1D::circular_arc(c, e1, e2, radius, radius, mid, e_a, 6)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl rim arc 2"))?;
        Ok(vec![c1, c2])
    };
    let top_rims = rim_segs(p1, t_start, t_end)?;
    let bot_rims = rim_segs(p0, b_start, b_end)?;

    let quarter = std::f64::consts::FRAC_PI_2;
    let n_bands = ((turn_rad.abs() / quarter).ceil() as usize).max(1);
    let band_dth = turn_rad / (n_bands as f64);
    let (sub_spans, eta_h) = if is_helical {
        quintic_span_count(r_max, band_dth, min_r)
    } else {
        (1, 0.0)
    };
    worst_eta = worst_eta.max(eta_h);

    let mut all_curves = Vec::with_capacity(8);
    all_curves.push(g0);
    let ma_eff = if turn_rad >= 0.0 { ma } else { scale(ma, -1.0) };
    let u_tan = cross(ma_eff, ca);
    if is_helical && zero_axial && norm(u_tan) > TOL_REL_8 {
        // When `vel(p0)` is perpendicular to the cylinder axis on a helical sweep, the flat
        // end disks have grazing diameter chords `dot(p - p0, u_tan) = 0` flanked by short rim
        // arcs joining `g0` and `g1`.
        let d_chord = unit(cross(ca, u_tan))
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "cyl chord basis"))?;
        let alpha_c = dot(d_chord, e2).atan2(dot(d_chord, e1));
        let wrap_near = |target: f64, mut ang: f64| -> f64 {
            while ang - target > std::f64::consts::PI {
                ang -= std::f64::consts::TAU;
            }
            while target - ang > std::f64::consts::PI {
                ang += std::f64::consts::TAU;
            }
            ang
        };
        let pair_chord = |a0: f64, a1: f64| -> (f64, f64) {
            let c0 = wrap_near(a0, alpha_c);
            if (c0 - a0).abs() <= std::f64::consts::FRAC_PI_2 {
                (c0, wrap_near(a1, alpha_c + std::f64::consts::PI))
            } else {
                (
                    wrap_near(a0, alpha_c + std::f64::consts::PI),
                    wrap_near(a1, alpha_c),
                )
            }
        };
        let (a_c0_top, a_c1_top) = pair_chord(a_top0, a_top1);
        let (a_c0_bot, a_c1_bot) = pair_chord(a_bot0, a_bot1);

        let top_has_0 = (a_c0_top - a_top0).abs() > TOL_REL_8;
        let top_has_1 = (a_top1 - a_c1_top).abs() > TOL_REL_8;
        let p_t0 = cyl_pt(h_len, if top_has_0 { a_c0_top } else { a_top0 });
        let p_t1 = cyl_pt(h_len, if top_has_1 { a_c1_top } else { a_top1 });
        if top_has_0 {
            all_curves.push(
                CurvePatch1D::circular_arc(p1, e1, e2, radius, radius, a_top0, a_c0_top, 3)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl top chord arc 0"))?,
            );
        }
        all_curves.push(CurvePatch1D::line(p_t0, p_t1));
        if top_has_1 {
            all_curves.push(
                CurvePatch1D::circular_arc(p1, e1, e2, radius, radius, a_c1_top, a_top1, 3)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl top chord arc 1"))?,
            );
        }

        all_curves.push(g1);

        let bot_has_1 = (a_c1_bot - a_bot1).abs() > TOL_REL_8;
        let bot_has_0 = (a_bot0 - a_c0_bot).abs() > TOL_REL_8;
        let p_b1 = cyl_pt(0.0, if bot_has_1 { a_c1_bot } else { a_bot1 });
        let p_b0 = cyl_pt(0.0, if bot_has_0 { a_c0_bot } else { a_bot0 });
        if bot_has_1 {
            all_curves.push(
                CurvePatch1D::circular_arc(p0, e1, e2, radius, radius, a_bot1, a_c1_bot, 3)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl bot chord arc 1"))?,
            );
        }
        all_curves.push(CurvePatch1D::line(p_b1, p_b0));
        if bot_has_0 {
            all_curves.push(
                CurvePatch1D::circular_arc(p0, e1, e2, radius, radius, a_c0_bot, a_bot0, 3)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl bot chord arc 0"))?,
            );
        }
    } else {
        all_curves.push(top_rims[0].clone());
        all_curves.push(top_rims[1].clone());
        all_curves.push(g1);
        all_curves.push(bot_rims[0].clone());
        all_curves.push(bot_rims[1].clone());
    }
    let mut k = AuthoredK::default();
    let total_st = n_bands * sub_spans;
    let seg_counts: Vec<usize> = all_curves.iter().map(|c| c.u_samples.len() - 1).collect();
    let total_u: usize = seg_counts.iter().sum();

    let ax_tol = TOL_REL_11 * r_max.max(radius).max(f64::MIN_POSITIVE);
    let mut axis_vids: Vec<Option<usize>> = vec![None; total_u];
    if !is_helical {
        let mut col = 0usize;
        for (si, curve) in all_curves.iter().enumerate() {
            let nu = seg_counts[si];
            for s in 0..nu {
                let pt0 = curve.eval_at_sample(s);
                let d = sub(pt0, m_origin);
                let perp = sub(d, scale(ma, dot(d, ma)));
                if norm(perp) <= ax_tol {
                    axis_vids[col] = Some(k.vertex(pt0));
                }
                col += 1;
            }
        }
    }

    let mut rings = Vec::with_capacity(total_st + 1);
    for st in 0..=total_st {
        let th = if st == total_st {
            turn_rad
        } else {
            turn_rad * (st as f64) / (total_st as f64)
        };
        let mut ring = Vec::with_capacity(total_u);
        let mut col = 0usize;
        for (si, curve) in all_curves.iter().enumerate() {
            let nu = seg_counts[si];
            for s in 0..nu {
                if let Some(vid) = axis_vids[col] {
                    ring.push(vid);
                } else {
                    let pt0 = curve.eval_at_sample(s);
                    let p = if is_helical {
                        screw_point(pt0, m_origin, ma, lead, th)
                    } else {
                        rotate_point(pt0, m_origin, ma, th)
                    };
                    ring.push(k.vertex(p));
                }
                col += 1;
            }
        }
        rings.push(ring);
    }

    for b in 0..n_bands {
        let s0 = b * sub_spans;
        let s1 = (b + 1) * sub_spans;
        let th_a = (b as f64) * band_dth;
        let th_b = if b + 1 == n_bands {
            turn_rad
        } else {
            ((b + 1) as f64) * band_dth
        };
        let mut u_off = 0usize;
        for curve in &all_curves {
            u_off += emit_rot_or_screw_curve_strips(
                &mut k,
                curve,
                &rings,
                s0,
                s1,
                u_off,
                total_u,
                m_origin,
                ma,
                lead,
                th_a,
                th_b,
                is_helical,
                "cyl grazing band net",
            )?;
        }
    }

    let end_xf = |p: P3| -> P3 {
        if is_helical {
            screw_point(p, m_origin, ma, lead, turn_rad)
        } else {
            rotate_point(p, m_origin, ma, turn_rad)
        }
    };
    if zero_axial {
        emit_carried_ring_cap_tagged(&mut k, &all_curves, &rings[0], |p| p, true, true)?;
        emit_carried_ring_cap_tagged(&mut k, &all_curves, &rings[total_st], end_xf, false, true)?;
    } else {
        // Exact disk + half-cylinder wall caps at t=0 (ingress) and t=turn (egress).
        let w_q = (0.5 * std::f64::consts::FRAC_PI_2).cos();
        let cyl_mid_ctrl = |z: f64, dphi: f64| -> P3 {
            let am = alpha_graze(z, 0) + dphi;
            let (sa, ca_ang) = am.sin_cos();
            add(
                p0,
                add(
                    scale(ca, z),
                    add(
                        scale(e1, (radius / w_q) * ca_ang),
                        scale(e2, (radius / w_q) * sa),
                    ),
                ),
            )
        };
        let g0_ref = &all_curves[0];
        let g1_fwd = all_curves[3].reversed();
        let (g_in_mid, e_in_mid) = CurvePatch1D::fit_cubic_fixed_spans(
            |z| cyl_pt(z, alpha_graze(z, 0) - std::f64::consts::FRAC_PI_2),
            0.0,
            h_len,
            n_z,
        );
        let (g_eg_mid, e_eg_mid) = CurvePatch1D::fit_cubic_fixed_spans(
            |z| cyl_pt(z, alpha_graze(z, 0) + std::f64::consts::FRAC_PI_2),
            0.0,
            h_len,
            n_z,
        );
        worst_eta = worst_eta.max(e_in_mid).max(e_eg_mid);
        let (q_in_a, _) = CurvePatch1D::fit_cubic_fixed_spans(
            |z| cyl_mid_ctrl(z, -std::f64::consts::FRAC_PI_4),
            0.0,
            h_len,
            n_z,
        );
        let (q_in_b, _) = CurvePatch1D::fit_cubic_fixed_spans(
            |z| cyl_mid_ctrl(z, -3.0 * std::f64::consts::FRAC_PI_4),
            0.0,
            h_len,
            n_z,
        );
        let (q_eg_a, _) = CurvePatch1D::fit_cubic_fixed_spans(
            |z| cyl_mid_ctrl(z, 3.0 * std::f64::consts::FRAC_PI_4),
            0.0,
            h_len,
            n_z,
        );
        let (q_eg_b, _) = CurvePatch1D::fit_cubic_fixed_spans(
            |z| cyl_mid_ctrl(z, std::f64::consts::FRAC_PI_4),
            0.0,
            h_len,
            n_z,
        );

        let off_top0 = seg_counts[0];
        let off_top1 = off_top0 + seg_counts[1];
        let off_g1 = off_top1 + seg_counts[2];
        let off_bot0 = off_g1 + seg_counts[3];
        let off_bot1 = off_bot0 + seg_counts[4];

        let emit_cyl_strip = |k: &mut AuthoredK,
                              left_c: &CurvePatch1D,
                              mid_ctrl_c: &CurvePatch1D,
                              right_c: &CurvePatch1D,
                              left_vids: &[usize],
                              right_vids: &[usize],
                              bot_vids: &[usize],
                              bot_u: &[f64],
                              top_vids: &[usize],
                              top_u: &[f64],
                              xf: &dyn Fn(P3) -> P3|
         -> Result<(), Cause> {
            let l_sp = left_c.split_single_spans();
            let m_sp = mid_ctrl_c.split_single_spans();
            let r_sp = right_c.split_single_spans();
            for sz in 0..n_z {
                let mut pts = Vec::with_capacity(12);
                let mut wts = Vec::with_capacity(12);
                for j in 0..=3 {
                    pts.push(xf(l_sp[sz].pts[j]));
                    wts.push(1.0);
                    pts.push(xf(m_sp[sz].pts[j]));
                    wts.push(w_q);
                    pts.push(xf(r_sp[sz].pts[j]));
                    wts.push(1.0);
                }
                let mut verts = Vec::new();
                let mut geoms = Vec::new();
                let mut luv = Vec::new();
                if sz == 0 {
                    for s in 0..(bot_vids.len() - 1) {
                        verts.push(bot_vids[s]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([bot_u[s], 0.0]);
                    }
                } else {
                    verts.push(left_vids[sz]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([0.0, 0.0]);
                }
                verts.push(right_vids[sz]);
                geoms.push(EdgeGeom::Spline);
                luv.push([1.0, 0.0]);
                if sz + 1 == n_z {
                    for s in 0..(top_vids.len() - 1) {
                        verts.push(top_vids[s]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([top_u[s], 1.0]);
                    }
                } else {
                    verts.push(right_vids[sz + 1]);
                    geoms.push(EdgeGeom::Spline);
                    luv.push([1.0, 1.0]);
                }
                verts.push(left_vids[sz + 1]);
                geoms.push(EdgeGeom::Spline);
                luv.push([0.0, 1.0]);
                let net =
                    RationalNet::from_parts(2, 3, bezier_knots(2), bezier_knots(3), pts, wts, luv)
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "cyl end wall net"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
            Ok(())
        };

        // --- Ingress cap at t = 0: bot_disk(0) + cyl_wall_in(0) ---
        let ring0 = &rings[0];
        let g0_v0: Vec<usize> = (0..n_z)
            .chain(std::iter::once(off_top0))
            .map(|i| ring0[i])
            .collect();
        let g1_v0: Vec<usize> = std::iter::once(off_bot0)
            .chain((0..n_z).map(|s| off_g1 + n_z - 1 - s))
            .map(|i| ring0[i])
            .collect();
        let b_in = rim_segs(p0, a_bot0, a_bot0 - std::f64::consts::PI)?;
        let mut b_in0_vids = Vec::with_capacity(seg_counts[4] + 1);
        b_in0_vids.push(ring0[0]);
        for s in 1..seg_counts[4] {
            b_in0_vids.push(k.vertex(b_in[0].eval_at_sample(s)));
        }
        let bot_in_mid_v = k.vertex(b_in[0].eval_at_sample(seg_counts[4]));
        b_in0_vids.push(bot_in_mid_v);
        let mut b_in1_vids = Vec::with_capacity(seg_counts[5] + 1);
        b_in1_vids.push(bot_in_mid_v);
        for s in 1..seg_counts[5] {
            b_in1_vids.push(k.vertex(b_in[1].eval_at_sample(s)));
        }
        b_in1_vids.push(ring0[off_bot0]);

        let disk0_curves = vec![
            bot_rims[0].clone(),
            bot_rims[1].clone(),
            b_in[0].clone(),
            b_in[1].clone(),
        ];
        let mut disk0_ring = Vec::with_capacity(total_u);
        for i in off_bot0..total_u {
            disk0_ring.push(ring0[i]);
        }
        disk0_ring.extend_from_slice(&b_in0_vids[..seg_counts[4]]);
        disk0_ring.extend_from_slice(&b_in1_vids[..seg_counts[5]]);
        emit_carried_ring_cap_tagged(&mut k, &disk0_curves, &disk0_ring, |p| p, true, true)?;

        let mut mid_in_vids = Vec::with_capacity(n_z + 1);
        mid_in_vids.push(bot_in_mid_v);
        for sz in 1..n_z {
            mid_in_vids.push(k.vertex(g_in_mid.eval_at_sample(sz)));
        }
        mid_in_vids.push(ring0[off_top1]);

        let top0_rev_vids: Vec<usize> = (0..=seg_counts[1])
            .rev()
            .map(|s| ring0[off_top0 + s])
            .collect();
        let top0_rev_u: Vec<f64> = top_rims[0].u_samples.iter().copied().rev().collect();
        let top1_rev_vids: Vec<usize> = (0..=seg_counts[2])
            .rev()
            .map(|s| ring0[off_top1 + s])
            .collect();
        let top1_rev_u: Vec<f64> = top_rims[1].u_samples.iter().copied().rev().collect();
        emit_cyl_strip(
            &mut k,
            g0_ref,
            &q_in_a,
            &g_in_mid,
            &g0_v0,
            &mid_in_vids,
            &b_in0_vids,
            &b_in[0].u_samples,
            &top0_rev_vids,
            &top0_rev_u,
            &|p| p,
        )?;
        emit_cyl_strip(
            &mut k,
            &g_in_mid,
            &q_in_b,
            &g1_fwd,
            &mid_in_vids,
            &g1_v0,
            &b_in1_vids,
            &b_in[1].u_samples,
            &top1_rev_vids,
            &top1_rev_u,
            &|p| p,
        )?;

        // --- Egress cap at t = turn: top_disk(turn) + cyl_wall_eg(turn) ---
        let ring1 = &rings[total_st];
        let g0_v1: Vec<usize> = (0..n_z)
            .chain(std::iter::once(off_top0))
            .map(|i| ring1[i])
            .collect();
        let g1_v1: Vec<usize> = std::iter::once(off_bot0)
            .chain((0..n_z).map(|s| off_g1 + n_z - 1 - s))
            .map(|i| ring1[i])
            .collect();
        let t_eg = rim_segs(p1, a_top1, a_top0)?;
        let mut t_eg0_vids = Vec::with_capacity(seg_counts[1] + 1);
        t_eg0_vids.push(ring1[off_g1]);
        for s in 1..seg_counts[1] {
            t_eg0_vids.push(k.vertex(end_xf(t_eg[0].eval_at_sample(s))));
        }
        let top_eg_mid_v = k.vertex(end_xf(t_eg[0].eval_at_sample(seg_counts[1])));
        t_eg0_vids.push(top_eg_mid_v);
        let mut t_eg1_vids = Vec::with_capacity(seg_counts[2] + 1);
        t_eg1_vids.push(top_eg_mid_v);
        for s in 1..seg_counts[2] {
            t_eg1_vids.push(k.vertex(end_xf(t_eg[1].eval_at_sample(s))));
        }
        t_eg1_vids.push(ring1[off_top0]);

        let disk1_curves = vec![
            top_rims[0].clone(),
            top_rims[1].clone(),
            t_eg[0].clone(),
            t_eg[1].clone(),
        ];
        let mut disk1_ring = Vec::with_capacity(total_u);
        for &vid in &ring1[off_top0..off_g1] {
            disk1_ring.push(vid);
        }
        disk1_ring.extend_from_slice(&t_eg0_vids[..seg_counts[1]]);
        disk1_ring.extend_from_slice(&t_eg1_vids[..seg_counts[2]]);
        emit_carried_ring_cap_tagged(&mut k, &disk1_curves, &disk1_ring, end_xf, false, true)?;

        let mut mid_eg_vids = Vec::with_capacity(n_z + 1);
        mid_eg_vids.push(ring1[off_bot1]);
        for sz in 1..n_z {
            mid_eg_vids.push(k.vertex(end_xf(g_eg_mid.eval_at_sample(sz))));
        }
        mid_eg_vids.push(top_eg_mid_v);

        let bot0_vids: Vec<usize> = (0..=seg_counts[4]).map(|s| ring1[off_bot0 + s]).collect();
        let mut bot1_vids: Vec<usize> = (0..seg_counts[5]).map(|s| ring1[off_bot1 + s]).collect();
        bot1_vids.push(ring1[0]);
        let t_eg0_rev_vids: Vec<usize> = t_eg0_vids.iter().copied().rev().collect();
        let t_eg0_rev_u: Vec<f64> = t_eg[0].u_samples.iter().copied().rev().collect();
        let t_eg1_rev_vids: Vec<usize> = t_eg1_vids.iter().copied().rev().collect();
        let t_eg1_rev_u: Vec<f64> = t_eg[1].u_samples.iter().copied().rev().collect();
        emit_cyl_strip(
            &mut k,
            &g1_fwd,
            &q_eg_a,
            &g_eg_mid,
            &g1_v1,
            &mid_eg_vids,
            &bot0_vids,
            &bot_rims[0].u_samples,
            &t_eg0_rev_vids,
            &t_eg0_rev_u,
            &end_xf,
        )?;
        emit_cyl_strip(
            &mut k,
            &g_eg_mid,
            &q_eg_b,
            g0_ref,
            &mid_eg_vids,
            &g0_v1,
            &bot1_vids,
            &bot_rims[1].u_samples,
            &t_eg1_rev_vids,
            &t_eg1_rev_u,
            &end_xf,
        )?;
    }
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.cyl_grazing_sweep",
        worst_eta,
        radius,
    );
    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

/// Sweeps a general revolved tool / cone / torus under rotation or screw via
/// meridian-sampled grazing-envelope reconstruction.
fn combine_leaves_bool(
    leaves: &[LeafSolid],
    expr: truck_shapeops::boolean::boolfn::Expr,
    err_tag: &str,
) -> Result<LeafSolid, Cause> {
    use truck_shapeops::boolean::boolfn::BoolFn;
    let node = truck_epistemics::realize::NodeId::new([0u8; 32]);
    crate::realize::realize_as_leaf_solid(leaves, &BoolFn::new(expr), &node)
        .map_err(|r| {
            refuse(
                RefusalKind::AssemblyNonManifold,
                &format!("{err_tag}: {r:?}"),
            )
        })?
        .ok_or_else(|| refuse(RefusalKind::AssemblyNonManifold, err_tag))
}

fn build_box_leaf(
    center: P3,
    he: [f64; 3],
    x_dir: P3,
    y_dir: P3,
    z_dir: P3,
) -> Result<LeafSolid, Cause> {
    let poly = poly_from_box(center, he, x_dir, y_dir, z_dir)?;
    let mut k = AuthoredK::default();
    let vids: Vec<usize> = poly.verts.iter().map(|&p| k.vertex(p)).collect();
    for f in &poly.faces {
        let f_vids: Vec<usize> = f.iter().map(|&vi| vids[vi]).collect();
        let f_pts: Vec<P3> = f.iter().map(|&vi| poly.verts[vi]).collect();
        let geoms = vec![EdgeGeom::Line; f_vids.len()];
        emit_planar_spline_face(&mut k, &f_vids, &f_pts, &geoms)?;
    }
    finalize_authored_k(k)
}

pub(super) fn eval_cheb5_multi_u(
    knots_u: &[f64],
    knots_v: &[f64],
    pts: &[P3],
    nv: usize,
    u: f64,
    v: f64,
) -> P3 {
    let cu = knots_u.len() - 6;
    let _ = knots_v;
    let nu = (cu - 1) / 5;
    let iu = ((u.clamp(0.0, 1.0) * (nu as f64)).floor() as usize).min(nu - 1);
    let iv = ((v.clamp(0.0, 1.0) * (nv as f64)).floor() as usize).min(nv - 1);
    let lu = (u * (nu as f64) - (iu as f64)).clamp(0.0, 1.0);
    let lv = (v * (nv as f64) - (iv as f64)).clamp(0.0, 1.0);
    let bern5 = |t: f64| -> [f64; 6] {
        let s = 1.0 - t;
        [
            s * s * s * s * s,
            5.0 * s * s * s * s * t,
            10.0 * s * s * s * t * t,
            10.0 * s * s * t * t * t,
            5.0 * s * t * t * t * t,
            t * t * t * t * t,
        ]
    };
    let bu = bern5(lu);
    let bv = bern5(lv);
    let mut out = [0.0; 3];
    for a in 0..6 {
        for b in 0..6 {
            let p = pts[(5 * iv + b) * cu + (5 * iu + a)];
            let w = bu[a] * bv[b];
            out[0] += w * p[0];
            out[1] += w * p[1];
            out[2] += w * p[2];
        }
    }
    out
}

#[allow(clippy::type_complexity)]
pub(super) fn fit_cheb5_multispan_surface<F: Fn(f64, f64) -> P3>(
    eval_uv: F,
    nu: usize,
    nv: usize,
) -> (Vec<f64>, Vec<f64>, Vec<P3>, Vec<f64>, f64) {
    let nu = nu.max(1);
    let nv = nv.max(1);
    let make_knots = |n: usize| -> Vec<f64> {
        let mut ks = Vec::with_capacity(5 * n + 7);
        ks.extend(std::iter::repeat_n(0.0, 6));
        for i in 1..n {
            let u = (i as f64) / (n as f64);
            ks.extend(std::iter::repeat_n(u, 5));
        }
        ks.extend(std::iter::repeat_n(1.0, 6));
        ks
    };
    let ku = make_knots(nu);
    let kv = make_knots(nv);
    let cu = 5 * nu + 1;
    let cv = 5 * nv + 1;
    let (cheb, inv_b5) = cheb5_nodes_and_inv();
    let mut pts = vec![[0.0; 3]; cu * cv];
    for iu in 0..nu {
        for iv in 0..nv {
            let mut samp = [[[0.0; 3]; 6]; 6];
            for a in 0..6 {
                let u = ((iu as f64) + cheb[a]) / (nu as f64);
                for b in 0..6 {
                    let v = ((iv as f64) + cheb[b]) / (nv as f64);
                    samp[a][b] = eval_uv(u, v);
                }
            }
            let mut tmp = [[[0.0; 3]; 6]; 6];
            for c in 0..6 {
                for b in 0..6 {
                    let mut acc = [0.0; 3];
                    for a in 0..6 {
                        acc = add(acc, scale(samp[a][b], inv_b5[c][a]));
                    }
                    tmp[c][b] = acc;
                }
            }
            for c in 0..6 {
                for d in 0..6 {
                    let mut acc = [0.0; 3];
                    for b in 0..6 {
                        acc = add(acc, scale(tmp[c][b], inv_b5[d][b]));
                    }
                    pts[(5 * iv + d) * cu + (5 * iu + c)] = acc;
                }
            }
        }
    }
    let wts = vec![1.0; cu * cv];
    let mut eta = 0.0_f64;
    for iu in 0..nu {
        for iv in 0..nv {
            for (ou, ov) in [(0.5, 0.5), (0.25, 0.25)] {
                let u = ((iu as f64) + ou) / (nu as f64);
                let v = ((iv as f64) + ov) / (nv as f64);
                let p_true = eval_uv(u, v);
                let p_fit = eval_cheb5_multi_u(&ku, &kv, &pts, nv, u, v);
                eta = eta.max(norm(sub(p_fit, p_true)));
            }
        }
    }
    (ku, kv, pts, wts, eta)
}

#[derive(Clone, Copy)]
struct RevolvedPhiCtx {
    tool_origin: P3,
    ta: P3,
    e1: P3,
    e2: P3,
    m_origin: P3,
    ma: P3,
    ma_s: P3,
    lead_s: f64,
    wind: f64,
}

impl RevolvedPhiCtx {
    fn vel(&self, x: P3) -> P3 {
        add(
            cross(self.ma_s, sub(x, self.m_origin)),
            scale(self.ma, self.lead_s),
        )
    }

    fn tool_pt(&self, r: f64, z: f64, alpha: f64) -> P3 {
        let (sa, ca) = alpha.sin_cos();
        add(
            self.tool_origin,
            add(
                scale(self.ta, z),
                add(scale(self.e1, r * ca), scale(self.e2, r * sa)),
            ),
        )
    }

    fn tool_norm(&self, nr: f64, nz: f64, alpha: f64) -> P3 {
        let (sa, ca) = alpha.sin_cos();
        add(
            scale(self.ta, nz),
            add(scale(self.e1, nr * ca), scale(self.e2, nr * sa)),
        )
    }

    fn phi_abc(&self, r: f64, z: f64, nr: f64, nz: f64) -> (f64, f64, f64) {
        let p_ax = add(self.tool_origin, scale(self.ta, z));
        let v_ax = self.vel(p_ax);
        let a_c = nr * dot(self.e1, v_ax) + nz * dot(self.ta, cross(self.ma_s, scale(self.e1, r)));
        let b_c = nr * dot(self.e2, v_ax) + nz * dot(self.ta, cross(self.ma_s, scale(self.e2, r)));
        let c_c = nz * dot(self.ta, v_ax);
        (a_c, b_c, c_c)
    }

    /// Evaluates `(base, delta)` robustly, including the `r -> 0` limit on planar disks where `C == 0`.
    fn base_delta_for_seg(&self, seg: &MeridianSeg, t: f64) -> Option<(f64, f64)> {
        let (r, z, nr, nz) = seg.eval_rz_n(t, self.wind);
        let (mut a_c, mut b_c, c_c) = self.phi_abc(r, z, nr, nz);
        let mut mag = a_c.hypot(b_c);
        if mag <= TOL_REL_12 * r.abs().max(1.0) && c_c.abs() <= TOL_REL_12 {
            // Degenerate center of flat disk where Phi = r * (A0 cos a + B0 sin a) = 0.
            let (rm, zm, nrm, nzm) = seg.eval_rz_n(0.5, self.wind);
            let (am, bm, _) = self.phi_abc(rm, zm, nrm, nzm);
            if am.hypot(bm) > TOL_REL_12 {
                a_c = am;
                b_c = bm;
                mag = am.hypot(bm);
            }
        }
        if mag <= TOL_TINY_16 {
            return None;
        }
        let rhs = -c_c / mag;
        if rhs.abs() > 1.0 + TOL_REL_7 {
            return None;
        }
        let base = b_c.atan2(a_c);
        let delta = rhs.clamp(-1.0, 1.0).acos();
        Some((base, delta))
    }

    fn phi_val(&self, r: f64, z: f64, nr: f64, nz: f64, alpha: f64) -> f64 {
        let (a_c, b_c, c_c) = self.phi_abc(r, z, nr, nz);
        let (sa, ca) = alpha.sin_cos();
        a_c * ca + b_c * sa + c_c
    }
}

fn unwrap_angle(a: f64, prev: f64) -> f64 {
    let mut res = a;
    while res - prev > std::f64::consts::PI {
        res -= std::f64::consts::TAU;
    }
    while res - prev < -std::f64::consts::PI {
        res += std::f64::consts::TAU;
    }
    res
}

fn norm_angle_0_tau(a: f64) -> f64 {
    let mut r = a.rem_euclid(std::f64::consts::TAU);
    if r >= std::f64::consts::TAU - TOL_REL_12 {
        r = 0.0;
    }
    r
}

fn build_lathe_from_curves(
    origin: P3,
    ax_x: P3,
    ax_y: P3,
    ax_z: P3,
    curves: &[CurvePatch1D],
    flip_outward: bool,
) -> Result<LeafSolid, Cause> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let mut scale_m = 0.0_f64;
    for c in curves {
        for &p in &c.pts {
            let rel = sub(p, origin);
            let h = dot(rel, ax_z);
            let rr = norm(sub(rel, scale(ax_z, h)));
            scale_m = scale_m.max(rr).max(h.abs());
        }
    }
    let ax_tol = TOL_REL_12 * scale_m.max(f64::MIN_POSITIVE);
    let _ = (ax_x, ax_y);
    let mut oriented_curves = Vec::with_capacity(curves.len());
    for c in curves {
        let p_mid = c.eval_at(0.5).unwrap_or(c.pts[0]);
        let d_u = c.eval_deriv_at(0.5).unwrap_or([0.0, 0.0, 1.0]);
        let rel = sub(p_mid, origin);
        let t_th = cross(ax_z, rel);
        let n_cur = cross(d_u, t_th);
        // Right-hand cross(t_u, t_th) in (er, ax_z): if `flip_outward`, reverse curve.
        let _ = n_cur;
        let _ = ax_tol;
        if flip_outward {
            oriented_curves.push(c.reversed());
        } else {
            oriented_curves.push(c.clone());
        }
    }
    if flip_outward {
        oriented_curves.reverse();
    }
    let total_st = 4usize;
    let total_u: usize = oriented_curves.iter().map(|c| c.u_samples.len() - 1).sum();
    let mut k = AuthoredK::default();
    let mut rings = vec![Vec::with_capacity(total_u); total_st + 1];
    for c in &oriented_curves {
        let nu = c.u_samples.len() - 1;
        for s in 0..nu {
            let p0 = c.eval_at_sample(s);
            let rel = sub(p0, origin);
            let r_rad = norm(sub(rel, scale(ax_z, dot(rel, ax_z))));
            if r_rad <= ax_tol {
                let av = k.vertex(add(origin, scale(ax_z, dot(rel, ax_z))));
                for ring in &mut rings {
                    ring.push(av);
                }
            } else {
                let mut v_start = 0usize;
                for (st, ring) in rings.iter_mut().enumerate() {
                    if st == total_st {
                        ring.push(v_start);
                    } else {
                        let th = (st as f64) * quarter;
                        let p = rotate_point(p0, origin, ax_z, th);
                        let vid = k.vertex(p);
                        if st == 0 {
                            v_start = vid;
                        }
                        ring.push(vid);
                    }
                }
            }
        }
    }
    for b in 0..4usize {
        let th_a = (b as f64) * quarter;
        let th_b = ((b + 1) as f64) * quarter;
        let mut u_off = 0usize;
        for c in &oriented_curves {
            u_off += emit_rot_or_screw_curve_strips(
                &mut k,
                c,
                &rings,
                b,
                b + 1,
                u_off,
                total_u,
                origin,
                ax_z,
                0.0,
                th_a,
                th_b,
                false,
                "lathe from curves",
            )?;
        }
    }
    finalize_authored_k(k)
}

fn meridian_signed_dist(segs: &[MeridianSeg], r_q: f64, z_q: f64) -> f64 {
    // Discretize arcs/ellipses cleanly (32 chords) for 2D winding + point distance.
    let mut poly: Vec<(f64, f64, f64, f64)> = Vec::new();
    for &seg in segs {
        match seg {
            MeridianSeg::Line { r0, z0, r1, z1 } => poly.push((r0, z0, r1, z1)),
            MeridianSeg::Arc { .. } | MeridianSeg::Ellipse { .. } => {
                let n = 32usize;
                let mut prev = seg.eval_rz_n(0.0, 1.0);
                for i in 1..=n {
                    let cur = seg.eval_rz_n((i as f64) / (n as f64), 1.0);
                    poly.push((prev.0, prev.1, cur.0, cur.1));
                    prev = cur;
                }
            }
        }
    }
    let mut inside = false;
    let mut min_d2 = f64::INFINITY;
    for &(r0, z0, r1, z1) in &poly {
        if (z0 > z_q) != (z1 > z_q) {
            let t = (z_q - z0) / (z1 - z0);
            let r_int = r0 + t * (r1 - r0);
            if r_q < r_int {
                inside = !inside;
            }
        }
        let dr = r1 - r0;
        let dz = z1 - z0;
        let len2 = dr * dr + dz * dz;
        let proj = if len2 > 0.0 {
            (((r_q - r0) * dr + (z_q - z0) * dz) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d2 = (r_q - (r0 + proj * dr)).powi(2) + (z_q - (z0 + proj * dz)).powi(2);
        min_d2 = min_d2.min(d2);
    }
    let d = min_d2.sqrt();
    if inside { -d } else { d }
}

fn in_revolved_tool_rz(
    ctx: &RevolvedPhiCtx,
    segs: &[MeridianSeg],
    r_axis: f64,
    z_axis: f64,
) -> bool {
    if r_axis < 0.0 {
        return false;
    }
    let (er_m, et_m) = match orthonormal_basis(ctx.ma) {
        Some(b) => b,
        None => return false,
    };
    let sd_at = |phi: f64| -> f64 {
        let (sp, cp) = phi.sin_cos();
        let p = add(
            ctx.m_origin,
            add(
                scale(ctx.ma, z_axis),
                scale(add(scale(er_m, cp), scale(et_m, sp)), r_axis),
            ),
        );
        let d = sub(p, ctx.tool_origin);
        let z_loc = dot(d, ctx.ta);
        let r_sq = (dot(d, d) - z_loc * z_loc).max(0.0);
        meridian_signed_dist(segs, r_sq.sqrt(), z_loc)
    };
    let n_phi = 96usize;
    let mut best_phi = 0.0_f64;
    let mut best_sd = f64::INFINITY;
    for i in 0..n_phi {
        let phi = std::f64::consts::TAU * (i as f64) / (n_phi as f64);
        let sd = sd_at(phi);
        if sd < 0.0 {
            return true;
        }
        if sd < best_sd {
            best_sd = sd;
            best_phi = phi;
        }
    }
    let step = std::f64::consts::TAU / (n_phi as f64);
    let mut a = best_phi - step;
    let mut b = best_phi + step;
    let gr = 0.618_033_988_749_894_9_f64;
    let mut c = b - gr * (b - a);
    let mut d = a + gr * (b - a);
    let mut fc = sd_at(c);
    let mut fd = sd_at(d);
    for _ in 0..18 {
        if fc < 0.0 || fd < 0.0 {
            return true;
        }
        if fc < fd {
            b = d;
            d = c;
            fd = fc;
            c = b - gr * (b - a);
            fc = sd_at(c);
        } else {
            a = c;
            c = d;
            fc = fd;
            d = a + gr * (b - a);
            fd = sd_at(d);
        }
    }
    fc.min(fd) < 0.0
}

#[derive(Clone, Copy)]
enum BandKind {
    FullNeg,
    FullPos,
    Split,
}

struct MeridianBand {
    seg: MeridianSeg,
    t_a: f64,
    t_b: f64,
    kind: BandKind,
}

fn decompose_meridian_bands(
    ctx: &RevolvedPhiCtx,
    segs: &[MeridianSeg],
    ax_tol: f64,
) -> Result<Vec<MeridianBand>, Cause> {
    let mut work_segs: Vec<MeridianSeg> = Vec::new();
    for &seg in segs {
        let (r0, _, _, _) = seg.eval_rz_n(0.0, ctx.wind);
        let (r1, _, _, _) = seg.eval_rz_n(1.0, ctx.wind);
        if r0 <= ax_tol && r1 <= ax_tol {
            if let MeridianSeg::Line { .. } = seg {
                continue;
            }
        }
        work_segs.push(seg);
    }
    if work_segs.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "revolved profile collapsed onto axis",
        ));
    }

    let seg_bands_for = |seg: MeridianSeg| -> Vec<MeridianBand> {
        let eval_fc = |t: f64| -> (f64, f64, f64) {
            let (r, z, nr, nz) = seg.eval_rz_n(t, ctx.wind);
            let (a_c, b_c, c_c) = ctx.phi_abc(r, z, nr, nz);
            let mag = a_c.hypot(b_c);
            (c_c + mag, c_c - mag, mag.max(c_c.abs()))
        };
        let bisect = |idx: usize, mut t0: f64, mut t1: f64| -> f64 {
            let v0 = if idx == 0 {
                eval_fc(t0).0
            } else {
                eval_fc(t0).1
            };
            for _ in 0..52 {
                let tm = 0.5 * (t0 + t1);
                let vm = if idx == 0 {
                    eval_fc(tm).0
                } else {
                    eval_fc(tm).1
                };
                if v0 * vm <= 0.0 {
                    t1 = tm;
                } else {
                    t0 = tm;
                }
            }
            0.5 * (t0 + t1)
        };
        let mut ts = vec![0.0_f64];
        let n_scan = 128usize;
        let mut prev = eval_fc(0.0);
        for i in 1..=n_scan {
            let t = (i as f64) / (n_scan as f64);
            let cur = eval_fc(t);
            let t_prev = ((i - 1) as f64) / (n_scan as f64);
            if (prev.0 * cur.0 < 0.0) || (prev.0 != 0.0 && cur.0 == 0.0) {
                let r_t = bisect(0, t_prev, t);
                if ts.iter().all(|&x| (r_t - x).abs() > TOL_REL_9) && (1.0 - r_t).abs() > TOL_REL_9
                {
                    ts.push(r_t);
                }
            }
            if (prev.1 * cur.1 < 0.0) || (prev.1 != 0.0 && cur.1 == 0.0) {
                let r_t = bisect(1, t_prev, t);
                if ts.iter().all(|&x| (r_t - x).abs() > TOL_REL_9) && (1.0 - r_t).abs() > TOL_REL_9
                {
                    ts.push(r_t);
                }
            }
            prev = cur;
        }
        ts.push(1.0);
        ts.sort_by(|a, b| a.total_cmp(b));
        let mut out = Vec::new();
        for w in ts.windows(2) {
            let (ta, tb) = (w[0], w[1]);
            if tb - ta <= TOL_REL_10 {
                continue;
            }
            let tm = 0.5 * (ta + tb);
            let (fp, fm, sc) = eval_fc(tm);
            let tol = TOL_REL_12 * sc.max(TOL_REL_12);
            let kind = if fp < -tol {
                BandKind::FullNeg
            } else if fm > tol {
                BandKind::FullPos
            } else {
                BandKind::Split
            };
            let max_ang = match seg {
                MeridianSeg::Arc { a0, a1, .. } | MeridianSeg::Ellipse { a0, a1, .. } => {
                    (a1 - a0).abs() * (tb - ta)
                }
                MeridianSeg::Line { .. } => 0.0,
            };
            let n_sub = if max_ang > std::f64::consts::FRAC_PI_2 + TOL_REL_6 {
                (max_ang / std::f64::consts::FRAC_PI_2).ceil() as usize
            } else {
                1
            };
            for j in 0..n_sub {
                let sa = ta + (tb - ta) * (j as f64) / (n_sub as f64);
                let sb = ta + (tb - ta) * ((j + 1) as f64) / (n_sub as f64);
                out.push(MeridianBand {
                    seg,
                    t_a: sa,
                    t_b: sb,
                    kind,
                });
            }
        }
        out
    };

    // If single closed 360-deg torus arc/ellipse and it has an interior non-Split transition or
    // FullNeg/FullPos, rotate start angle away from split interior so seam doesn't bisect a region.
    if work_segs.len() == 1 {
        if let MeridianSeg::Arc {
            cr,
            cz,
            radius,
            a0,
            a1,
        } = work_segs[0]
        {
            if (a1 - a0).abs() >= std::f64::consts::TAU - TOL_REL_6 {
                let initial = seg_bands_for(work_segs[0]);
                if let Some(first_split_or_full) = initial
                    .iter()
                    .find(|b| matches!(b.kind, BandKind::FullNeg | BandKind::FullPos))
                {
                    let a_shift =
                        a0 + (a1 - a0) * 0.5 * (first_split_or_full.t_a + first_split_or_full.t_b);
                    work_segs[0] = MeridianSeg::Arc {
                        cr,
                        cz,
                        radius,
                        a0: a_shift,
                        a1: a_shift + (a1 - a0),
                    };
                }
            }
        }
    }

    let mut all_bands = Vec::new();
    for seg in work_segs {
        all_bands.extend(seg_bands_for(seg));
    }
    Ok(all_bands)
}

fn build_revolved_full_rot_lathe(
    tool_origin: P3,
    ta: P3,
    segs: &[MeridianSeg],
    m_origin: P3,
    ma: P3,
) -> Result<SolidSweepOutput, Cause> {
    let (e1, e2) =
        orthonormal_basis(ta).ok_or_else(|| refuse(RefusalKind::FrameSingular, "tool frame"))?;
    let (er_m, et_m) =
        orthonormal_basis(ma).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis frame"))?;
    let wind = if MeridianSeg::signed_area2(segs) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let ctx = RevolvedPhiCtx {
        tool_origin,
        ta,
        e1,
        e2,
        m_origin,
        ma,
        ma_s: ma,
        lead_s: 0.0,
        wind,
    };
    let mut scale_m = 0.0_f64;
    for s in segs {
        scale_m = scale_m.max(s.r_max()).max(s.z_bounds().1.abs());
    }
    let d_rel = norm(sub(tool_origin, m_origin));
    scale_m = scale_m.max(d_rel).max(1.0);
    let ax_tol = TOL_REL_12 * scale_m;
    let bands = decompose_meridian_bands(&ctx, segs, ax_tol)?;

    let to_rz = |p: P3| -> (f64, f64) {
        let rel = sub(p, m_origin);
        let z = dot(rel, ma);
        let r = norm(sub(rel, scale(ma, z)));
        (r, z)
    };

    #[derive(Clone)]
    enum RzCurveKind {
        Grazing {
            seg: MeridianSeg,
            t_a: f64,
            t_b: f64,
            sign_delta: f64,
        },
        Ridge {
            r_k: f64,
            z_k: f64,
            a0: f64,
            a1: f64,
        },
    }

    let eval_rz_curve = |kind: &RzCurveKind, u: f64| -> (f64, f64) {
        let u = u.clamp(0.0, 1.0);
        match *kind {
            RzCurveKind::Grazing {
                seg,
                t_a,
                t_b,
                sign_delta,
            } => {
                let t = t_a + u * (t_b - t_a);
                let (r, z, _, _) = seg.eval_rz_n(t, wind);
                if let Some((base, delta)) = ctx.base_delta_for_seg(&seg, t) {
                    to_rz(ctx.tool_pt(r, z, base + sign_delta * delta))
                } else {
                    to_rz(ctx.tool_pt(r, z, 0.0))
                }
            }
            RzCurveKind::Ridge { r_k, z_k, a0, a1 } => {
                to_rz(ctx.tool_pt(r_k, z_k, a0 + u * (a1 - a0)))
            }
        }
    };

    let mut raw_curves: Vec<RzCurveKind> = Vec::new();
    for b in &bands {
        if matches!(b.kind, BandKind::Split) {
            raw_curves.push(RzCurveKind::Grazing {
                seg: b.seg,
                t_a: b.t_a,
                t_b: b.t_b,
                sign_delta: 1.0,
            });
            raw_curves.push(RzCurveKind::Grazing {
                seg: b.seg,
                t_a: b.t_a,
                t_b: b.t_b,
                sign_delta: -1.0,
            });
        }
    }

    // Add sharp-corner ridge arcs where adjacent segments meet at r > 0 and Phi_prev * Phi_next < 0.
    let n_b = bands.len();
    for k_i in 0..n_b {
        let b_prev = &bands[(k_i + n_b - 1) % n_b];
        let b_next = &bands[k_i];
        let (r_p, z_p, nr_p, nz_p) = b_prev.seg.eval_rz_n(b_prev.t_b, wind);
        let (r_n, z_n, nr_n, nz_n) = b_next.seg.eval_rz_n(b_next.t_a, wind);
        if (r_p - r_n).hypot(z_p - z_n) > TOL_REL_7 * scale_m || r_p <= ax_tol {
            continue;
        }
        if (nr_p - nr_n).hypot(nz_p - nz_n) <= TOL_REL_7 {
            continue;
        }
        let mut roots = Vec::new();
        if let Some((bp, dp)) = ctx.base_delta_for_seg(&b_prev.seg, b_prev.t_b) {
            roots.push(norm_angle_0_tau(bp + dp));
            roots.push(norm_angle_0_tau(bp - dp));
        }
        if let Some((bn, dn)) = ctx.base_delta_for_seg(&b_next.seg, b_next.t_a) {
            roots.push(norm_angle_0_tau(bn + dn));
            roots.push(norm_angle_0_tau(bn - dn));
        }
        roots.sort_by(|a, b| a.total_cmp(b));
        let mut uniq: Vec<f64> = Vec::new();
        for r in roots {
            if uniq.last().is_none_or(|&u| (r - u).abs() > TOL_REL_7) {
                uniq.push(r);
            }
        }
        if uniq.len() >= 2
            && (uniq[0] + std::f64::consts::TAU - uniq[uniq.len() - 1]).abs() <= TOL_REL_7
        {
            uniq.pop();
        }
        if uniq.is_empty() {
            uniq = vec![
                0.0,
                std::f64::consts::FRAC_PI_2,
                std::f64::consts::PI,
                3.0 * std::f64::consts::FRAC_PI_2,
            ];
        }
        let m_r = uniq.len();
        for j in 0..m_r {
            let a0 = uniq[j];
            let a1 = if j + 1 < m_r {
                uniq[j + 1]
            } else {
                uniq[0] + std::f64::consts::TAU
            };
            if a1 - a0 <= TOL_REL_7 {
                continue;
            }
            let am = 0.5 * (a0 + a1);
            let fp = ctx.phi_val(r_p, z_p, nr_p, nz_p, am);
            let fn_v = ctx.phi_val(r_n, z_n, nr_n, nz_n, am);
            if fp * fn_v < 0.0 {
                let da = a1 - a0;
                let ns = ((da / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1);
                for s in 0..ns {
                    raw_curves.push(RzCurveKind::Ridge {
                        r_k: r_p,
                        z_k: z_p,
                        a0: a0 + da * (s as f64) / (ns as f64),
                        a1: a0 + da * ((s + 1) as f64) / (ns as f64),
                    });
                }
            }
        }
    }

    // Sample all curves finely in 2D (R, Z), find all pairwise + self intersections, and split.
    let n_s = 64usize;
    let samples: Vec<Vec<(f64, f64)>> = raw_curves
        .iter()
        .map(|c| {
            (0..=n_s)
                .map(|i| eval_rz_curve(c, (i as f64) / (n_s as f64)))
                .collect()
        })
        .collect();
    let mut splits: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; raw_curves.len()];
    let refine_2d =
        |ci: &RzCurveKind, cj: &RzCurveKind, mut ui: f64, mut uj: f64| -> Option<(f64, f64)> {
            let h = TOL_REL_7;
            for _ in 0..10 {
                let pi = eval_rz_curve(ci, ui);
                let pj = eval_rz_curve(cj, uj);
                let fx = pi.0 - pj.0;
                let fy = pi.1 - pj.1;
                if fx.hypot(fy) <= TOL_REL_12 * scale_m {
                    return Some((ui, uj));
                }
                let pi_u = eval_rz_curve(ci, (ui + h).min(1.0));
                let pj_u = eval_rz_curve(cj, (uj + h).min(1.0));
                let hi = (ui + h).min(1.0) - ui;
                let hj = (uj + h).min(1.0) - uj;
                if hi.abs() < TOL_REL_12 || hj.abs() < TOL_REL_12 {
                    break;
                }
                let j11 = (pi_u.0 - pi.0) / hi;
                let j21 = (pi_u.1 - pi.1) / hi;
                let j12 = -(pj_u.0 - pj.0) / hj;
                let j22 = -(pj_u.1 - pj.1) / hj;
                let det = j11 * j22 - j12 * j21;
                if det.abs() <= TOL_ZERO_18 {
                    break;
                }
                let du = (-fx * j22 + fy * j12) / det;
                let dv = (-j11 * fy + j21 * fx) / det;
                ui = (ui + du.clamp(-0.05, 0.05)).clamp(0.0, 1.0);
                uj = (uj + dv.clamp(-0.05, 0.05)).clamp(0.0, 1.0);
            }
            let pi = eval_rz_curve(ci, ui);
            let pj = eval_rz_curve(cj, uj);
            if (pi.0 - pj.0).hypot(pi.1 - pj.1) <= TOL_REL_8 * scale_m {
                Some((ui, uj))
            } else {
                None
            }
        };
    let seg_cross =
        |a0: (f64, f64), a1: (f64, f64), b0: (f64, f64), b1: (f64, f64)| -> Option<(f64, f64)> {
            let dxa = a1.0 - a0.0;
            let dya = a1.1 - a0.1;
            let dxb = b1.0 - b0.0;
            let dyb = b1.1 - b0.1;
            let det = -dxa * dyb + dya * dxb;
            if det.abs() <= TOL_REL_14 * scale_m * scale_m {
                return None;
            }
            let rx = b0.0 - a0.0;
            let ry = b0.1 - a0.1;
            let ta = (-rx * dyb + ry * dxb) / det;
            let tb = (dxa * ry - dya * rx) / det;
            if (-0.01..=1.01).contains(&ta) && (-0.01..=1.01).contains(&tb) {
                Some((ta.clamp(0.0, 1.0), tb.clamp(0.0, 1.0)))
            } else {
                None
            }
        };
    for i in 0..raw_curves.len() {
        for j in i..raw_curves.len() {
            for si in 0..n_s {
                let sj_start = if i == j { si + 2 } else { 0 };
                for sj in sj_start..n_s {
                    if let Some((ta, tb)) = seg_cross(
                        samples[i][si],
                        samples[i][si + 1],
                        samples[j][sj],
                        samples[j][sj + 1],
                    ) {
                        let ui0 = ((si as f64) + ta) / (n_s as f64);
                        let uj0 = ((sj as f64) + tb) / (n_s as f64);
                        if let Some((ui, uj)) = refine_2d(&raw_curves[i], &raw_curves[j], ui0, uj0)
                        {
                            splits[i].push(ui);
                            splits[j].push(uj);
                        }
                    }
                }
            }
        }
    }

    // Filter elementary sub-arcs by left/right 2D membership oracle.
    #[derive(Clone)]
    struct OrientedSubArc {
        curve_idx: usize,
        ua: f64,
        ub: f64,
        p0: (f64, f64),
        p1: (f64, f64),
    }
    let mut kept: Vec<OrientedSubArc> = Vec::new();
    let eps = 2.0e-4 * scale_m.min(1.0).max(scale_m * TOL_REL_4);
    for (ci, c) in raw_curves.iter().enumerate() {
        splits[ci].sort_by(|a, b| a.total_cmp(b));
        let mut uniq_u: Vec<f64> = Vec::new();
        for &u in &splits[ci] {
            if uniq_u
                .last()
                .is_none_or(|&prev| (u - prev).abs() > TOL_REL_6)
            {
                uniq_u.push(u);
            }
        }
        for w in uniq_u.windows(2) {
            let (ua, ub) = (w[0], w[1]);
            let p0 = eval_rz_curve(c, ua);
            let p1 = eval_rz_curve(c, ub);
            let pm = eval_rz_curve(c, 0.5 * (ua + ub));
            if (p1.0 - p0.0).hypot(p1.1 - p0.1) <= TOL_REL_7 * scale_m {
                continue;
            }
            let p_l = eval_rz_curve(c, (0.5 * (ua + ub) - TOL_REL_4).max(ua));
            let p_r = eval_rz_curve(c, (0.5 * (ua + ub) + TOL_REL_4).min(ub));
            let tx = p_r.0 - p_l.0;
            let ty = p_r.1 - p_l.1;
            let tlen = tx.hypot(ty);
            if tlen <= TOL_REL_14 * scale_m {
                continue;
            }
            let nx_left = -ty / tlen;
            let ny_left = tx / tlen;
            let in_left =
                in_revolved_tool_rz(&ctx, segs, pm.0 + eps * nx_left, pm.1 + eps * ny_left);
            let in_right =
                in_revolved_tool_rz(&ctx, segs, pm.0 - eps * nx_left, pm.1 - eps * ny_left);
            if in_left && !in_right {
                kept.push(OrientedSubArc {
                    curve_idx: ci,
                    ua,
                    ub,
                    p0,
                    p1,
                });
            } else if in_right && !in_left {
                kept.push(OrientedSubArc {
                    curve_idx: ci,
                    ua: ub,
                    ub: ua,
                    p0: p1,
                    p1: p0,
                });
            }
        }
    }
    if kept.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "full-rotation (R,Z) envelope extracted no boundary arcs",
        ));
    }

    // Chain surviving arcs head-to-tail into closed 2D (R, Z) loops!
    let mut used = vec![false; kept.len()];
    let mut loops: Vec<Vec<OrientedSubArc>> = Vec::new();
    let snap_tol = TOL_REL_4 * scale_m;
    for start_i in 0..kept.len() {
        if used[start_i] {
            continue;
        }
        used[start_i] = true;
        let mut chain = vec![kept[start_i].clone()];
        let start_pt = kept[start_i].p0;
        loop {
            let cur_end = chain[chain.len() - 1].p1;
            if chain.len() >= 2
                && (cur_end.0 - start_pt.0).hypot(cur_end.1 - start_pt.1) <= snap_tol
            {
                break;
            }
            let mut best: Option<(usize, f64)> = None;
            for (j, cand) in kept.iter().enumerate() {
                if used[j] {
                    continue;
                }
                let d = (cand.p0.0 - cur_end.0).hypot(cand.p0.1 - cur_end.1);
                if best.is_none_or(|(_, bd)| d < bd) {
                    best = Some((j, d));
                }
            }
            match best {
                Some((j, d)) if d <= snap_tol => {
                    used[j] = true;
                    chain.push(kept[j].clone());
                }
                _ => break,
            }
        }
        if chain.len() >= 2 {
            loops.push(chain);
        }
    }
    if loops.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "full-rotation (R,Z) loop assembly failed",
        ));
    }

    let mut worst_eta = 0.0_f64;
    let mut min_r = scale_m;
    let mut outers: Vec<LeafSolid> = Vec::new();
    let mut cavs: Vec<LeafSolid> = Vec::new();
    for ch in &loops {
        let mut area2 = 0.0_f64;
        for a in ch {
            let mut prev = a.p0;
            for k_i in 1..=16 {
                let u = a.ua + (a.ub - a.ua) * (k_i as f64) / 16.0;
                let cur = eval_rz_curve(&raw_curves[a.curve_idx], u);
                area2 += prev.0 * cur.1 - cur.0 * prev.1;
                if cur.0 > ax_tol {
                    min_r = min_r.min(cur.0);
                }
                prev = cur;
            }
        }
        let is_outer = area2 >= 0.0;
        // For outer (CCW in (R, Z), inside on left), flip=true gives outward normal when revolved +phi;
        // for cavity (CW in (R, Z), inside on left -> reverse to CCW so it bounds the positive void).
        let ordered: Vec<OrientedSubArc> = if is_outer {
            ch.clone()
        } else {
            ch.iter()
                .rev()
                .map(|a| OrientedSubArc {
                    curve_idx: a.curve_idx,
                    ua: a.ub,
                    ub: a.ua,
                    p0: a.p1,
                    p1: a.p0,
                })
                .collect()
        };
        let mut curves = Vec::with_capacity(ordered.len());
        for a in &ordered {
            let (cp, eta_c) = CurvePatch1D::fit_cubic_samples(
                |t| {
                    let u = a.ua + t * (a.ub - a.ua);
                    let (r, z) = eval_rz_curve(&raw_curves[a.curve_idx], u);
                    add(m_origin, add(scale(er_m, r), scale(ma, z)))
                },
                0.0,
                1.0,
                min_r,
                8,
            );
            worst_eta = worst_eta.max(eta_c);
            curves.push(cp);
        }
        // Check first arc's outward normal `(t_u x e_phi)` vs right-hand normal of (R, Z) CCW loop (`(dZ, -dR)`).
        let p0 = eval_rz_curve(&raw_curves[ordered[0].curve_idx], ordered[0].ua);
        let p1 = eval_rz_curve(&raw_curves[ordered[0].curve_idx], ordered[0].ub);
        let (dr, dz) = (p1.0 - p0.0, p1.1 - p0.1);
        let t_u_0 = add(scale(er_m, dr), scale(ma, dz));
        let e_phi = cross(ma, er_m);
        let cross_n = cross(t_u_0, e_phi);
        let desired_out = add(scale(er_m, dz), scale(ma, -dr));
        let flip = dot(cross_n, desired_out) < 0.0;
        let solid = build_lathe_from_curves(m_origin, er_m, et_m, ma, &curves, flip)?;
        if is_outer {
            outers.push(solid);
        } else {
            cavs.push(solid);
        }
    }

    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.revolved_full_rot_lathe",
        worst_eta,
        min_r,
    );

    if cavs.is_empty() {
        return Ok(SolidSweepOutput {
            leaves: outers,
            grade,
            residuals,
        });
    }
    use truck_shapeops::boolean::boolfn::Expr;
    let n_out = outers.len();
    let mut all_leaves = outers;
    let n_cav = cavs.len();
    all_leaves.extend(cavs);
    let out_expr = if n_out == 1 {
        Expr::Var(0)
    } else {
        Expr::Or((0..n_out).map(|i| Expr::Var(i as u32)).collect())
    };
    let cav_expr = if n_cav == 1 {
        Expr::Var(n_out as u32)
    } else {
        Expr::Or((0..n_cav).map(|j| Expr::Var((n_out + j) as u32)).collect())
    };
    let combined_expr = Expr::And(vec![out_expr, Expr::Not(Box::new(cav_expr))]);
    let single = combine_leaves_bool(&all_leaves, combined_expr, "revolved full rot cavity")?;
    Ok(SolidSweepOutput {
        leaves: vec![single],
        grade,
        residuals,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_revolved_rot_or_screw_chunk(
    tool_origin: P3,
    ta: P3,
    segs: &[MeridianSeg],
    m_origin: P3,
    ma: P3,
    lead: f64,
    turn_rad: f64,
    is_helical: bool,
) -> Result<(LeafSolid, f64, f64), Cause> {
    let (e1, e2) =
        orthonormal_basis(ta).ok_or_else(|| refuse(RefusalKind::FrameSingular, "tool frame"))?;
    let wind = if MeridianSeg::signed_area2(segs) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let sgn_turn = if turn_rad >= 0.0 { 1.0 } else { -1.0 };
    let ctx = RevolvedPhiCtx {
        tool_origin,
        ta,
        e1,
        e2,
        m_origin,
        ma,
        ma_s: scale(ma, sgn_turn),
        lead_s: sgn_turn * lead,
        wind,
    };
    let mut scale_m = 0.0_f64;
    let mut min_r = f64::INFINITY;
    let mut r_max_ax = 0.0_f64;
    for &seg in segs {
        scale_m = scale_m.max(seg.r_max()).max(seg.z_bounds().1.abs());
        for i in 0..=8 {
            let (r, z, _, _) = seg.eval_rz_n((i as f64) / 8.0, wind);
            if r > 0.0 {
                min_r = min_r.min(r);
            }
            for k_a in 0..4 {
                let p = ctx.tool_pt(r, z, (k_a as f64) * std::f64::consts::FRAC_PI_2);
                let rel = sub(p, m_origin);
                r_max_ax = r_max_ax.max(norm(sub(rel, scale(ma, dot(rel, ma)))));
            }
        }
    }
    if !min_r.is_finite() || min_r <= 0.0 {
        min_r = scale_m.max(f64::MIN_POSITIVE);
    }
    let ax_tol = TOL_REL_12 * scale_m.max(f64::MIN_POSITIVE);
    let bands = decompose_meridian_bands(&ctx, segs, ax_tol)?;
    let nb = bands.len();
    let is_open_pole_chain = {
        let r_start = bands[0].seg.eval_rz_n(bands[0].t_a, wind).0;
        let r_end = bands[nb - 1].seg.eval_rz_n(bands[nb - 1].t_b, wind).0;
        r_start <= ax_tol && r_end <= ax_tol
    };
    let n_nodes = if is_open_pole_chain { nb + 1 } else { nb };

    let quarter = std::f64::consts::FRAC_PI_2;
    let full_rot = !is_helical && (turn_rad.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;
    let n_bands = if full_rot {
        4
    } else {
        ((turn_rad.abs() / quarter).ceil() as usize).max(1)
    };
    let band_dth = turn_rad / (n_bands as f64);
    let (sub_spans, eta_h) = if is_helical {
        quintic_span_count(r_max_ax, band_dth, min_r)
    } else {
        (1, 0.0)
    };
    let total_st = n_bands * sub_spans;
    let xform_at = |p0: P3, th: f64| -> P3 {
        if is_helical {
            screw_point(p0, m_origin, ma, lead, th)
        } else {
            rotate_point(p0, m_origin, ma, th)
        }
    };
    let th_of = |st: usize| -> f64 {
        if st == total_st {
            turn_rad
        } else {
            turn_rad * (st as f64) / (total_st as f64)
        }
    };

    let mut k = AuthoredK::default();
    let mut worst_eta = eta_h;
    let qs_circ = 2usize; // 2 samples per <=30 deg arc
    let max_circ_arc = std::f64::consts::PI / 6.0; // 30 deg -> Cheb5 error <= 1.4e-8

    #[derive(Clone)]
    struct CircleArc {
        a0: f64,
        a1: f64,
        neg_vids: Option<Vec<usize>>, // qs_circ + 1 verts at th=0
        pos_vids: Option<Vec<usize>>, // qs_circ + 1 verts at th=turn
        is_ridge: bool,
    }

    enum JunctionNode {
        AxisPole {
            th_vids: Option<Vec<usize>>, // when Split reaches r=0: total_st + 1 verts
            v_neg: Option<usize>,
            v_pos: Option<usize>,
        },
        Circle {
            arcs: Vec<CircleArc>,
            seam_cols: BTreeMap<usize, Vec<usize>>, // corner/root index -> total_st + 1 vids
        },
    }

    let mut nodes: Vec<JunctionNode> = Vec::with_capacity(n_nodes);
    for node_i in 0..n_nodes {
        let b_next = if is_open_pole_chain && node_i == n_nodes - 1 {
            None
        } else {
            Some(&bands[node_i])
        };
        let b_prev = if is_open_pole_chain && node_i == 0 {
            None
        } else {
            Some(&bands[(node_i + nb - 1) % nb])
        };
        let (r_k, z_k) = if let Some(bn) = b_next {
            let (r, z, _, _) = bn.seg.eval_rz_n(bn.t_a, wind);
            (r, z)
        } else if let Some(bp) = b_prev {
            let (r, z, _, _) = bp.seg.eval_rz_n(bp.t_b, wind);
            (r, z)
        } else {
            unreachable!()
        };

        if r_k <= ax_tol {
            let split_touches = b_next.is_some_and(|b| matches!(b.kind, BandKind::Split))
                || b_prev.is_some_and(|b| matches!(b.kind, BandKind::Split));
            let p_loc = ctx.tool_pt(0.0, z_k, 0.0);
            if split_touches {
                let vids: Vec<usize> = (0..=total_st)
                    .map(|st| k.vertex(xform_at(p_loc, th_of(st))))
                    .collect();
                nodes.push(JunctionNode::AxisPole {
                    th_vids: Some(vids),
                    v_neg: None,
                    v_pos: None,
                });
            } else {
                let needs_neg = b_next.is_some_and(|b| matches!(b.kind, BandKind::FullNeg))
                    || b_prev.is_some_and(|b| matches!(b.kind, BandKind::FullNeg));
                let needs_pos = b_next.is_some_and(|b| matches!(b.kind, BandKind::FullPos))
                    || b_prev.is_some_and(|b| matches!(b.kind, BandKind::FullPos));
                nodes.push(JunctionNode::AxisPole {
                    th_vids: None,
                    v_neg: needs_neg.then(|| k.vertex(p_loc)),
                    v_pos: needs_pos.then(|| k.vertex(xform_at(p_loc, turn_rad))),
                });
            }
            continue;
        }

        // Non-axis circle C_k: collect roots from b_prev (t_b) and b_next (t_a).
        let mut roots: Vec<f64> = Vec::new();
        let mut add_roots = |b_opt: Option<&MeridianBand>, t_eval: f64| {
            if let Some(b) = b_opt {
                if matches!(b.kind, BandKind::Split) {
                    if let Some((base, delta)) = ctx.base_delta_for_seg(&b.seg, t_eval) {
                        roots.push(norm_angle_0_tau(base + delta));
                        roots.push(norm_angle_0_tau(base - delta));
                    }
                }
            }
        };
        add_roots(b_prev, b_prev.map_or(0.0, |b| b.t_b));
        add_roots(b_next, b_next.map_or(0.0, |b| b.t_a));
        roots.sort_by(|a, b| a.total_cmp(b));
        let mut uniq: Vec<f64> = Vec::new();
        for r in roots {
            if uniq.last().is_none_or(|&u| (r - u).abs() > TOL_REL_7) {
                uniq.push(r);
            }
        }
        if uniq.len() >= 2
            && (uniq[0] + std::f64::consts::TAU - uniq[uniq.len() - 1]).abs() <= TOL_REL_7
        {
            uniq.pop();
        }
        if uniq.is_empty() {
            uniq = vec![
                0.0,
                std::f64::consts::FRAC_PI_2,
                std::f64::consts::PI,
                3.0 * std::f64::consts::FRAC_PI_2,
            ];
        }

        let eval_band_phi = |b_opt: Option<&MeridianBand>, t_eval: f64, alpha: f64| -> f64 {
            match b_opt {
                Some(b) => {
                    let (r, z, nr, nz) = b.seg.eval_rz_n(t_eval, wind);
                    let v = ctx.phi_val(r, z, nr, nz, alpha);
                    if v.abs() <= TOL_REL_12 {
                        match b.kind {
                            BandKind::FullNeg => -1.0,
                            BandKind::FullPos => 1.0,
                            BandKind::Split => v,
                        }
                    } else {
                        v
                    }
                }
                None => 0.0,
            }
        };

        let mut arcs: Vec<CircleArc> = Vec::new();
        let m_u = uniq.len();
        for j in 0..m_u {
            let a0_b = uniq[j];
            let a1_b = if j + 1 < m_u {
                uniq[j + 1]
            } else {
                uniq[0] + std::f64::consts::TAU
            };
            let da = a1_b - a0_b;
            let n_sub = ((da / max_circ_arc).ceil() as usize).max(1);
            for s in 0..n_sub {
                let a0 = a0_b + da * (s as f64) / (n_sub as f64);
                let a1 = a0_b + da * ((s + 1) as f64) / (n_sub as f64);
                let am = 0.5 * (a0 + a1);
                let pp = eval_band_phi(b_prev, b_prev.map_or(0.0, |b| b.t_b), am);
                let pn = eval_band_phi(b_next, b_next.map_or(0.0, |b| b.t_a), am);
                let is_ridge = (pp * pn) < 0.0;
                let need_neg = pp < 0.0 || pn < 0.0;
                let need_pos = pp > 0.0 || pn > 0.0;
                let neg_vids = need_neg.then(|| {
                    (0..=qs_circ)
                        .map(|q| {
                            let aq = a0 + (a1 - a0) * (q as f64) / (qs_circ as f64);
                            k.vertex(ctx.tool_pt(r_k, z_k, aq))
                        })
                        .collect()
                });
                let pos_vids = need_pos.then(|| {
                    (0..=qs_circ)
                        .map(|q| {
                            let aq = a0 + (a1 - a0) * (q as f64) / (qs_circ as f64);
                            k.vertex(xform_at(ctx.tool_pt(r_k, z_k, aq), turn_rad))
                        })
                        .collect()
                });
                arcs.push(CircleArc {
                    a0,
                    a1,
                    neg_vids,
                    pos_vids,
                    is_ridge,
                });
            }
        }
        // Stitch shared endpoint vertices between consecutive arcs on neg_vids / pos_vids.
        let n_arcs = arcs.len();
        for j in 0..n_arcs {
            let next_j = (j + 1) % n_arcs;
            if let (Some(va), Some(vb)) = (&arcs[j].neg_vids, &arcs[next_j].neg_vids) {
                let _ = (va, vb);
                let shared = arcs[j].neg_vids.as_ref().map(|v| v[qs_circ]);
                if let (Some(sv), Some(vn)) = (shared, arcs[next_j].neg_vids.as_mut()) {
                    vn[0] = sv;
                }
            }
            if let (Some(va), Some(vb)) = (&arcs[j].pos_vids, &arcs[next_j].pos_vids) {
                let _ = (va, vb);
                let shared = arcs[j].pos_vids.as_ref().map(|v| v[qs_circ]);
                if let (Some(sv), Some(vn)) = (shared, arcs[next_j].pos_vids.as_mut()) {
                    vn[0] = sv;
                }
            }
        }

        // Allocate th trajectory columns at every transition corner (root / ridge boundary).
        let mut seam_cols: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &r_ang in &uniq {
            if let Some(arc_idx) = arcs
                .iter()
                .position(|a| (norm_angle_0_tau(a.a0) - norm_angle_0_tau(r_ang)).abs() <= TOL_REL_7)
            {
                let mut col = Vec::with_capacity(total_st + 1);
                let p0 = ctx.tool_pt(r_k, z_k, arcs[arc_idx].a0);
                let prev_arc_idx = (arc_idx + n_arcs - 1) % n_arcs;
                let v0 = arcs[arc_idx]
                    .neg_vids
                    .as_ref()
                    .map(|v| v[0])
                    .or_else(|| arcs[prev_arc_idx].neg_vids.as_ref().map(|v| v[qs_circ]))
                    .unwrap_or_else(|| k.vertex(p0));
                let v1 = arcs[arc_idx]
                    .pos_vids
                    .as_ref()
                    .map(|v| v[0])
                    .or_else(|| arcs[prev_arc_idx].pos_vids.as_ref().map(|v| v[qs_circ]))
                    .unwrap_or_else(|| k.vertex(xform_at(p0, turn_rad)));
                col.push(v0);
                for st in 1..total_st {
                    col.push(k.vertex(xform_at(p0, th_of(st))));
                }
                col.push(v1);
                seam_cols.insert(arc_idx, col);
            }
        }

        // Emit circular Ridge strips where Phi_prev * Phi_next < 0!
        if let (Some(bp), Some(bn)) = (b_prev, b_next) {
            let (_, _, nr_p, nz_p) = bp.seg.eval_rz_n(bp.t_b, wind);
            let (_, _, nr_n, nz_n) = bn.seg.eval_rz_n(bn.t_a, wind);
            let center_k = add(tool_origin, scale(ta, z_k));
            for (arc_i, arc) in arcs.iter().enumerate() {
                if !arc.is_ridge {
                    continue;
                }
                let next_i = (arc_i + 1) % n_arcs;
                let am = 0.5 * (arc.a0 + arc.a1);
                let n_exp = add(ctx.tool_norm(nr_p, nz_p, am), ctx.tool_norm(nr_n, nz_n, am));
                let (sa, ca) = am.sin_cos();
                let t_al = add(scale(e1, -sa * r_k), scale(e2, ca * r_k));
                let p_m = ctx.tool_pt(r_k, z_k, am);
                let rev_dir = dot(cross(t_al, ctx.vel(p_m)), n_exp) < 0.0;
                let (ua, ub, v_start, v_end) = if rev_dir {
                    (arc.a1, arc.a0, next_i, arc_i)
                } else {
                    (arc.a0, arc.a1, arc_i, next_i)
                };
                let c_ridge =
                    CurvePatch1D::circular_arc(center_k, e1, e2, r_k, r_k, ua, ub, qs_circ)
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "ridge circular arc"))?;
                let mut r_rings = vec![vec![0usize; qs_circ + 1]; total_st + 1];
                let col_s = seam_cols.get(&v_start);
                let col_e = seam_cols.get(&v_end);
                for st in 0..=total_st {
                    for q in 0..=qs_circ {
                        if q == 0 {
                            if let Some(cs) = col_s {
                                r_rings[st][0] = cs[st];
                                continue;
                            }
                        }
                        if q == qs_circ {
                            if let Some(ce) = col_e {
                                r_rings[st][qs_circ] = ce[st];
                                continue;
                            }
                        }
                        if st == 0 {
                            if let Some(nv) = &arc.neg_vids {
                                r_rings[0][q] = if rev_dir { nv[qs_circ - q] } else { nv[q] };
                                continue;
                            }
                        }
                        if st == total_st {
                            if let Some(pv) = &arc.pos_vids {
                                r_rings[total_st][q] =
                                    if rev_dir { pv[qs_circ - q] } else { pv[q] };
                                continue;
                            }
                        }
                        let aq = ua + (ub - ua) * (q as f64) / (qs_circ as f64);
                        r_rings[st][q] = k.vertex(xform_at(ctx.tool_pt(r_k, z_k, aq), th_of(st)));
                    }
                }
                for b in 0..n_bands {
                    let s0 = b * sub_spans;
                    let s1 = (b + 1) * sub_spans;
                    let th_a = (b as f64) * band_dth;
                    let th_b = if b + 1 == n_bands {
                        turn_rad
                    } else {
                        ((b + 1) as f64) * band_dth
                    };
                    emit_rot_or_screw_curve_strips(
                        &mut k,
                        &c_ridge,
                        &r_rings,
                        s0,
                        s1,
                        0,
                        qs_circ + 1,
                        m_origin,
                        ma,
                        lead,
                        th_a,
                        th_b,
                        is_helical,
                        "revolved ridge strip",
                    )?;
                }
            }
        }

        nodes.push(JunctionNode::Circle { arcs, seam_cols });
    }

    // Helper: emit FullNeg (on K(0)) or FullPos (on K(turn)) bands using exact circle arc vertices.
    let emit_full_band = |k: &mut AuthoredK,
                          band: &MeridianBand,
                          n_start: &JunctionNode,
                          n_end: &JunctionNode,
                          is_pos: bool,
                          worst_eta: &mut f64|
     -> Result<(), Cause> {
        let th = if is_pos { turn_rad } else { 0.0 };
        let sub_seg = match band.seg {
            MeridianSeg::Line { r0, z0, r1, z1 } => MeridianSubSeg {
                r0: r0 + band.t_a * (r1 - r0),
                z0: z0 + band.t_a * (z1 - z0),
                r1: r0 + band.t_b * (r1 - r0),
                z1: z0 + band.t_b * (z1 - z0),
                ellipse: None,
            },
            MeridianSeg::Arc {
                cr,
                cz,
                radius,
                a0,
                a1,
            } => {
                let aa = a0 + band.t_a * (a1 - a0);
                let ab = a0 + band.t_b * (a1 - a0);
                MeridianSubSeg {
                    r0: cr + radius * aa.cos(),
                    z0: cz + radius * aa.sin(),
                    r1: cr + radius * ab.cos(),
                    z1: cz + radius * ab.sin(),
                    ellipse: Some((cr, cz, radius, radius, aa, ab)),
                }
            }
            MeridianSeg::Ellipse {
                cr,
                cz,
                rx,
                rz,
                a0,
                a1,
            } => {
                let aa = a0 + band.t_a * (a1 - a0);
                let ab = a0 + band.t_b * (a1 - a0);
                MeridianSubSeg {
                    r0: cr + rx * aa.cos(),
                    z0: cz + rz * aa.sin(),
                    r1: cr + rx * ab.cos(),
                    z1: cz + rz * ab.sin(),
                    ellipse: Some((cr, cz, rx, rz, aa, ab)),
                }
            }
        };
        let (deg_u, ku, u_pts_rz, u_wts) = sub_seg.nurbs_u();
        let p_mid_s = band.seg.eval_rz_n(0.5 * (band.t_a + band.t_b), wind);
        let t_u_dir = {
            let pa = band.seg.eval_rz_n(band.t_a, wind);
            let pb = band.seg.eval_rz_n(band.t_b, wind);
            sub(ctx.tool_pt(pb.0, pb.1, 0.0), ctx.tool_pt(pa.0, pa.1, 0.0))
        };
        let t_v_dir = add(scale(e2, p_mid_s.0), [0.0; 3]);
        let flip_v = dot(
            cross(t_u_dir, t_v_dir),
            ctx.tool_norm(p_mid_s.2, p_mid_s.3, 0.0),
        ) < 0.0;

        let mut build_arc_strip = |a0: f64,
                                   a1: f64,
                                   v0_ring: &[usize],
                                   v1_ring: &[usize],
                                   p0_pole: Option<usize>,
                                   p1_pole: Option<usize>|
         -> Result<_, Cause> {
            let (va, vb) = if flip_v { (a1, a0) } else { (a0, a1) };
            let wa = (0.5 * (vb - va)).cos();
            let am = 0.5 * (va + vb);
            let mut pts = Vec::with_capacity(u_pts_rz.len() * 3);
            let mut wts = Vec::with_capacity(u_pts_rz.len() * 3);
            for &(ang, wv) in &[(va, 1.0), (am, wa), (vb, 1.0)] {
                let (sa, ca) = ang.sin_cos();
                let er = add(scale(e1, ca), scale(e2, sa));
                for (ui, &(r_u, z_u)) in u_pts_rz.iter().enumerate() {
                    let p_loc = add(tool_origin, add(scale(ta, z_u), scale(er, r_u / wv)));
                    pts.push(xform_at(p_loc, th));
                    wts.push(u_wts[ui] * wv);
                }
            }
            let vp: Vec<f64> = (0..=qs_circ)
                .map(|s| conic_arc_u(va + (vb - va) * (s as f64) / (qs_circ as f64), va, vb))
                .collect();
            if let Some(av) = p0_pole {
                let mut verts = Vec::with_capacity(qs_circ + 2);
                let mut geoms = Vec::with_capacity(qs_circ + 2);
                let mut luv = Vec::with_capacity(qs_circ + 2);
                verts.push(av);
                geoms.push(EdgeGeom::Spline);
                luv.push([0.0, 0.0]);
                let idxs: Box<dyn Iterator<Item = usize>> = if flip_v {
                    Box::new(0..=qs_circ)
                } else {
                    Box::new((0..=qs_circ).rev())
                };
                for q in idxs {
                    verts.push(v1_ring[q]);
                    geoms.push(EdgeGeom::Spline);
                    let qq = if flip_v { qs_circ - q } else { q };
                    luv.push([1.0, vp[qq]]);
                }
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    2,
                    ku.clone(),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [0.0, 1.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolved full pole0"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else if let Some(av) = p1_pole {
                let mut verts = Vec::with_capacity(qs_circ + 2);
                let mut geoms = Vec::with_capacity(qs_circ + 2);
                let mut luv = Vec::with_capacity(qs_circ + 2);
                verts.push(av);
                geoms.push(EdgeGeom::Spline);
                luv.push([1.0, 1.0]);
                let idxs: Box<dyn Iterator<Item = usize>> = if flip_v {
                    Box::new((0..=qs_circ).rev())
                } else {
                    Box::new(0..=qs_circ)
                };
                for q in idxs {
                    verts.push(v0_ring[q]);
                    geoms.push(EdgeGeom::Spline);
                    let qq = if flip_v { qs_circ - q } else { q };
                    luv.push([0.0, vp[qq]]);
                }
                let net = RationalNet::from_parts_with_pole(
                    deg_u,
                    2,
                    ku.clone(),
                    bezier_knots(2),
                    pts,
                    wts,
                    luv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolved full pole1"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                let mut verts = Vec::with_capacity(2 * (qs_circ + 1));
                let mut geoms = Vec::with_capacity(2 * (qs_circ + 1));
                let mut luv = Vec::with_capacity(2 * (qs_circ + 1));
                if !flip_v {
                    for q in 0..=qs_circ {
                        verts.push(v0_ring[q]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([0.0, vp[q]]);
                    }
                    for q in (0..=qs_circ).rev() {
                        verts.push(v1_ring[q]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([1.0, vp[q]]);
                    }
                } else {
                    for q in (0..=qs_circ).rev() {
                        verts.push(v0_ring[q]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([0.0, vp[qs_circ - q]]);
                    }
                    for q in 0..=qs_circ {
                        verts.push(v1_ring[q]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([1.0, vp[qs_circ - q]]);
                    }
                }
                let net =
                    RationalNet::from_parts(deg_u, 2, ku.clone(), bezier_knots(2), pts, wts, luv)
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolved full quad"))?;
                k.face_with_net(&verts, &geoms, Some(net));
            }
            Ok(())
        };

        let _ = worst_eta;
        match (n_start, n_end) {
            (JunctionNode::AxisPole { v_neg, v_pos, .. }, JunctionNode::Circle { arcs, .. }) => {
                let pole = if is_pos { *v_pos } else { *v_neg };
                for arc in arcs {
                    let ring = if is_pos {
                        arc.pos_vids.as_deref()
                    } else {
                        arc.neg_vids.as_deref()
                    };
                    if let Some(r1) = ring {
                        build_arc_strip(arc.a0, arc.a1, &[], r1, pole, None)?;
                    }
                }
            }
            (JunctionNode::Circle { arcs, .. }, JunctionNode::AxisPole { v_neg, v_pos, .. }) => {
                let pole = if is_pos { *v_pos } else { *v_neg };
                for arc in arcs {
                    let ring = if is_pos {
                        arc.pos_vids.as_deref()
                    } else {
                        arc.neg_vids.as_deref()
                    };
                    if let Some(r0) = ring {
                        build_arc_strip(arc.a0, arc.a1, r0, &[], None, pole)?;
                    }
                }
            }
            (
                JunctionNode::Circle { arcs: arcs0, .. },
                JunctionNode::Circle { arcs: arcs1, .. },
            ) => {
                // If both circles have identical angular partitions, match 1-to-1 with exact conic arcs;
                // otherwise split into 2 Chebyshev-5 hemispheres interpolating endpoints between arcs0 and arcs1.
                let mut match_1to1 = arcs0.len() == arcs1.len();
                if match_1to1 {
                    for (a, b) in arcs0.iter().zip(arcs1.iter()) {
                        if (a.a0 - b.a0).abs() > TOL_REL_6 || (a.a1 - b.a1).abs() > TOL_REL_6 {
                            match_1to1 = false;
                            break;
                        }
                    }
                }
                if match_1to1 {
                    for (a, b) in arcs0.iter().zip(arcs1.iter()) {
                        let r0 = if is_pos { &a.pos_vids } else { &a.neg_vids };
                        let r1 = if is_pos { &b.pos_vids } else { &b.neg_vids };
                        if let (Some(v0), Some(v1)) = (r0, r1) {
                            build_arc_strip(a.a0, a.a1, v0, v1, None, None)?;
                        }
                    }
                } else {
                    let vid_at = |arc: &CircleArc, idx: usize| -> Option<usize> {
                        if is_pos {
                            arc.pos_vids.as_ref().map(|v| v[idx])
                        } else {
                            arc.neg_vids.as_ref().map(|v| v[idx])
                        }
                    };
                    let n0 = arcs0.len();
                    let n1 = arcs1.len();
                    let i0_a = 0usize;
                    let i0_b = n0 / 2;
                    let ang_dist = |a: f64, b: f64| -> f64 {
                        let d = norm_angle_0_tau(a - b);
                        d.min(std::f64::consts::TAU - d)
                    };
                    let closest_idx = |arcs: &[CircleArc], target: f64| -> usize {
                        (0..arcs.len())
                            .min_by(|&i, &j| {
                                ang_dist(arcs[i].a0, target)
                                    .total_cmp(&ang_dist(arcs[j].a0, target))
                            })
                            .unwrap_or(0)
                    };
                    let i1_a = closest_idx(arcs1, arcs0[i0_a].a0);
                    let mut i1_b = closest_idx(arcs1, arcs0[i0_b].a0);
                    if i1_b == i1_a {
                        i1_b = (i1_a + n1 / 2) % n1;
                    }
                    let collect_span =
                        |arcs: &[CircleArc], s_idx: usize, e_idx: usize| -> Vec<(usize, f64)> {
                            let m = arcs.len();
                            let count = if e_idx > s_idx {
                                e_idx - s_idx
                            } else {
                                m - s_idx + e_idx
                            };
                            let mut tot_ang = 0.0_f64;
                            for step in 0..count {
                                let arc = &arcs[(s_idx + step) % m];
                                tot_ang += arc.a1 - arc.a0;
                            }
                            let mut out = Vec::new();
                            let mut acc = 0.0_f64;
                            for step in 0..count {
                                let arc = &arcs[(s_idx + step) % m];
                                let da = arc.a1 - arc.a0;
                                if step == 0 {
                                    if let Some(v) = vid_at(arc, 0) {
                                        out.push((v, 0.0));
                                    }
                                }
                                for q in 1..=qs_circ {
                                    if let Some(v) = vid_at(arc, q) {
                                        let frac =
                                            (acc + da * (q as f64) / (qs_circ as f64)) / tot_ang;
                                        out.push((v, frac.clamp(0.0, 1.0)));
                                    }
                                }
                                acc += da;
                            }
                            out
                        };
                    for hemi in 0..2 {
                        let (s0, e0, s1, e1_i) = if hemi == 0 {
                            (i0_a, i0_b, i1_a, i1_b)
                        } else {
                            (i0_b, i0_a, i1_b, i1_a)
                        };
                        let ring0 = collect_span(arcs0, s0, e0);
                        let ring1 = collect_span(arcs1, s1, e1_i);
                        let a0_s = arcs0[s0].a0;
                        let a0_e = a0_s + {
                            let c = if e0 > s0 { e0 - s0 } else { n0 - s0 + e0 };
                            (0..c)
                                .map(|st| arcs0[(s0 + st) % n0].a1 - arcs0[(s0 + st) % n0].a0)
                                .sum::<f64>()
                        };
                        let a1_s = unwrap_angle(arcs1[s1].a0, a0_s);
                        let a1_e = a1_s + {
                            let c = if e1_i > s1 { e1_i - s1 } else { n1 - s1 + e1_i };
                            (0..c)
                                .map(|st| arcs1[(s1 + st) % n1].a1 - arcs1[(s1 + st) % n1].a0)
                                .sum::<f64>()
                        };
                        let seam_mid_start = ring0.first().map(|x| x.0).unwrap_or(0);
                        let seam_mid_end = ring0.last().map(|x| x.0).unwrap_or(0);
                        let _ = (seam_mid_start, seam_mid_end);
                        let eval_hemi = |u: f64, w: f64| -> P3 {
                            let t = band.t_a + u * (band.t_b - band.t_a);
                            let (r, z, _, _) = band.seg.eval_rz_n(t, wind);
                            let as_u = a0_s + u * (a1_s - a0_s);
                            let ae_u = a0_e + u * (a1_e - a0_e);
                            let ww = if flip_v { 1.0 - w } else { w };
                            let ang = as_u + ww * (ae_u - as_u);
                            xform_at(ctx.tool_pt(r, z, ang), th)
                        };
                        let (ku_h, kv_h, pts_h, wts_h, eta_h) =
                            fit_cheb5_multispan_surface(eval_hemi, 2, 6);
                        *worst_eta = worst_eta.max(eta_h);
                        let mut verts = Vec::new();
                        let mut geoms = Vec::new();
                        let mut luv = Vec::new();
                        if !flip_v {
                            for &(v, f) in &ring0 {
                                verts.push(v);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([0.0, f]);
                            }
                            for &(v, f) in ring1.iter().rev() {
                                verts.push(v);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([1.0, f]);
                            }
                        } else {
                            for &(v, f) in ring0.iter().rev() {
                                verts.push(v);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([0.0, 1.0 - f]);
                            }
                            for &(v, f) in &ring1 {
                                verts.push(v);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([1.0, 1.0 - f]);
                            }
                        }
                        let net = RationalNet::from_parts(5, 5, ku_h, kv_h, pts_h, wts_h, luv)
                            .ok_or_else(|| {
                                refuse(RefusalKind::Conditioning, "revolved full hemi")
                            })?;
                        k.face_with_net(&verts, &geoms, Some(net));
                    }
                }
            }
            (JunctionNode::AxisPole { .. }, JunctionNode::AxisPole { .. }) => {}
        }
        Ok(())
    };

    // Helper: collect ordered circle vertices on a `JunctionNode::Circle` matching `sign_filter`
    // (`-1.0` for Phi <= 0, `+1.0` for Phi >= 0), starting at `a_start` and spanning `span_ang`.
    let collect_circle_verts =
        |node: &JunctionNode, a_start: f64, span_ang: f64, is_pos: bool| -> Vec<(usize, f64)> {
            let JunctionNode::Circle { arcs, .. } = node else {
                return Vec::new();
            };
            if span_ang.abs() <= TOL_REL_7 {
                return Vec::new();
            }
            let a_s_norm = norm_angle_0_tau(a_start);
            let n_arcs = arcs.len();
            let start_idx = (0..n_arcs)
                .min_by(|&i, &j| {
                    let di = norm_angle_0_tau(arcs[i].a0 - a_s_norm)
                        .min(std::f64::consts::TAU - norm_angle_0_tau(arcs[i].a0 - a_s_norm));
                    let dj = norm_angle_0_tau(arcs[j].a0 - a_s_norm)
                        .min(std::f64::consts::TAU - norm_angle_0_tau(arcs[j].a0 - a_s_norm));
                    di.total_cmp(&dj)
                })
                .unwrap_or(0);
            let mut out: Vec<(usize, f64)> = Vec::new();
            let mut acc_ang = 0.0_f64;
            for step in 0..n_arcs {
                let idx = (start_idx + step) % n_arcs;
                let arc = &arcs[idx];
                let vids = if is_pos { &arc.pos_vids } else { &arc.neg_vids };
                let Some(v_slice) = vids.as_deref() else {
                    break;
                };
                let da = arc.a1 - arc.a0;
                if step == 0 {
                    for q in 0..=qs_circ {
                        let frac = (acc_ang + da * (q as f64) / (qs_circ as f64)) / span_ang;
                        out.push((v_slice[q], frac.clamp(0.0, 1.0)));
                    }
                } else {
                    for q in 1..=qs_circ {
                        let frac = (acc_ang + da * (q as f64) / (qs_circ as f64)) / span_ang;
                        out.push((v_slice[q], frac.clamp(0.0, 1.0)));
                    }
                }
                acc_ang += da;
                if acc_ang >= span_ang - TOL_REL_6 {
                    break;
                }
            }
            out
        };

    // Emit every band!
    for (bi, band) in bands.iter().enumerate() {
        let n_start = &nodes[bi];
        let n_end = &nodes[(bi + 1) % n_nodes];
        match band.kind {
            BandKind::FullNeg => {
                emit_full_band(&mut k, band, n_start, n_end, false, &mut worst_eta)?
            }
            BandKind::FullPos => {
                emit_full_band(&mut k, band, n_start, n_end, true, &mut worst_eta)?
            }
            BandKind::Split => {
                // Sample smoothed continuous `base(s), delta(s)` across `t in [t_a, t_b]`.
                let nu_samp = 64usize;
                let mut bases = Vec::with_capacity(nu_samp + 1);
                let mut deltas = Vec::with_capacity(nu_samp + 1);
                for i in 0..=nu_samp {
                    let t = band.t_a + (band.t_b - band.t_a) * (i as f64) / (nu_samp as f64);
                    let (b, d) = ctx.base_delta_for_seg(&band.seg, t).ok_or_else(|| {
                        refuse(
                            RefusalKind::ProfileCollapse,
                            "split band missing grazing root",
                        )
                    })?;
                    let b_unwrapped = if let Some(&prev) = bases.last() {
                        unwrap_angle(b, prev)
                    } else {
                        b
                    };
                    bases.push(b_unwrapped);
                    deltas.push(d);
                }
                let eval_bd = |u: f64| -> (f64, f64, f64, f64, f64, f64) {
                    let u = u.clamp(0.0, 1.0);
                    let pos = u * (nu_samp as f64);
                    let idx = (pos.floor() as usize).min(nu_samp - 1);
                    let f = pos - (idx as f64);
                    let b_hint = bases[idx] + f * (bases[idx + 1] - bases[idx]);
                    let t = band.t_a + u * (band.t_b - band.t_a);
                    let (r, z, nr, nz) = band.seg.eval_rz_n(t, wind);
                    let (b, d) = ctx
                        .base_delta_for_seg(&band.seg, t)
                        .unwrap_or((b_hint, deltas[idx]));
                    (r, z, nr, nz, unwrap_angle(b, b_hint), d)
                };

                // Build Envelope curves `a_p(u)` and `a_m(u)` with fixed cubic spans `n_spans_u`.
                let n_spans_u = 6usize;
                let eval_p_raw = |u: f64| -> P3 {
                    let (r, z, _, _, b, d) = eval_bd(u);
                    ctx.tool_pt(r, z, b + d)
                };
                let eval_m_raw = |u: f64| -> P3 {
                    let (r, z, _, _, b, d) = eval_bd(u);
                    ctx.tool_pt(r, z, b - d)
                };
                let (_, _, nr_m, nz_m, b_m, d_m) = eval_bd(0.5);
                let dp_u = sub(eval_p_raw(0.51), eval_p_raw(0.49));
                let rev_p = dot(
                    cross(dp_u, ctx.vel(eval_p_raw(0.5))),
                    ctx.tool_norm(nr_m, nz_m, b_m + d_m),
                ) < 0.0;
                let dm_u = sub(eval_m_raw(0.51), eval_m_raw(0.49));
                let rev_m = dot(
                    cross(dm_u, ctx.vel(eval_m_raw(0.5))),
                    ctx.tool_norm(nr_m, nz_m, b_m - d_m),
                ) < 0.0;

                let (cp, eta_p) = CurvePatch1D::fit_cubic_fixed_spans(
                    |u| eval_p_raw(if rev_p { 1.0 - u } else { u }),
                    0.0,
                    1.0,
                    n_spans_u,
                );
                let (cm, eta_m) = CurvePatch1D::fit_cubic_fixed_spans(
                    |u| eval_m_raw(if rev_m { 1.0 - u } else { u }),
                    0.0,
                    1.0,
                    n_spans_u,
                );
                worst_eta = worst_eta.max(eta_p).max(eta_m);

                // Endpoint vertex helper along seam angle at node_start / node_end.
                fn endpoint_col(node: &JunctionNode, target_ang: f64) -> Option<&[usize]> {
                    match node {
                        JunctionNode::AxisPole { th_vids, .. } => th_vids.as_deref(),
                        JunctionNode::Circle {
                            arcs, seam_cols, ..
                        } => {
                            let tn = norm_angle_0_tau(target_ang);
                            seam_cols
                                .iter()
                                .min_by(|(ia, _), (ib, _)| {
                                    let da = norm_angle_0_tau(arcs[**ia].a0 - tn).min(
                                        std::f64::consts::TAU
                                            - norm_angle_0_tau(arcs[**ia].a0 - tn),
                                    );
                                    let db = norm_angle_0_tau(arcs[**ib].a0 - tn).min(
                                        std::f64::consts::TAU
                                            - norm_angle_0_tau(arcs[**ib].a0 - tn),
                                    );
                                    da.total_cmp(&db)
                                })
                                .map(|(_, v)| v.as_slice())
                        }
                    }
                }
                let (r_a, _, _, _, b_a, d_a) = eval_bd(0.0);
                let (r_b, _, _, _, b_b, d_b) = eval_bd(1.0);
                let _ = (r_a, r_b);

                let mut build_strip_rings =
                    |curve: &CurvePatch1D,
                     ang_u0: f64,
                     ang_u1: f64|
                     -> (Vec<Vec<usize>>, Vec<usize>, Vec<usize>) {
                        let mut rings = vec![Vec::with_capacity(n_spans_u + 1); total_st + 1];
                        let col0 = endpoint_col(n_start, ang_u0);
                        let col1 = endpoint_col(n_end, ang_u1);
                        for s in 0..=n_spans_u {
                            if s == 0 {
                                if let Some(c0) = col0 {
                                    for st in 0..=total_st {
                                        rings[st].push(c0[st]);
                                    }
                                    continue;
                                }
                            }
                            if s == n_spans_u {
                                if let Some(c1) = col1 {
                                    for st in 0..=total_st {
                                        rings[st].push(c1[st]);
                                    }
                                    continue;
                                }
                            }
                            let p0 = curve.eval_at_sample(s);
                            for st in 0..=total_st {
                                rings[st].push(k.vertex(xform_at(p0, th_of(st))));
                            }
                        }
                        let v_zero = rings[0].clone();
                        let v_turn = rings[total_st].clone();
                        (rings, v_zero, v_turn)
                    };

                let (p_u0, p_u1) = if rev_p {
                    (b_b + d_b, b_a + d_a)
                } else {
                    (b_a + d_a, b_b + d_b)
                };
                let (m_u0, m_u1) = if rev_m {
                    (b_b - d_b, b_a - d_a)
                } else {
                    (b_a - d_a, b_b - d_b)
                };
                let (rings_p, vp_0, vp_turn) = build_strip_rings(&cp, p_u0, p_u1);
                let (rings_m, vm_0, vm_turn) = build_strip_rings(&cm, m_u0, m_u1);
                for b_chunk in 0..n_bands {
                    let s0 = b_chunk * sub_spans;
                    let s1 = (b_chunk + 1) * sub_spans;
                    let th_a = (b_chunk as f64) * band_dth;
                    let th_b = if b_chunk + 1 == n_bands {
                        turn_rad
                    } else {
                        ((b_chunk + 1) as f64) * band_dth
                    };
                    emit_rot_or_screw_curve_strips(
                        &mut k,
                        &cp,
                        &rings_p,
                        s0,
                        s1,
                        0,
                        n_spans_u + 1,
                        m_origin,
                        ma,
                        lead,
                        th_a,
                        th_b,
                        is_helical,
                        "revolved grazing p",
                    )?;
                    emit_rot_or_screw_curve_strips(
                        &mut k,
                        &cm,
                        &rings_m,
                        s0,
                        s1,
                        0,
                        n_spans_u + 1,
                        m_origin,
                        ma,
                        lead,
                        th_a,
                        th_b,
                        is_helical,
                        "revolved grazing m",
                    )?;
                }

                // Emit Split_ingress (Phi <= 0 at th=0) and Split_egress (Phi >= 0 at th=turn)!
                let emit_split_cap = |k: &mut AuthoredK,
                                      is_pos: bool,
                                      worst_eta: &mut f64|
                 -> Result<(), Cause> {
                    let th = if is_pos { turn_rad } else { 0.0 };
                    let (a_start_0, span_0) = if is_pos {
                        (b_a - d_a, 2.0 * d_a)
                    } else {
                        (b_a + d_a, 2.0 * (std::f64::consts::PI - d_a))
                    };
                    let (a_start_1, span_1) = if is_pos {
                        (b_b - d_b, 2.0 * d_b)
                    } else {
                        (b_b + d_b, 2.0 * (std::f64::consts::PI - d_b))
                    };
                    let max_span = span_0.max(span_1);
                    if max_span <= TOL_REL_7 {
                        return Ok(());
                    }
                    let pole_u0 = match n_start {
                        JunctionNode::AxisPole { .. } => true,
                        JunctionNode::Circle { .. } => span_0 <= TOL_REL_7,
                    };
                    let pole_u1 = match n_end {
                        JunctionNode::AxisPole { .. } => true,
                        JunctionNode::Circle { .. } => span_1 <= TOL_REL_7,
                    };
                    if pole_u0 && pole_u1 {
                        return Ok(());
                    }
                    let nv = ((max_span / max_circ_arc).ceil() as usize).max(2);
                    let eval_cap_raw = |u: f64, w: f64| -> P3 {
                        let (r, z, _, _, b, d) = eval_bd(u);
                        let (a0, sp) = if is_pos {
                            (b - d, 2.0 * d)
                        } else {
                            (b + d, 2.0 * (std::f64::consts::PI - d))
                        };
                        xform_at(ctx.tool_pt(r, z, a0 + w * sp), th)
                    };
                    let p_c = eval_cap_raw(0.5, 0.5);
                    let du_v = sub(eval_cap_raw(0.51, 0.5), eval_cap_raw(0.49, 0.5));
                    let dv_v = sub(eval_cap_raw(0.5, 0.51), eval_cap_raw(0.5, 0.49));
                    let (a_m_0, sp_m) = if is_pos {
                        (b_m - d_m, 2.0 * d_m)
                    } else {
                        (b_m + d_m, 2.0 * (std::f64::consts::PI - d_m))
                    };
                    let n_exp = rotate_dir(ctx.tool_norm(nr_m, nz_m, a_m_0 + 0.5 * sp_m), ma, th);
                    let _ = p_c;
                    let flip_w = dot(cross(du_v, dv_v), n_exp) < 0.0;
                    let (ku_c, kv_c, pts_c, wts_c, eta_c) = fit_cheb5_multispan_surface(
                        |u, v| eval_cap_raw(u, if flip_w { 1.0 - v } else { v }),
                        n_spans_u,
                        nv,
                    );
                    *worst_eta = worst_eta.max(eta_c);

                    let c0 = collect_circle_verts(n_start, a_start_0, span_0, is_pos);
                    let c1 = collect_circle_verts(n_end, a_start_1, span_1, is_pos);

                    // Boundary vertex lists along v=0 (`a_start`), v=1 (`a_end`), u=0 (`c0`), u=1 (`c1`).
                    // `a_start` = `b - d` if `is_pos` else `b + d`.
                    let (v_at_0, v_at_1) = if is_pos {
                        let vs = if rev_m {
                            vm_turn.iter().copied().rev().collect::<Vec<_>>()
                        } else {
                            vm_turn.clone()
                        };
                        let ve = if rev_p {
                            vp_turn.iter().copied().rev().collect::<Vec<_>>()
                        } else {
                            vp_turn.clone()
                        };
                        (vs, ve)
                    } else {
                        let vs = if rev_p {
                            vp_0.iter().copied().rev().collect::<Vec<_>>()
                        } else {
                            vp_0.clone()
                        };
                        let ve = if rev_m {
                            vm_0.iter().copied().rev().collect::<Vec<_>>()
                        } else {
                            vm_0.clone()
                        };
                        (vs, ve)
                    };

                    // Assemble loop `(verts, geoms, luv)` cleanly without duplicate pole vertices!
                    let mut verts = Vec::new();
                    let mut geoms = Vec::new();
                    let mut luv = Vec::new();
                    let map_v = |w: f64| if flip_w { 1.0 - w } else { w };

                    if !flip_w {
                        if pole_u0 {
                            verts.push(v_at_0[0]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([0.0, 1.0]);
                            for s in 1..n_spans_u {
                                verts.push(v_at_0[s]);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([(s as f64) / (n_spans_u as f64), 0.0]);
                            }
                            for &(vid, w) in c1.iter().take(c1.len().saturating_sub(1)) {
                                verts.push(vid);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([1.0, map_v(w)]);
                            }
                            for s in (1..=n_spans_u).rev() {
                                verts.push(v_at_1[s]);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([(s as f64) / (n_spans_u as f64), 1.0]);
                            }
                        } else if pole_u1 {
                            for s in 0..n_spans_u {
                                verts.push(v_at_0[s]);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([(s as f64) / (n_spans_u as f64), 0.0]);
                            }
                            verts.push(v_at_0[n_spans_u]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([1.0, 0.0]);
                            for s in (1..n_spans_u).rev() {
                                verts.push(v_at_1[s]);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([(s as f64) / (n_spans_u as f64), 1.0]);
                            }
                            for &(vid, w) in c0.iter().rev().take(c0.len().saturating_sub(1)) {
                                verts.push(vid);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([0.0, map_v(w)]);
                            }
                        } else {
                            for s in 0..n_spans_u {
                                verts.push(v_at_0[s]);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([(s as f64) / (n_spans_u as f64), 0.0]);
                            }
                            for &(vid, w) in c1.iter().take(c1.len().saturating_sub(1)) {
                                verts.push(vid);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([1.0, map_v(w)]);
                            }
                            for s in (1..=n_spans_u).rev() {
                                verts.push(v_at_1[s]);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([(s as f64) / (n_spans_u as f64), 1.0]);
                            }
                            for &(vid, w) in c0.iter().rev().take(c0.len().saturating_sub(1)) {
                                verts.push(vid);
                                geoms.push(EdgeGeom::Spline);
                                luv.push([0.0, map_v(w)]);
                            }
                        }
                    } else if pole_u0 {
                        verts.push(v_at_0[0]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([0.0, 0.0]);
                        for s in 1..n_spans_u {
                            verts.push(v_at_0[s]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([(s as f64) / (n_spans_u as f64), 1.0]);
                        }
                        for &(vid, w) in c1.iter().take(c1.len().saturating_sub(1)) {
                            verts.push(vid);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([1.0, map_v(w)]);
                        }
                        for s in (1..=n_spans_u).rev() {
                            verts.push(v_at_1[s]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([(s as f64) / (n_spans_u as f64), 0.0]);
                        }
                    } else if pole_u1 {
                        for &(vid, w) in c0.iter().rev().take(c0.len().saturating_sub(1)) {
                            verts.push(vid);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([0.0, map_v(w)]);
                        }
                        for s in 0..n_spans_u {
                            verts.push(v_at_0[s]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([(s as f64) / (n_spans_u as f64), 1.0]);
                        }
                        verts.push(v_at_0[n_spans_u]);
                        geoms.push(EdgeGeom::Spline);
                        luv.push([1.0, 1.0]);
                        for s in (1..n_spans_u).rev() {
                            verts.push(v_at_1[s]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([(s as f64) / (n_spans_u as f64), 0.0]);
                        }
                    } else {
                        for &(vid, w) in c0.iter().rev().take(c0.len().saturating_sub(1)) {
                            verts.push(vid);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([0.0, map_v(w)]);
                        }
                        for s in 0..n_spans_u {
                            verts.push(v_at_0[s]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([(s as f64) / (n_spans_u as f64), 1.0]);
                        }
                        for &(vid, w) in c1.iter().take(c1.len().saturating_sub(1)) {
                            verts.push(vid);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([1.0, map_v(w)]);
                        }
                        for s in (1..=n_spans_u).rev() {
                            verts.push(v_at_1[s]);
                            geoms.push(EdgeGeom::Spline);
                            luv.push([(s as f64) / (n_spans_u as f64), 0.0]);
                        }
                    }

                    if pole_u0 || pole_u1 {
                        let pole_at = if pole_u0 {
                            0usize
                        } else if flip_w {
                            c0.len().saturating_sub(1) + n_spans_u
                        } else {
                            n_spans_u
                        };
                        let depart_uv = if pole_u0 {
                            [0.0, if flip_w { 1.0 } else { 0.0 }]
                        } else {
                            [1.0, if flip_w { 0.0 } else { 1.0 }]
                        };
                        let net = RationalNet::from_parts_with_pole(
                            5, 5, ku_c, kv_c, pts_c, wts_c, luv, pole_at, depart_uv,
                        )
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "revolved split pole"))?;
                        k.face_with_net(&verts, &geoms, Some(net));
                    } else {
                        let net = RationalNet::from_parts(5, 5, ku_c, kv_c, pts_c, wts_c, luv)
                            .ok_or_else(|| {
                                refuse(RefusalKind::Conditioning, "revolved split cap")
                            })?;
                        k.face_with_net(&verts, &geoms, Some(net));
                    }
                    Ok(())
                };

                emit_split_cap(&mut k, false, &mut worst_eta)?;
                emit_split_cap(&mut k, true, &mut worst_eta)?;
            }
        }
    }

    let leaf = finalize_authored_k(k)?;
    Ok((leaf, worst_eta, min_r))
}

fn try_build_pierced_cone_rot(
    tool_origin: P3,
    ta: P3,
    segs: &[MeridianSeg],
    m_origin: P3,
    ma_in: P3,
    turn_rad_in: f64,
) -> Option<Result<SolidSweepOutput, Cause>> {
    let work_segs: Vec<MeridianSeg> = segs
        .iter()
        .copied()
        .filter(|s| {
            !matches!(
                s,
                MeridianSeg::Line { r0, r1, .. }
                    if r0.abs() <= TOL_REL_12 && r1.abs() <= TOL_REL_12
            )
        })
        .collect();
    if work_segs.len() != 2
        || !(turn_rad_in.abs() > TOL_REL_6 && turn_rad_in.abs() < std::f64::consts::PI - TOL_REL_4)
    {
        return None;
    }
    let mut cone_seg: Option<(f64, f64, f64)> = None; // (z_apex, z_base, r_base)
    let mut has_base = false;
    for &seg in &work_segs {
        if let MeridianSeg::Line { r0, z0, r1, z1 } = seg {
            if (z0 - z1).abs() <= TOL_REL_11 * (1.0 + r0.max(r1)) {
                has_base = true;
            } else if r0.abs() <= TOL_REL_11 * r1 && r1 > 0.0 {
                cone_seg = Some((z0, z1, r1));
            } else if r1.abs() <= TOL_REL_11 * r0 && r0 > 0.0 {
                cone_seg = Some((z1, z0, r0));
            }
        }
    }
    let (z_apex, z_base, r_base) = cone_seg?;
    if !has_base {
        return None;
    }
    let dz_sign = if z_base >= z_apex { 1.0 } else { -1.0 };
    let h = (z_base - z_apex).abs();
    let k_slope = r_base / h;
    let w = scale(ta, dz_sign);
    let a0 = add(tool_origin, scale(ta, z_apex));

    let (ma, turn) = if turn_rad_in >= 0.0 {
        (ma_in, turn_rad_in)
    } else {
        (scale(ma_in, -1.0), -turn_rad_in)
    };
    let w_x_ma = cross(w, ma);
    let sin_tilt = norm(w_x_ma);
    if sin_tilt <= TOL_REL_5 {
        return None;
    }
    let u2 = scale(w_x_ma, 1.0 / sin_tilt);
    let u1 = cross(u2, w);
    let e_rad = cross(ma, u2); // unit vector perpendicular to ma and u2, with dot(w, e_rad) = sin_tilt > 0
    let a0_rel = sub(a0, m_origin);
    if dot(a0_rel, u2).abs() > TOL_REL_6 * h {
        return None;
    }
    let a_par = dot(cross(a0_rel, ma), w_x_ma) / (sin_tilt * sin_tilt);
    let m_int = sub(a0, scale(w, a_par));

    // Exact piercing points along al = 0 and al = pi (`dot(P0 - m_int, e_rad) = 0`)
    let w_x = dot(w, e_rad);
    let u1_x = dot(u1, e_rad);
    let den_0 = w_x + k_slope * u1_x;
    let den_pi = w_x - k_slope * u1_x;
    if den_0.abs() <= TOL_REL_9 || den_pi.abs() <= TOL_REL_9 {
        return None;
    }
    let s_pierce_0 = -a_par * w_x / den_0;
    let s_pierce_pi = -a_par * w_x / den_pi;
    if !(s_pierce_0 > 0.01 * h
        && s_pierce_0 < 0.99 * h
        && s_pierce_pi > 0.01 * h
        && s_pierce_pi < 0.99 * h)
    {
        return None;
    }

    let cone_pt0 = |s: f64, al: f64| -> P3 {
        let dir = add(scale(u1, al.cos()), scale(u2, al.sin()));
        add(a0, add(scale(w, s), scale(dir, k_slope * s)))
    };
    let cone_n0 = |al: f64| -> P3 {
        let dir = add(scale(u1, al.cos()), scale(u2, al.sin()));
        unit(sub(dir, scale(w, k_slope))).unwrap_or(w)
    };
    let inv_cone_n = 1.0 / (1.0 + k_slope * k_slope).sqrt();
    let cone_sdf0 = |x_pt: P3| -> f64 {
        let d = sub(x_pt, a0);
        let s_loc = dot(d, w);
        let rho = norm(sub(d, scale(w, s_loc)));
        (-s_loc)
            .max(s_loc - h)
            .max((rho - k_slope * s_loc) * inv_cone_n)
    };
    let pt_to_k0_sa = |x_pt: P3| -> (f64, f64) {
        let d = sub(x_pt, a0);
        let s = dot(d, w);
        let rv = sub(d, scale(w, s));
        (s, dot(rv, u2).atan2(dot(rv, u1)))
    };
    let bisect = |f: &dyn Fn(f64) -> f64, mut lo: f64, mut hi: f64| -> Option<f64> {
        let mut flo = f(lo);
        let fhi = f(hi);
        if flo.abs() <= TOL_REL_14 * h {
            return Some(lo);
        }
        if fhi.abs() <= TOL_REL_14 * h {
            return Some(hi);
        }
        if flo * fhi > 0.0 {
            return None;
        }
        for _ in 0..56 {
            let mid = 0.5 * (lo + hi);
            let fmid = f(mid);
            if flo * fmid <= 0.0 {
                hi = mid;
            } else {
                lo = mid;
                flo = fmid;
            }
        }
        Some(0.5 * (lo + hi))
    };
    let scan_first_root =
        |f: &dyn Fn(f64) -> f64, s_lo: f64, s_hi: f64, n_scan: usize| -> Option<f64> {
            let mut prev_s = s_lo;
            let mut prev_f = f(prev_s);
            for i in 1..=n_scan {
                let cur_s = s_lo + (s_hi - s_lo) * (i as f64) / (n_scan as f64);
                let cur_f = f(cur_s);
                if prev_f * cur_f <= 0.0 {
                    return bisect(f, prev_s, cur_s);
                }
                prev_s = cur_s;
                prev_f = cur_f;
            }
            None
        };

    // Critical parameter values along Env0 and EnvPi
    // Offset bounds by `s_eps` so `scan_first_root` does not trap on `s_pierce_*` itself.
    let s_eps = TOL_REL_4 * h;
    let s_0_hi = (s_pierce_0 - s_eps).max(0.0);
    let s_0_split = scan_first_root(
        &|s| cone_sdf0(rotate_point(cone_pt0(s, 0.0), m_int, ma, turn)),
        0.0,
        s_0_hi,
        128,
    )?;
    let s_0_end = scan_first_root(
        &|s| cone_sdf0(rotate_point(cone_pt0(s, 0.0), m_int, ma, 0.5 * turn)),
        s_0_split,
        s_0_hi.max(s_0_split),
        128,
    )?;
    let s_pi_lo = (s_pierce_pi + s_eps).min(h);
    let s_pi_start = scan_first_root(
        &|s| {
            cone_sdf0(rotate_point(
                cone_pt0(s, std::f64::consts::PI),
                m_int,
                ma,
                0.5 * turn,
            ))
        },
        s_pi_lo,
        h,
        128,
    )?;
    let s_pi_full = scan_first_root(
        &|s| {
            cone_sdf0(rotate_point(
                cone_pt0(s, std::f64::consts::PI),
                m_int,
                ma,
                turn,
            ))
        },
        s_pi_start,
        h,
        128,
    )?;
    if !(s_0_split > TOL_REL_5 * h
        && s_0_end > s_0_split
        && s_pierce_0 > s_0_end
        && s_pi_start > s_pierce_pi
        && s_pi_full > s_pi_start
        && h > s_pi_full)
    {
        return None;
    }

    let (s_k0_t0b, al_k0_t0b) =
        pt_to_k0_sa(rotate_point(cone_pt0(s_0_split, 0.0), m_int, ma, turn));
    let (s_k0_v0, al_k0_v0) =
        pt_to_k0_sa(rotate_point(cone_pt0(s_0_end, 0.0), m_int, ma, 0.5 * turn));
    let (s_k0_vpi, mut al_k0_vpi) = pt_to_k0_sa(rotate_point(
        cone_pt0(s_pi_start, std::f64::consts::PI),
        m_int,
        ma,
        0.5 * turn,
    ));
    if al_k0_vpi > 0.0 {
        al_k0_vpi -= std::f64::consts::TAU;
    }
    let (s_k0_tpib, mut al_k0_tpib) = pt_to_k0_sa(rotate_point(
        cone_pt0(s_pi_full, std::f64::consts::PI),
        m_int,
        ma,
        turn,
    ));
    if al_k0_tpib > 0.0 {
        al_k0_tpib -= std::f64::consts::TAU;
    }
    if !(al_k0_v0 > TOL_REL_4
        && al_k0_t0b > al_k0_v0
        && al_k0_t0b < std::f64::consts::PI - TOL_REL_4
        && al_k0_vpi > -std::f64::consts::PI
        && al_k0_tpib > al_k0_vpi
        && al_k0_tpib < -TOL_REL_4)
    {
        return None;
    }

    // Bisector curve s_bis(al) where n_bis . (P0(s, al) - m_int) = 0
    let sin_h = (0.5 * turn).sin();
    let cos_h = (0.5 * turn).cos();
    let s_bis_of_al = |al: f64| -> f64 {
        let num = -a_par * w_x * sin_h;
        let den = w_x * sin_h + k_slope * (sin_h * u1_x * al.cos() + cos_h * al.sin());
        num / den
    };
    let th_env_k0 = |s_e: f64, al_e: f64, s_lo: f64, s_hi: f64| -> f64 {
        if s_e <= s_lo + TOL_REL_12 * h {
            return if al_e.abs() < 1.0 { turn } else { 0.5 * turn };
        }
        if s_e >= s_hi - TOL_REL_12 * h {
            return if al_e.abs() < 1.0 { 0.5 * turn } else { turn };
        }
        let p0 = cone_pt0(s_e, al_e);
        bisect(
            &|th| cone_sdf0(rotate_point(p0, m_int, ma, th)),
            0.5 * turn,
            turn,
        )
        .unwrap_or(0.75 * turn)
    };
    let curve1_sa = |t: f64| -> (f64, f64) {
        if t <= 0.0 {
            return (s_k0_v0, al_k0_v0);
        }
        if t >= 1.0 {
            return (s_k0_t0b, al_k0_t0b);
        }
        let s_e = s_0_end - t * (s_0_end - s_0_split);
        let th = th_env_k0(s_e, 0.0, s_0_split, s_0_end);
        let (sk, mut ak) = pt_to_k0_sa(rotate_point(cone_pt0(s_e, 0.0), m_int, ma, th));
        if ak < 0.0 {
            ak += std::f64::consts::TAU;
        }
        (sk, ak)
    };
    let curve2_sa = |t: f64| -> (f64, f64) {
        if t <= 0.0 {
            return (s_k0_vpi, al_k0_vpi);
        }
        if t >= 1.0 {
            return (s_k0_tpib, al_k0_tpib);
        }
        let s_e = s_pi_start + t * (s_pi_full - s_pi_start);
        let th = th_env_k0(s_e, std::f64::consts::PI, s_pi_start, s_pi_full);
        let (sk, mut ak) = pt_to_k0_sa(rotate_point(
            cone_pt0(s_e, std::f64::consts::PI),
            m_int,
            ma,
            th,
        ));
        if ak > 0.0 {
            ak -= std::f64::consts::TAU;
        }
        (sk, ak)
    };
    let curve_k0_k150_lo_sa = |t: f64| -> (f64, f64) {
        if t <= 0.0 {
            return (s_k0_tpib, al_k0_tpib);
        }
        if t >= 1.0 {
            return (s_0_split, 0.0);
        }
        let al = al_k0_tpib * (1.0 - t);
        let sk = scan_first_root(
            &|s| cone_sdf0(rotate_point(cone_pt0(s, al), m_int, ma, -turn)),
            0.0,
            s_pierce_pi,
            48,
        )
        .unwrap_or(s_0_split);
        (sk, al)
    };
    let curve_k0_k150_hi_sa = |t: f64| -> (f64, f64) {
        if t <= 0.0 {
            return (s_k0_t0b, al_k0_t0b);
        }
        if t >= 1.0 {
            return (s_pi_full, std::f64::consts::PI);
        }
        let (sk_lo, al_lo) = curve_k0_k150_lo_sa(1.0 - t);
        let (sk_hi, ak_raw) = pt_to_k0_sa(rotate_point(cone_pt0(sk_lo, al_lo), m_int, ma, -turn));
        let mut ak = -ak_raw;
        if ak < 0.0 {
            ak += std::f64::consts::TAU;
        }
        (sk_hi, ak)
    };

    // Build closed 21-face AuthoredK shell!
    let mut k = AuthoredK::default();
    let mut worst_eta = 0.0_f64;

    let v_a0 = k.vertex(cone_pt0(0.0, 0.0));
    let v_a1 = k.vertex(rotate_point(cone_pt0(0.0, 0.0), m_int, ma, turn));
    let v_pp = k.vertex(cone_pt0(s_pierce_pi, std::f64::consts::PI));
    let v_p0 = k.vertex(cone_pt0(s_pierce_0, 0.0));
    let v_v0 = k.vertex(rotate_point(cone_pt0(s_0_end, 0.0), m_int, ma, 0.5 * turn));
    let v_vpi = k.vertex(rotate_point(
        cone_pt0(s_pi_start, std::f64::consts::PI),
        m_int,
        ma,
        0.5 * turn,
    ));
    let v_t0a = k.vertex(cone_pt0(s_0_split, 0.0));
    let v_t0b = k.vertex(rotate_point(cone_pt0(s_0_split, 0.0), m_int, ma, turn));
    let v_tpia = k.vertex(cone_pt0(s_pi_full, std::f64::consts::PI));
    let v_tpib = k.vertex(rotate_point(
        cone_pt0(s_pi_full, std::f64::consts::PI),
        m_int,
        ma,
        turn,
    ));
    let v_r0a = k.vertex(cone_pt0(h, 0.0));
    let v_r0b = k.vertex(rotate_point(cone_pt0(h, 0.0), m_int, ma, turn));
    let v_rpia = k.vertex(cone_pt0(h, std::f64::consts::PI));
    let v_rpib = k.vertex(rotate_point(
        cone_pt0(h, std::f64::consts::PI),
        m_int,
        ma,
        turn,
    ));
    let v_rv0a = k.vertex(cone_pt0(h, al_k0_v0));
    let v_rv0b = k.vertex(rotate_point(cone_pt0(h, -al_k0_v0), m_int, ma, turn));
    let v_rt0ba = k.vertex(cone_pt0(h, al_k0_t0b));
    let v_rt0bb = k.vertex(rotate_point(cone_pt0(h, -al_k0_t0b), m_int, ma, turn));

    let orient_for_fn =
        |eval_uv: &dyn Fn(f64, f64) -> P3, n_out_fn: &dyn Fn(f64, f64) -> P3| -> bool {
            let p = eval_uv(0.5, 0.5);
            let pu = eval_uv(0.505, 0.5);
            let pv = eval_uv(0.5, 0.505);
            dot(cross(sub(pu, p), sub(pv, p)), n_out_fn(0.5, 0.5)) >= 0.0
        };

    // Emit K0 and K150 (mirror: s_sgn=+1 for K0, -1 for K150)
    for &(is_k150, va, v_t0_edge, v_tpi_edge, v_r0, v_rv0, v_rt0b, v_rpi, v_t0_hi, v_tpi_hi) in &[
        (
            false, v_a0, v_t0a, v_tpib, v_r0a, v_rv0a, v_rt0ba, v_rpia, v_t0b, v_tpia,
        ),
        (
            true, v_a1, v_t0b, v_tpia, v_r0b, v_rv0b, v_rt0bb, v_rpib, v_t0a, v_tpib,
        ),
    ] {
        let map_k = |s: f64, al: f64| -> P3 {
            if is_k150 {
                rotate_point(cone_pt0(s, -al), m_int, ma, turn)
            } else {
                cone_pt0(s, al)
            }
        };
        let n_k = |al: f64| -> P3 {
            if is_k150 {
                rotate_dir(cone_n0(-al), ma, turn)
            } else {
                cone_n0(al)
            }
        };

        // K_lo1 (pole at va): b- bisector (al in [-pi, al_k0_vpi])
        let ev_lo1 = |u: f64, v: f64| -> P3 {
            let al = -std::f64::consts::PI + v * (al_k0_vpi + std::f64::consts::PI);
            map_k(u * s_bis_of_al(al), al)
        };
        let o_lo1 = orient_for_fn(&ev_lo1, &|_, v| {
            n_k(-std::f64::consts::PI + v * (al_k0_vpi + std::f64::consts::PI))
        });
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[va, v_pp, v_vpi],
            ev_lo1,
            o_lo1,
            2,
            4,
            &mut worst_eta,
            "pierced cone k_lo1",
        ) {
            return Some(Err(e));
        }
        // K_lo2 (pole at va): Curve 2 (Vpi -> TpiB/TpiA)
        let ev_lo2 = |u: f64, v: f64| -> P3 {
            let (sb, ab) = curve2_sa(v);
            map_k(u * sb, ab)
        };
        let o_lo2 = orient_for_fn(&ev_lo2, &|_, v| n_k(curve2_sa(v).1));
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[va, v_vpi, v_tpi_edge],
            ev_lo2,
            o_lo2,
            2,
            6,
            &mut worst_eta,
            "pierced cone k_lo2",
        ) {
            return Some(Err(e));
        }
        // K_lo3 (pole at va): K0 cap K150 lo (TpiB/TpiA -> T0A/T0B)
        let ev_lo3 = |u: f64, v: f64| -> P3 {
            let (sb, ab) = curve_k0_k150_lo_sa(v);
            map_k(u * sb, ab)
        };
        let o_lo3 = orient_for_fn(&ev_lo3, &|_, v| n_k(curve_k0_k150_lo_sa(v).1));
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[va, v_tpi_edge, v_t0_edge],
            ev_lo3,
            o_lo3,
            2,
            8,
            &mut worst_eta,
            "pierced cone k_lo3",
        ) {
            return Some(Err(e));
        }

        // K_hi1: al in [0, al_k0_v0], s in [s_bis(al), h]
        let ev_hi1 = |u: f64, v: f64| -> P3 {
            let al = u * al_k0_v0;
            let s0 = s_bis_of_al(al);
            map_k(s0 + v * (h - s0), al)
        };
        let o_hi1 = orient_for_fn(&ev_hi1, &|u, _| n_k(u * al_k0_v0));
        if let Err(e) = emit_cheb5_quad_face(
            &mut k,
            &[v_p0, v_v0, v_rv0, v_r0],
            ev_hi1,
            o_hi1,
            6,
            4,
            &mut worst_eta,
            "pierced cone k_hi1",
        ) {
            return Some(Err(e));
        }
        // K_hi2: Curve 1 (V0 -> T0B/T0A), s in [s_c1(u), h]
        let ev_hi2 = |u: f64, v: f64| -> P3 {
            let (s0, al) = curve1_sa(u);
            map_k(s0 + v * (h - s0), al)
        };
        let o_hi2 = orient_for_fn(&ev_hi2, &|u, _| n_k(curve1_sa(u).1));
        if let Err(e) = emit_cheb5_quad_face(
            &mut k,
            &[v_v0, v_t0_hi, v_rt0b, v_rv0],
            ev_hi2,
            o_hi2,
            6,
            4,
            &mut worst_eta,
            "pierced cone k_hi2",
        ) {
            return Some(Err(e));
        }
        // K_hi3: K0 cap K150 hi (T0B/T0A -> TpiA/TpiB), s in [s_ck(u), h]
        let ev_hi3 = |u: f64, v: f64| -> P3 {
            let (s0, al) = curve_k0_k150_hi_sa(u);
            map_k(s0 + v * (h - s0), al)
        };
        let o_hi3 = orient_for_fn(&ev_hi3, &|u, _| n_k(curve_k0_k150_hi_sa(u).1));
        if let Err(e) = emit_cheb5_quad_face(
            &mut k,
            &[v_t0_hi, v_tpi_hi, v_rpi, v_rt0b],
            ev_hi3,
            o_hi3,
            6,
            4,
            &mut worst_eta,
            "pierced cone k_hi3",
        ) {
            return Some(Err(e));
        }
    }

    let n_th_spans = ((turn / (15.0 * std::f64::consts::PI / 180.0)).ceil() as usize).clamp(4, 16);

    // Env0_lo1: s in [0, s_0_split], th in [0, turn]
    {
        let ev = |u: f64, v: f64| rotate_point(cone_pt0(u * s_0_split, 0.0), m_int, ma, v * turn);
        let on = |_, v: f64| rotate_dir(cone_n0(0.0), ma, v * turn);
        let ori = orient_for_fn(&ev, &on);
        if let Err(e) = emit_cheb5_quad_face(
            &mut k,
            &[v_a0, v_t0a, v_t0b, v_a1],
            ev,
            ori,
            2,
            n_th_spans,
            &mut worst_eta,
            "pierced cone env0_lo1",
        ) {
            return Some(Err(e));
        }
    }
    // Env0_lo2 (pole at V0, u=0 is V0, u=1 is s=s_0_split):
    {
        let ev = |u: f64, v: f64| -> P3 {
            let s = s_0_end - u * (s_0_end - s_0_split);
            let th_hi = th_env_k0(s, 0.0, s_0_split, s_0_end);
            let th_lo = turn - th_hi;
            let th = th_lo + v * (th_hi - th_lo);
            rotate_point(cone_pt0(s, 0.0), m_int, ma, th)
        };
        let on = |u: f64, v: f64| -> P3 {
            let s = s_0_end - u * (s_0_end - s_0_split);
            let th_hi = th_env_k0(s, 0.0, s_0_split, s_0_end);
            let th_lo = turn - th_hi;
            let th = th_lo + v * (th_hi - th_lo);
            rotate_dir(cone_n0(0.0), ma, th)
        };
        let ori = orient_for_fn(&ev, &on);
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[v_v0, v_t0a, v_t0b],
            ev,
            ori,
            6,
            n_th_spans,
            &mut worst_eta,
            "pierced cone env0_lo2",
        ) {
            return Some(Err(e));
        }
    }
    // Env0_hi (pole at P_pierce_0): s in [s_pierce_0, h], th in [0, turn]
    {
        let ev = |u: f64, v: f64| {
            rotate_point(
                cone_pt0(s_pierce_0 + u * (h - s_pierce_0), 0.0),
                m_int,
                ma,
                v * turn,
            )
        };
        let on = |_, v: f64| rotate_dir(cone_n0(0.0), ma, v * turn);
        let ori = orient_for_fn(&ev, &on);
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[v_p0, v_r0a, v_r0b],
            ev,
            ori,
            2,
            n_th_spans,
            &mut worst_eta,
            "pierced cone env0_hi",
        ) {
            return Some(Err(e));
        }
    }
    // EnvPi_lo (pole at P_pierce_pi): s from s_pierce_pi down to 0, th in [0, turn]
    {
        let ev = |u: f64, v: f64| {
            rotate_point(
                cone_pt0(s_pierce_pi * (1.0 - u), std::f64::consts::PI),
                m_int,
                ma,
                v * turn,
            )
        };
        let on = |_, v: f64| rotate_dir(cone_n0(std::f64::consts::PI), ma, v * turn);
        let ori = orient_for_fn(&ev, &on);
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[v_pp, v_a0, v_a1],
            ev,
            ori,
            2,
            n_th_spans,
            &mut worst_eta,
            "pierced cone envpi_lo",
        ) {
            return Some(Err(e));
        }
    }
    // EnvPi_hi1 (pole at Vpi): s in [s_pi_start, s_pi_full]
    {
        let ev = |u: f64, v: f64| -> P3 {
            let s = s_pi_start + u * (s_pi_full - s_pi_start);
            let th_hi = th_env_k0(s, std::f64::consts::PI, s_pi_start, s_pi_full);
            let th_lo = turn - th_hi;
            let th = th_lo + v * (th_hi - th_lo);
            rotate_point(cone_pt0(s, std::f64::consts::PI), m_int, ma, th)
        };
        let on = |u: f64, v: f64| -> P3 {
            let s = s_pi_start + u * (s_pi_full - s_pi_start);
            let th_hi = th_env_k0(s, std::f64::consts::PI, s_pi_start, s_pi_full);
            let th_lo = turn - th_hi;
            let th = th_lo + v * (th_hi - th_lo);
            rotate_dir(cone_n0(std::f64::consts::PI), ma, th)
        };
        let ori = orient_for_fn(&ev, &on);
        if let Err(e) = emit_cheb5_pole_tri_face(
            &mut k,
            &[v_vpi, v_tpia, v_tpib],
            ev,
            ori,
            6,
            n_th_spans,
            &mut worst_eta,
            "pierced cone envpi_hi1",
        ) {
            return Some(Err(e));
        }
    }
    // EnvPi_hi2: s in [s_pi_full, h], th in [0, turn]
    {
        let ev = |u: f64, v: f64| {
            rotate_point(
                cone_pt0(s_pi_full + u * (h - s_pi_full), std::f64::consts::PI),
                m_int,
                ma,
                v * turn,
            )
        };
        let on = |_, v: f64| rotate_dir(cone_n0(std::f64::consts::PI), ma, v * turn);
        let ori = orient_for_fn(&ev, &on);
        if let Err(e) = emit_cheb5_quad_face(
            &mut k,
            &[v_tpia, v_rpia, v_rpib, v_tpib],
            ev,
            ori,
            2,
            n_th_spans,
            &mut worst_eta,
            "pierced cone envpi_hi2",
        ) {
            return Some(Err(e));
        }
    }

    // Rim_1, Rim_2, Rim_3: revolved s=H circle, split in al matching K0_hi1..3!
    let e_perp_r = cross(ma, e_rad);
    for &(al_a, al_b, va0, va1, vb1, vb0, tag) in &[
        (
            0.0_f64,
            al_k0_v0,
            v_r0a,
            v_rv0a,
            v_rv0b,
            v_r0b,
            "pierced cone rim1",
        ),
        (
            al_k0_v0,
            al_k0_t0b,
            v_rv0a,
            v_rt0ba,
            v_rt0bb,
            v_rv0b,
            "pierced cone rim2",
        ),
        (
            al_k0_t0b,
            std::f64::consts::PI,
            v_rt0ba,
            v_rpia,
            v_rpib,
            v_rt0bb,
            "pierced cone rim3",
        ),
    ] {
        let eval_rim = |u: f64, v: f64| -> (P3, P3) {
            let al = al_a + u * (al_b - al_a);
            let p0 = cone_pt0(h, al);
            let d = sub(p0, m_int);
            let z_ax = dot(d, ma);
            let x_r = dot(d, e_rad);
            let y_r = dot(d, e_perp_r);
            let r_xy = x_r.hypot(y_r);
            let phi0 = y_r.atan2(x_r);
            let phi = phi0 + v * (turn - 2.0 * phi0);
            let rad_dir = add(scale(e_rad, phi.cos()), scale(e_perp_r, phi.sin()));
            let pos = add(m_int, add(scale(ma, z_ax), scale(rad_dir, r_xy)));
            let dp_dal = scale(add(scale(u1, -al.sin()), scale(u2, al.cos())), k_slope * h);
            let v0 = cross(ma, d);
            let n0_out = cross(dp_dal, v0);
            let n_w = rotate_dir(n0_out, ma, phi - phi0);
            (pos, n_w)
        };
        let ev = |u: f64, v: f64| eval_rim(u, v).0;
        let on = |u: f64, v: f64| eval_rim(u, v).1;
        let ori = orient_for_fn(&ev, &on);
        let n_al = (((al_b - al_a).abs() / (15.0 * std::f64::consts::PI / 180.0)).ceil() as usize)
            .clamp(4, 10);
        if let Err(e) = emit_cheb5_quad_face(
            &mut k,
            &[va0, va1, vb1, vb0],
            ev,
            ori,
            n_al,
            n_th_spans + 4,
            &mut worst_eta,
            tag,
        ) {
            return Some(Err(e));
        }
    }

    let leaf = match finalize_preoriented_k(k) {
        Ok(l) => l,
        Err(e) => return Some(Err(e)),
    };
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.pierced_cone_rot",
        worst_eta,
        h,
    );
    Some(Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    }))
}

pub(super) fn build_revolved_rot_or_screw(
    tool_origin: P3,
    tool_axis: P3,
    segs: &[MeridianSeg],
    m_origin: P3,
    m_axis: P3,
    lead: f64,
    turn_rad: f64,
    is_helical: bool,
) -> Result<SolidSweepOutput, Cause> {
    let ta = unit(tool_axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "tool axis"))?;
    let ma = unit(m_axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "motion axis"))?;
    if !is_helical && norm(cross(ta, ma)) <= TOL_REL_11 {
        let sign_z = if dot(ta, ma) >= 0.0 { 1.0 } else { -1.0 };
        let aligned_segs: Vec<MeridianSeg> = segs.iter().map(|s| s.flip_z(sign_z)).collect();
        return build_parallel_revolved_rotation(
            tool_origin,
            &aligned_segs,
            m_origin,
            ma,
            turn_rad,
        );
    }
    let full_rot = !is_helical && (turn_rad.abs() - std::f64::consts::TAU).abs() <= TOL_REL_9;
    if full_rot {
        return build_revolved_full_rot_lathe(tool_origin, ta, segs, m_origin, ma);
    }

    // Measure tool bounds relative to motion axis for self-overlap check.
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    let mut r_max = 0.0_f64;
    for &seg in segs {
        let (za, zb) = seg.z_bounds();
        z_min = z_min.min(za);
        z_max = z_max.max(zb);
        r_max = r_max.max(seg.r_max());
    }
    let d_proj = sub(add(tool_origin, scale(ta, z_min)), m_origin);
    let u0 = sub(d_proj, scale(ma, dot(d_proj, ma)));
    let u1 = sub(ta, scale(ma, dot(ta, ma)));
    let u1_sq = dot(u1, u1);
    let dz_t = (z_max - z_min).max(0.0);
    let z_star = if u1_sq > TOL_TINY_16 {
        (-dot(u0, u1) / u1_sq).clamp(0.0, dz_t)
    } else {
        0.0
    };
    let min_axis_dist = norm(add(u0, scale(u1, z_star)));
    if !is_helical && min_axis_dist <= r_max * (1.0 + TOL_REL_6) {
        if let Some(res) = try_build_pierced_cone_rot(tool_origin, ta, segs, m_origin, ma, turn_rad)
        {
            return res;
        }
        return Err(refuse(
            RefusalKind::NotBuilt {
                link: "R2-contact".into(),
            },
            "revolved rotation axis intersects tool interior",
        ));
    }

    let c_mid_tool = add(tool_origin, scale(ta, 0.5 * (z_min + z_max)));
    let r_tool_bsphere = r_max.hypot(0.5 * dz_t);
    let c_ax_proj = sub(c_mid_tool, m_origin);
    let c_rad_0 = sub(c_ax_proj, scale(ma, dot(c_ax_proj, ma)));
    let d_c = norm(c_rad_0);

    // Check 1: Pure rotation > 180 deg where K(0) overlaps K(turn) (e.g. `torus-turned-across-block`).
    if !is_helical && turn_rad.abs() > std::f64::consts::PI {
        let gap_dist = norm(sub(rotate_dir(c_rad_0, ma, turn_rad), c_rad_0));
        if gap_dist < 2.0 * r_tool_bsphere + TOL_REL_6 * r_tool_bsphere {
            let th_half = 0.5 * turn_rad;
            let ov = (0.3 * turn_rad.abs()).min(0.65 * std::f64::consts::PI);
            let sgn = turn_rad.signum();
            let t0_end = (th_half + sgn * ov).clamp(-turn_rad.abs(), turn_rad.abs());
            let t1_start = th_half - sgn * ov;
            let mid_rad = rotate_dir(c_rad_0, ma, th_half);
            let er_cut = unit(mid_rad).unwrap_or_else(|| {
                orthonormal_basis(ma)
                    .map(|b| b.0)
                    .unwrap_or([1.0, 0.0, 0.0])
            });
            let e_split = scale(cross(ma, er_cut), sgn);
            let big = 2.0 * (d_c + r_tool_bsphere + 10.0);
            let box_neg = build_box_leaf(
                add(m_origin, scale(e_split, -0.5 * big)),
                [big, 0.5 * big, big],
                er_cut,
                e_split,
                ma,
            )?;
            let box_pos = build_box_leaf(
                add(m_origin, scale(e_split, 0.5 * big)),
                [big, 0.5 * big, big],
                er_cut,
                e_split,
                ma,
            )?;
            let (leaf0, eta0, min_r0) = build_revolved_rot_or_screw_chunk(
                tool_origin,
                ta,
                segs,
                m_origin,
                ma,
                0.0,
                t0_end,
                false,
            )?;
            let t_origin1 = rotate_point(tool_origin, m_origin, ma, t1_start);
            let ta1 = rotate_dir(ta, ma, t1_start);
            let (leaf1, eta1, min_r1) = build_revolved_rot_or_screw_chunk(
                t_origin1,
                ta1,
                segs,
                m_origin,
                ma,
                0.0,
                turn_rad - t1_start,
                false,
            )?;
            use truck_shapeops::boolean::boolfn::Expr;
            let clip0 = combine_leaves_bool(
                &[leaf0, box_neg],
                Expr::And(vec![Expr::Var(0), Expr::Var(1)]),
                "revolved large rot clip 0",
            )?;
            let clip1 = combine_leaves_bool(
                &[leaf1, box_pos],
                Expr::And(vec![Expr::Var(0), Expr::Var(1)]),
                "revolved large rot clip 1",
            )?;
            let mut grade = ConstructionGrade::CERTIFIED;
            let mut residuals = Vec::new();
            record_fitted_grade(
                &mut grade,
                &mut residuals,
                "solid_sweep.revolved_leaning_sweep",
                eta0.max(eta1),
                min_r0.min(min_r1),
            );
            return Ok(SolidSweepOutput {
                leaves: vec![clip0, clip1],
                grade,
                residuals,
            });
        }
    }

    // Check 2: Multi-turn helical screw where adjacent coils overlap (`cone-point-screwed`).
    let pitch = (lead * std::f64::consts::TAU).abs();
    let max_z_tool =
        2.0 * r_max * (1.0 - dot(ta, ma).powi(2)).max(0.0).sqrt() + dz_t * dot(ta, ma).abs();
    if is_helical
        && turn_rad.abs() > std::f64::consts::TAU
        && pitch > TOL_REL_12
        && max_z_tool >= pitch - TOL_REL_6 * pitch
        && norm(cross(ta, ma)) > 0.9
    {
        // Slice at angular intervals aligned with `c_rad_0` (`theta = k * PI`) using half-spaces `y >= 0` / `y <= 0`.
        let er_cut = unit(c_rad_0).unwrap_or_else(|| {
            orthonormal_basis(ma)
                .map(|b| b.0)
                .unwrap_or([1.0, 0.0, 0.0])
        });
        let e_cut = cross(ma, er_cut);
        let pad = std::f64::consts::FRAC_PI_4;
        let big = 2.0 * (d_c + r_tool_bsphere + (lead * turn_rad).abs() + 10.0);
        let z_mid_s = dot(c_ax_proj, ma) + 0.5 * lead * turn_rad;
        let box_pos = build_box_leaf(
            add(m_origin, add(scale(ma, z_mid_s), scale(e_cut, 0.5 * big))),
            [big, 0.5 * big, big],
            er_cut,
            e_cut,
            ma,
        )?;
        let box_neg = build_box_leaf(
            add(m_origin, add(scale(ma, z_mid_s), scale(e_cut, -0.5 * big))),
            [big, 0.5 * big, big],
            er_cut,
            e_cut,
            ma,
        )?;
        use truck_shapeops::boolean::boolfn::Expr;
        let half = std::f64::consts::PI;
        let n_halves = (turn_rad.abs() / half).ceil() as usize;
        let sgn = turn_rad.signum();
        let mut leaves = Vec::with_capacity(n_halves);
        let mut worst_eta = 0.0_f64;
        let mut min_r = f64::INFINITY;
        for h_i in 0..n_halves {
            let core_a = sgn * (h_i as f64) * half;
            let core_b = if h_i + 1 == n_halves {
                turn_rad
            } else {
                sgn * ((h_i + 1) as f64) * half
            };
            let ext_a = if h_i == 0 { 0.0 } else { core_a - sgn * pad };
            let ext_b = if h_i + 1 == n_halves {
                turn_rad
            } else {
                core_b + sgn * pad
            };
            let t0_c = screw_point(tool_origin, m_origin, ma, lead, ext_a);
            let ta_c = rotate_dir(ta, ma, ext_a);
            let (chunk_leaf, eta_c, mr_c) = build_revolved_rot_or_screw_chunk(
                t0_c,
                ta_c,
                segs,
                m_origin,
                ma,
                lead,
                ext_b - ext_a,
                true,
            )?;
            worst_eta = worst_eta.max(eta_c);
            min_r = min_r.min(mr_c);
            let hbox = if h_i % 2 == 0 { &box_pos } else { &box_neg };
            let clipped = combine_leaves_bool(
                &[chunk_leaf, hbox.clone()],
                Expr::And(vec![Expr::Var(0), Expr::Var(1)]),
                "revolved helical slab clip",
            )?;
            leaves.push(clipped);
        }
        let mut grade = ConstructionGrade::CERTIFIED;
        let mut residuals = Vec::new();
        record_fitted_grade(
            &mut grade,
            &mut residuals,
            "solid_sweep.revolved_leaning_sweep",
            worst_eta,
            min_r.max(TOL_REL_12),
        );
        return Ok(SolidSweepOutput {
            leaves,
            grade,
            residuals,
        });
    }

    let (leaf, worst_eta, min_r) = build_revolved_rot_or_screw_chunk(
        tool_origin,
        ta,
        segs,
        m_origin,
        ma,
        lead,
        turn_rad,
        is_helical,
    )?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.revolved_leaning_sweep",
        worst_eta,
        min_r,
    );
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

pub(super) fn build_revolved_translation(
    tool_origin: P3,
    tool_axis: P3,
    segs: &[MeridianSeg],
    delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    let ta = unit(tool_axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "tool axis"))?;
    let d_len = norm(delta);
    if !(d_len > 0.0 && d_len.is_finite()) {
        return Err(refuse(RefusalKind::ProfileCollapse, "zero delta"));
    }
    // Check if tool is a simple cylinder or bull-nose / torus / general revolved.
    // For any revolved tool translated along `delta`:
    // Decompose smooth/sharp segments or build via grazing curve `Phi = n . delta = 0`!
    let (e1, e2) = orthonormal_basis(ta)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "revolved basis"))?;
    let d_par = dot(delta, ta);
    let perp_raw = sub(delta, scale(ta, d_par));
    let d_perp = norm(perp_raw);
    if d_perp <= TOL_REL_11 * d_len {
        // Coaxial translation along tool axis: extrude outer radius!
        let mut leaves = Vec::new();
        for &seg in segs {
            if let MeridianSeg::Line { r0, z0, r1, z1 } = seg {
                if (r0 - r1).abs() <= TOL_REL_12 * r0 && r0 > 0.0 {
                    let s0 = add(tool_origin, scale(ta, z0.min(z1)));
                    let s1 = add(tool_origin, scale(ta, z0.max(z1) + d_par.abs()));
                    leaves.push(build_exact_cylinder_leaf(s0, s1, e1, e2, r0)?);
                }
            }
        }
        if !leaves.is_empty() {
            return Ok(SolidSweepOutput {
                leaves,
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            });
        }
    }

    // Check for bull-nose (4 segments: bottom disk -> quarter-torus -> cylinder -> top disk)
    // or general revolved tool under oblique translation:
    let ep = scale(perp_raw, 1.0 / d_perp.max(f64::MIN_POSITIVE));
    let eg = cross(ta, ep); // grazing normal direction for vertical cylinder!
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    let mut worst_eta = 0.0_f64;

    // Sample grazing curve across all segments where `tan(alpha) = ...` -> `cos(theta) = -(n_z * d_par)/(n_r * d_perp)`:
    let mut min_r = f64::INFINITY;
    let mut g_pts_pos: Vec<P3> = Vec::new();
    let mut g_pts_neg: Vec<P3> = Vec::new();
    for &seg in segs {
        match seg {
            MeridianSeg::Line { r0, r1, .. } => {
                if r0 > 0.0 {
                    min_r = min_r.min(r0);
                }
                if r1 > 0.0 {
                    min_r = min_r.min(r1);
                }
            }
            MeridianSeg::Arc { radius, .. } => {
                min_r = min_r.min(radius);
            }
            MeridianSeg::Ellipse { rx, rz, .. } => {
                min_r = min_r.min(rx.min(rz));
            }
        }
    }
    if !min_r.is_finite() || min_r <= 0.0 {
        min_r = d_len.max(f64::MIN_POSITIVE);
    }

    // Build grazing loop of (x, y, z) on the revolved tool:
    let wind = if MeridianSeg::signed_area2(segs) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    for &seg in segs {
        let ns = 16usize;
        for i in 0..=ns {
            let t = (i as f64) / (ns as f64);
            let (r, z, nr, nz) = seg.eval_rz_n(t, wind);
            if (nr * d_perp).abs() > TOL_REL_12 * d_len {
                let c_th = -(nz * d_par) / (nr * d_perp);
                if c_th.abs() <= 1.0 {
                    let th = c_th.clamp(-1.0, 1.0).acos();
                    let p_pos = add(
                        tool_origin,
                        add(
                            scale(ta, z),
                            add(scale(ep, r * th.cos()), scale(eg, r * th.sin())),
                        ),
                    );
                    let p_neg = add(
                        tool_origin,
                        add(
                            scale(ta, z),
                            add(scale(ep, r * th.cos()), scale(eg, -r * th.sin())),
                        ),
                    );
                    g_pts_pos.push(p_pos);
                    g_pts_neg.push(p_neg);
                }
            }
        }
    }

    // Fallback to clean two-cap + translated silhouette when grazing loop closes.
    if g_pts_pos.len() < 3 {
        // Pure disk/rim-dominated slide: take the top/bottom largest-radius circle!
        let mut r_best = 0.0_f64;
        let mut z_best = 0.0_f64;
        for &seg in segs {
            if let MeridianSeg::Line { r0, z0, r1, z1 } = seg {
                if r0 > r_best {
                    r_best = r0;
                    z_best = z0;
                }
                if r1 > r_best {
                    r_best = r1;
                    z_best = z1;
                }
            }
        }
        return build_cylinder_translation(
            add(tool_origin, scale(ta, z_best)),
            ta,
            r_best,
            TOL_REL_3 * r_best,
            delta,
        );
    }

    let mut loop_pts = Vec::with_capacity(g_pts_pos.len() + g_pts_neg.len());
    loop_pts.extend_from_slice(&g_pts_pos);
    loop_pts.extend(g_pts_neg.into_iter().rev());
    let n_loop = loop_pts.len();
    let eval_loop = |s_frac: f64| -> P3 {
        let pos = s_frac.clamp(0.0, 1.0) * (n_loop as f64);
        let idx = (pos.floor() as usize).min(n_loop - 1);
        let next = (idx + 1) % n_loop;
        let frac = pos - (idx as f64);
        add(
            loop_pts[idx],
            scale(sub(loop_pts[next], loop_pts[idx]), frac),
        )
    };

    let n_segs_u = 8usize;
    let mut g_curves = Vec::with_capacity(n_segs_u);
    for seg_i in 0..n_segs_u {
        let ua = (seg_i as f64) / (n_segs_u as f64);
        let ub = ((seg_i + 1) as f64) / (n_segs_u as f64);
        let (c_patch, eta_c) = CurvePatch1D::fit_cubic_samples(eval_loop, ua, ub, min_r, 8);
        worst_eta = worst_eta.max(eta_c);
        g_curves.push(c_patch);
    }
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.revolved_translation",
        worst_eta,
        min_r,
    );

    let mut k = AuthoredK::default();
    let loop_counts: Vec<usize> = g_curves.iter().map(|c| c.u_samples.len() - 1).collect();
    let total_u: usize = loop_counts.iter().sum();
    let mut r0_vids = Vec::with_capacity(total_u);
    let mut r1_vids = Vec::with_capacity(total_u);
    for (seg_i, gc) in g_curves.iter().enumerate() {
        let nu = loop_counts[seg_i];
        for s in 0..nu {
            let p = gc.eval_at_sample(s);
            r0_vids.push(k.vertex(p));
            r1_vids.push(k.vertex(add(p, delta)));
        }
    }
    let mut u_off = 0usize;
    for gc in &g_curves {
        u_off += emit_translated_curve_strips(
            &mut k,
            gc,
            &r0_vids,
            &r1_vids,
            u_off,
            total_u,
            delta,
            false,
            "revolved trans net",
        )?;
    }
    emit_carried_ring_cap(&mut k, &g_curves, &r0_vids, |p| p, true)?;
    emit_carried_ring_cap(&mut k, &g_curves, &r1_vids, |p| add(p, delta), false)?;
    let leaf = finalize_authored_k(k)?;
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

// ---------------------------------------------------------------------------
// Step 3: General 2D Planar Arrangement, Extrusion, Canal & Loop Bevel
// ---------------------------------------------------------------------------

struct Curve2dSeg<'a> {
    eval: &'a dyn Fn(f64) -> [f64; 2],
    t0: f64,
    t1: f64,
    n_samp: usize,
    extra_splits: Vec<f64>,
}

struct Arranged2dSeg {
    src_idx: usize,
    u0: f64,
    u1: f64,
    p0: [f64; 2],
    p1: [f64; 2],
    n_sub: usize,
}

struct Loop2d {
    segs: Vec<Arranged2dSeg>,
    signed_area: f64,
}

fn eval_cubic_bezier_3d(ctrl: &[P3; 4], t: f64) -> P3 {
    let omt = 1.0 - t;
    let b0 = omt * omt * omt;
    let b1 = 3.0 * omt * omt * t;
    let b2 = 3.0 * omt * t * t;
    let b3 = t * t * t;
    [
        b0 * ctrl[0][0] + b1 * ctrl[1][0] + b2 * ctrl[2][0] + b3 * ctrl[3][0],
        b0 * ctrl[0][1] + b1 * ctrl[1][1] + b2 * ctrl[2][1] + b3 * ctrl[3][1],
        b0 * ctrl[0][2] + b1 * ctrl[1][2] + b2 * ctrl[2][2] + b3 * ctrl[3][2],
    ]
}

fn d_cubic_bezier_3d(ctrl: &[P3; 4], t: f64) -> P3 {
    let omt = 1.0 - t;
    let c0 = 3.0 * omt * omt;
    let c1 = 6.0 * omt * t;
    let c2 = 3.0 * t * t;
    [
        c0 * (ctrl[1][0] - ctrl[0][0])
            + c1 * (ctrl[2][0] - ctrl[1][0])
            + c2 * (ctrl[3][0] - ctrl[2][0]),
        c0 * (ctrl[1][1] - ctrl[0][1])
            + c1 * (ctrl[2][1] - ctrl[1][1])
            + c2 * (ctrl[3][1] - ctrl[2][1]),
        c0 * (ctrl[1][2] - ctrl[0][2])
            + c1 * (ctrl[2][2] - ctrl[1][2])
            + c2 * (ctrl[3][2] - ctrl[2][2]),
    ]
}

fn dd_cubic_bezier_3d(ctrl: &[P3; 4], t: f64) -> P3 {
    let omt = 1.0 - t;
    let d0 = 6.0 * omt;
    let d1 = 6.0 * t;
    [
        d0 * (ctrl[2][0] - 2.0 * ctrl[1][0] + ctrl[0][0])
            + d1 * (ctrl[3][0] - 2.0 * ctrl[2][0] + ctrl[1][0]),
        d0 * (ctrl[2][1] - 2.0 * ctrl[1][1] + ctrl[0][1])
            + d1 * (ctrl[3][1] - 2.0 * ctrl[2][1] + ctrl[1][1]),
        d0 * (ctrl[2][2] - 2.0 * ctrl[1][2] + ctrl[0][2])
            + d1 * (ctrl[3][2] - 2.0 * ctrl[2][2] + ctrl[1][2]),
    ]
}

fn seg_cross_2d(a0: [f64; 2], a1: [f64; 2], b0: [f64; 2], b1: [f64; 2]) -> Option<(f64, f64)> {
    let dx1 = a1[0] - a0[0];
    let dy1 = a1[1] - a0[1];
    let dx2 = b1[0] - b0[0];
    let dy2 = b1[1] - b0[1];
    let det = dx1 * (-dy2) - (-dx2) * dy1;
    let len_scale = (dx1.hypot(dy1) * dx2.hypot(dy2)).max(TOL_ZERO_30);
    if det.abs() <= TOL_REL_12 * len_scale {
        return None;
    }
    let rx = b0[0] - a0[0];
    let ry = b0[1] - a0[1];
    let u = (rx * (-dy2) - (-dx2) * ry) / det;
    let v = (dx1 * ry - rx * dy1) / det;
    if (-TOL_REL_3..=1.0 + TOL_REL_3).contains(&u) && (-TOL_REL_3..=1.0 + TOL_REL_3).contains(&v) {
        Some((u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
    } else {
        None
    }
}

fn newton_2d_cross(
    f1: &dyn Fn(f64) -> [f64; 2],
    t1_0: f64,
    t1_lo: f64,
    t1_hi: f64,
    f2: &dyn Fn(f64) -> [f64; 2],
    t2_0: f64,
    t2_lo: f64,
    t2_hi: f64,
    scale: f64,
) -> Option<(f64, f64)> {
    let mut t1 = t1_0;
    let mut t2 = t2_0;
    let span1 = (t1_hi - t1_lo).abs().max(TOL_REL_12);
    let span2 = (t2_hi - t2_lo).abs().max(TOL_REL_12);
    let e1 = TOL_REL_7 * span1;
    let e2 = TOL_REL_7 * span2;
    let tol = TOL_REL_12 * scale;
    for _ in 0..16 {
        let p1 = f1(t1);
        let p2 = f2(t2);
        let rx = p1[0] - p2[0];
        let ry = p1[1] - p2[1];
        if rx.hypot(ry) <= tol {
            if t1 >= t1_lo - TOL_REL_9 * span1
                && t1 <= t1_hi + TOL_REL_9 * span1
                && t2 >= t2_lo - TOL_REL_9 * span2
                && t2 <= t2_hi + TOL_REL_9 * span2
            {
                return Some((t1.clamp(t1_lo, t1_hi), t2.clamp(t2_lo, t2_hi)));
            }
            return None;
        }
        let u1p = (t1 + e1).min(t1_hi);
        let u1m = (t1 - e1).max(t1_lo);
        let d1 = (u1p - u1m).max(TOL_DET_15);
        let p1p = f1(u1p);
        let p1m = f1(u1m);
        let d1x = (p1p[0] - p1m[0]) / d1;
        let d1y = (p1p[1] - p1m[1]) / d1;

        let u2p = (t2 + e2).min(t2_hi);
        let u2m = (t2 - e2).max(t2_lo);
        let d2 = (u2p - u2m).max(TOL_DET_15);
        let p2p = f2(u2p);
        let p2m = f2(u2m);
        let d2x = (p2p[0] - p2m[0]) / d2;
        let d2y = (p2p[1] - p2m[1]) / d2;

        let det = d1x * (-d2y) - (-d2x) * d1y;
        let d_scale = d1x.hypot(d1y) * d2x.hypot(d2y);
        if det.abs() <= TOL_REL_12 * d_scale.max(TOL_ZERO_30) {
            return None;
        }
        let dt1 = (-rx * (-d2y) - (-d2x) * (-ry)) / det;
        let dt2 = (d1x * (-ry) - (-rx) * d1y) / det;
        t1 += dt1;
        t2 += dt2;
        if t1 < t1_lo - 0.1 * span1
            || t1 > t1_hi + 0.1 * span1
            || t2 < t2_lo - 0.1 * span2
            || t2 > t2_hi + 0.1 * span2
        {
            return None;
        }
        t1 = t1.clamp(t1_lo, t1_hi);
        t2 = t2.clamp(t2_lo, t2_hi);
    }
    let p1 = f1(t1);
    let p2 = f2(t2);
    if (p1[0] - p2[0]).hypot(p1[1] - p2[1]) <= TOL_REL_9 * scale {
        Some((t1, t2))
    } else {
        None
    }
}

fn arrange_2d_loops(
    segs: &[Curve2dSeg<'_>],
    inside_fn: &dyn Fn(f64, f64) -> bool,
    scale: f64,
) -> Result<Vec<Loop2d>, Cause> {
    if segs.is_empty() {
        return Err(refuse(RefusalKind::ProfileCollapse, "empty 2d arrangement"));
    }
    let mut sampled_ts = Vec::with_capacity(segs.len());
    let mut sampled_pts = Vec::with_capacity(segs.len());
    let mut bboxes = Vec::with_capacity(segs.len());
    let mut splits: Vec<Vec<f64>> = Vec::with_capacity(segs.len());

    for seg in segs {
        let ns = seg.n_samp.max(4);
        let mut ts = Vec::with_capacity(ns + 1);
        let mut pts = Vec::with_capacity(ns + 1);
        let mut x_lo = f64::INFINITY;
        let mut x_hi = f64::NEG_INFINITY;
        let mut y_lo = f64::INFINITY;
        let mut y_hi = f64::NEG_INFINITY;
        for k in 0..=ns {
            let t = seg.t0 + (seg.t1 - seg.t0) * (k as f64) / (ns as f64);
            let p = (seg.eval)(t);
            x_lo = x_lo.min(p[0]);
            x_hi = x_hi.max(p[0]);
            y_lo = y_lo.min(p[1]);
            y_hi = y_hi.max(p[1]);
            ts.push(t);
            pts.push(p);
        }
        sampled_ts.push(ts);
        sampled_pts.push(pts);
        bboxes.push((x_lo, x_hi, y_lo, y_hi));
        let mut sp = vec![seg.t0, seg.t1];
        sp.extend_from_slice(&seg.extra_splits);
        splits.push(sp);
    }

    let bb_pad = TOL_REL_3 * scale;
    for i in 0..segs.len() {
        let bb_i = bboxes[i];
        let ts_i = &sampled_ts[i];
        let pts_i = &sampled_pts[i];
        for j in i..segs.len() {
            let bb_j = bboxes[j];
            if bb_i.1 + bb_pad < bb_j.0
                || bb_j.1 + bb_pad < bb_i.0
                || bb_i.3 + bb_pad < bb_j.2
                || bb_j.3 + bb_pad < bb_i.2
            {
                continue;
            }
            let ts_j = &sampled_ts[j];
            let pts_j = &sampled_pts[j];
            for si in 0..(pts_i.len() - 1) {
                let a0 = pts_i[si];
                let a1 = pts_i[si + 1];
                let ax0 = a0[0].min(a1[0]);
                let ax1 = a0[0].max(a1[0]);
                let ay0 = a0[1].min(a1[1]);
                let ay1 = a0[1].max(a1[1]);
                let start_j = if i == j { si + 2 } else { 0 };
                for sj in start_j..(pts_j.len() - 1) {
                    let b0 = pts_j[sj];
                    let b1 = pts_j[sj + 1];
                    if ax1 + bb_pad < b0[0].min(b1[0])
                        || b0[0].max(b1[0]) + bb_pad < ax0
                        || ay1 + bb_pad < b0[1].min(b1[1])
                        || b0[1].max(b1[1]) + bb_pad < ay0
                    {
                        continue;
                    }
                    if let Some((cu, cv)) = seg_cross_2d(a0, a1, b0, b1) {
                        let ui = ts_i[si] + cu * (ts_i[si + 1] - ts_i[si]);
                        let uj = ts_j[sj] + cv * (ts_j[sj + 1] - ts_j[sj]);
                        if let Some((ri, rj)) = newton_2d_cross(
                            segs[i].eval,
                            ui,
                            segs[i].t0,
                            segs[i].t1,
                            segs[j].eval,
                            uj,
                            segs[j].t0,
                            segs[j].t1,
                            scale,
                        ) {
                            splits[i].push(ri);
                            splits[j].push(rj);
                        }
                    }
                }
            }
        }
    }

    let eps_probe = TOL_REL_5 * scale;
    let mut kept: Vec<Arranged2dSeg> = Vec::new();
    for (i, seg) in segs.iter().enumerate() {
        let mut sp = splits[i].clone();
        sp.sort_by(|a, b| a.total_cmp(b));
        let span = (seg.t1 - seg.t0).abs().max(TOL_REL_12);
        let tol_t = TOL_REL_9 * span;
        let mut uniq = Vec::with_capacity(sp.len());
        for val in sp {
            if val >= seg.t0 - tol_t && val <= seg.t1 + tol_t {
                let clamped = val.clamp(seg.t0, seg.t1);
                if uniq.last().map_or(true, |&prev| clamped - prev > tol_t) {
                    uniq.push(clamped);
                }
            }
        }
        if let Some(last) = uniq.last_mut() {
            if (seg.t1 - *last).abs() <= tol_t {
                *last = seg.t1;
            } else {
                uniq.push(seg.t1);
            }
        }
        if uniq
            .first()
            .map_or(true, |&first| (first - seg.t0).abs() > tol_t)
        {
            uniq.insert(0, seg.t0);
        }
        for k in 0..(uniq.len().saturating_sub(1)) {
            let ta = uniq[k];
            let tb = uniq[k + 1];
            if tb - ta <= tol_t {
                continue;
            }
            let mut votes_l = 0usize;
            let mut votes_r = 0usize;
            let mut ok = true;
            for &frac in &[0.3, 0.5, 0.7] {
                let tm = ta + frac * (tb - ta);
                let pm = (seg.eval)(tm);
                let h = TOL_REL_6 * (tb - ta);
                let pp = (seg.eval)(tm + h);
                let pq = (seg.eval)(tm - h);
                let tx = pp[0] - pq[0];
                let ty = pp[1] - pq[1];
                let tl = tx.hypot(ty);
                if tl <= TOL_REL_14 * scale {
                    ok = false;
                    break;
                }
                let nx = -ty / tl;
                let ny = tx / tl;
                let il = inside_fn(pm[0] + eps_probe * nx, pm[1] + eps_probe * ny);
                let ir = inside_fn(pm[0] - eps_probe * nx, pm[1] - eps_probe * ny);
                if il == ir {
                    ok = false;
                    break;
                }
                if il {
                    votes_l += 1;
                } else {
                    votes_r += 1;
                }
            }
            if ok && ((votes_l == 3 && votes_r == 0) || (votes_l == 0 && votes_r == 3)) {
                let fwd = votes_l == 3;
                let (u0, u1) = if fwd { (ta, tb) } else { (tb, ta) };
                let p0 = (seg.eval)(u0);
                let p1 = (seg.eval)(u1);
                if (p1[0] - p0[0]).hypot(p1[1] - p0[1]) <= TOL_REL_9 * scale
                    && ((u1 - u0).abs() < 0.1 * span)
                {
                    let pm = (seg.eval)(0.5 * (u0 + u1));
                    if (pm[0] - p0[0]).hypot(pm[1] - p0[1]) <= TOL_REL_9 * scale {
                        continue;
                    }
                }
                // Deduplicate identical overlapped boundary edges (e.g. periodic start/end faces).
                let pm = (seg.eval)(0.5 * (u0 + u1));
                let dup = kept.iter().any(|existing| {
                    let e_mid = (segs[existing.src_idx].eval)(0.5 * (existing.u0 + existing.u1));
                    (e_mid[0] - pm[0]).hypot(e_mid[1] - pm[1]) <= TOL_REL_6 * scale
                        && (((existing.p0[0] - p0[0]).hypot(existing.p0[1] - p0[1])
                            <= TOL_REL_6 * scale
                            && (existing.p1[0] - p1[0]).hypot(existing.p1[1] - p1[1])
                                <= TOL_REL_6 * scale)
                            || ((existing.p0[0] - p1[0]).hypot(existing.p0[1] - p1[1])
                                <= TOL_REL_6 * scale
                                && (existing.p1[0] - p0[0]).hypot(existing.p1[1] - p0[1])
                                    <= TOL_REL_6 * scale))
                });
                if dup {
                    continue;
                }
                let n_sub = (((seg.n_samp as f64) * (tb - ta) / span).ceil() as usize).clamp(4, 96);
                kept.push(Arranged2dSeg {
                    src_idx: i,
                    u0,
                    u1,
                    p0,
                    p1,
                    n_sub,
                });
            }
        }
    }

    if kept.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "2d arrangement kept no boundary edges",
        ));
    }

    // Chain directed boundary segments into closed loops by endpoint proximity.
    let snap_tol = TOL_REL_5 * scale;
    let mut used = vec![false; kept.len()];
    let mut loops = Vec::new();
    for start_idx in 0..kept.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let mut chain = vec![Arranged2dSeg {
            src_idx: kept[start_idx].src_idx,
            u0: kept[start_idx].u0,
            u1: kept[start_idx].u1,
            p0: kept[start_idx].p0,
            p1: kept[start_idx].p1,
            n_sub: kept[start_idx].n_sub,
        }];
        let start_pt = chain[0].p0;
        loop {
            let cur_end = match chain.last() {
                Some(s) => s.p1,
                None => break,
            };
            if chain.len() >= 2
                && (cur_end[0] - start_pt[0]).hypot(cur_end[1] - start_pt[1]) <= snap_tol
            {
                // Check if another unused outgoing segment also originates here before closing.
                let has_more_from_end = kept.iter().enumerate().any(|(idx, cand)| {
                    !used[idx]
                        && (cand.p0[0] - cur_end[0]).hypot(cand.p0[1] - cur_end[1]) <= snap_tol
                });
                if !has_more_from_end {
                    break;
                }
            }
            let mut best: Option<(usize, f64)> = None;
            for (idx, cand) in kept.iter().enumerate() {
                if used[idx] {
                    continue;
                }
                let d = (cand.p0[0] - cur_end[0]).hypot(cand.p0[1] - cur_end[1]);
                if d <= snap_tol && best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((idx, d));
                }
            }
            let Some((next_idx, _)) = best else {
                break;
            };
            used[next_idx] = true;
            chain.push(Arranged2dSeg {
                src_idx: kept[next_idx].src_idx,
                u0: kept[next_idx].u0,
                u1: kept[next_idx].u1,
                p0: kept[next_idx].p0,
                p1: kept[next_idx].p1,
                n_sub: kept[next_idx].n_sub,
            });
            let end_p = match chain.last() {
                Some(s) => s.p1,
                None => break,
            };
            if (end_p[0] - start_pt[0]).hypot(end_p[1] - start_pt[1]) <= snap_tol {
                break;
            }
        }
        let end_p = match chain.last() {
            Some(s) => s.p1,
            None => continue,
        };
        if (end_p[0] - start_pt[0]).hypot(end_p[1] - start_pt[1]) > snap_tol {
            return Err(refuse(
                RefusalKind::WindingAuditFailed,
                "open loop in 2d envelope arrangement",
            ));
        }
        // Compute signed area via polyline approximation along each segment.
        let mut poly_pts = Vec::new();
        for seg in &chain {
            let f = segs[seg.src_idx].eval;
            for q in 0..seg.n_sub {
                let u = seg.u0 + (seg.u1 - seg.u0) * (q as f64) / (seg.n_sub as f64);
                poly_pts.push(f(u));
            }
        }
        let mut area2 = 0.0_f64;
        for q in 0..poly_pts.len() {
            let a = poly_pts[q];
            let b = poly_pts[(q + 1) % poly_pts.len()];
            area2 += a[0] * b[1] - a[1] * b[0];
        }
        loops.push(Loop2d {
            segs: chain,
            signed_area: 0.5 * area2,
        });
    }
    Ok(loops)
}

fn fit_cheb5_1_ruled_wall(eval_curve_u: &dyn Fn(f64) -> P3, z_vec: P3) -> (Vec<P3>, Vec<f64>, f64) {
    let (nodes, inv_b5) = cheb5_nodes_and_inv();
    let mut b0 = [[0.0_f64; 3]; 6];
    for i in 0..6 {
        let p = eval_curve_u(nodes[i]);
        b0[i] = p;
    }
    let mut c0 = [[0.0_f64; 3]; 6];
    for r in 0..6 {
        for j in 0..6 {
            let w = inv_b5[r][j];
            c0[r][0] += w * b0[j][0];
            c0[r][1] += w * b0[j][1];
            c0[r][2] += w * b0[j][2];
        }
    }
    // Pin endpoints identically to eval_curve_u(0) and eval_curve_u(1)
    c0[0] = eval_curve_u(0.0);
    c0[5] = eval_curve_u(1.0);
    let mut max_err = 0.0_f64;
    for s in 1..=9 {
        let u = (s as f64) / 10.0;
        let omt = 1.0 - u;
        let mut b = [0.0_f64; 6];
        let mut comb = 1.0;
        for i in 0..=5 {
            if i > 0 {
                comb = comb * ((6 - i) as f64) / (i as f64);
            }
            b[i] = comb * u.powi(i as i32) * omt.powi((5 - i) as i32);
        }
        let mut fit_p = [0.0_f64; 3];
        for i in 0..6 {
            fit_p[0] += b[i] * c0[i][0];
            fit_p[1] += b[i] * c0[i][1];
            fit_p[2] += b[i] * c0[i][2];
        }
        let exact_p = eval_curve_u(u);
        max_err = max_err.max(norm(sub(fit_p, exact_p)));
    }
    let mut pts = Vec::with_capacity(12);
    for r in 0..6 {
        pts.push(c0[r]);
    }
    for r in 0..6 {
        pts.push(add(c0[r], z_vec));
    }
    (pts, vec![1.0; 12], max_err)
}

fn build_single_loop_prism_leaf(
    origin: P3,
    ex: P3,
    ey: P3,
    ez: P3,
    z_lo: f64,
    z_hi: f64,
    segs: &[Curve2dSeg<'_>],
    lp: &Loop2d,
    reverse_dir: bool,
    worst_eta: &mut f64,
) -> Result<LeafSolid, Cause> {
    let dz = z_hi - z_lo;
    if !(dz > 0.0 && dz.is_finite()) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid prism extrusion height",
        ));
    }
    let to_3d_bot = |p: [f64; 2]| -> P3 {
        add(
            origin,
            add(scale(ex, p[0]), add(scale(ey, p[1]), scale(ez, z_lo))),
        )
    };
    let z_vec = scale(ez, dz);
    let mut spans: Vec<(usize, f64, f64)> = Vec::new();
    let ordered: Box<dyn Iterator<Item = &Arranged2dSeg>> = if !reverse_dir {
        Box::new(lp.segs.iter())
    } else {
        Box::new(lp.segs.iter().rev())
    };
    for s in ordered {
        let (sa, sb) = if !reverse_dir {
            (s.u0, s.u1)
        } else {
            (s.u1, s.u0)
        };
        let n_sub = (s.n_sub / 2).clamp(2, 32);
        for q in 0..n_sub {
            let ua = sa + (sb - sa) * (q as f64) / (n_sub as f64);
            let ub = sa + (sb - sa) * ((q + 1) as f64) / (n_sub as f64);
            spans.push((s.src_idx, ua, ub));
        }
    }
    let m = spans.len();
    if m < 3 {
        return Err(refuse(RefusalKind::ProfileCollapse, "prism loop < 3 spans"));
    }
    let mut k = AuthoredK::default();
    let mut bot_vids = Vec::with_capacity(m);
    let mut top_vids = Vec::with_capacity(m);
    let mut bot_pts = Vec::with_capacity(m);
    let mut top_pts = Vec::with_capacity(m);
    for &(src, ua, _) in &spans {
        let pb = to_3d_bot((segs[src].eval)(ua));
        let pt = add(pb, z_vec);
        bot_vids.push(k.vertex(pb));
        top_vids.push(k.vertex(pt));
        bot_pts.push(pb);
        top_pts.push(pt);
    }
    for i in 0..m {
        let inext = (i + 1) % m;
        let (src, ua, ub) = spans[i];
        let f = segs[src].eval;
        let eval_u = |t: f64| -> P3 { to_3d_bot(f(ua + (ub - ua) * t)) };
        let (pts, wts, eta) = fit_cheb5_1_ruled_wall(&eval_u, z_vec);
        *worst_eta = (*worst_eta).max(eta);
        let net = RationalNet::from_parts(
            5,
            1,
            bezier_knots(5),
            bezier_knots(1),
            pts,
            wts,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| refuse(RefusalKind::Conditioning, "2d prism wall net"))?;
        k.face_with_net(
            &[bot_vids[i], bot_vids[inext], top_vids[inext], top_vids[i]],
            &[
                EdgeGeom::Spline,
                EdgeGeom::Line,
                EdgeGeom::Spline,
                EdgeGeom::Line,
            ],
            Some(net),
        );
    }
    let bot_rev: Vec<usize> = bot_vids.iter().copied().rev().collect();
    let bot_rev_pts: Vec<P3> = bot_pts.iter().copied().rev().collect();
    emit_planar_spline_face(&mut k, &bot_rev, &bot_rev_pts, &vec![EdgeGeom::Spline; m])?;
    emit_planar_spline_face(&mut k, &top_vids, &top_pts, &vec![EdgeGeom::Spline; m])?;
    finalize_authored_k(k)
}

fn extrude_2d_loops_leaf(
    origin: P3,
    ex: P3,
    ey: P3,
    ez: P3,
    z_lo: f64,
    z_hi: f64,
    segs: &[Curve2dSeg<'_>],
    loops: &[Loop2d],
    scale: f64,
    tag: &'static str,
) -> Result<SolidSweepOutput, Cause> {
    let mut outers = Vec::new();
    let mut holes = Vec::new();
    let mut worst_eta = 0.0_f64;
    for lp in loops {
        if lp.signed_area > 0.0 {
            outers.push(build_single_loop_prism_leaf(
                origin,
                ex,
                ey,
                ez,
                z_lo,
                z_hi,
                segs,
                lp,
                false,
                &mut worst_eta,
            )?);
        } else if lp.signed_area < 0.0 {
            let pad = 0.05 * (z_hi - z_lo);
            holes.push(build_single_loop_prism_leaf(
                origin,
                ex,
                ey,
                ez,
                z_lo - pad,
                z_hi + pad,
                segs,
                lp,
                true,
                &mut worst_eta,
            )?);
        }
    }
    if outers.is_empty() {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "no positive outer loop in 2d extrusion",
        ));
    }
    let leaf = if outers.len() == 1 && holes.is_empty() {
        outers
            .into_iter()
            .next()
            .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "missing outer prism leaf"))?
    } else {
        use truck_shapeops::boolean::boolfn::Expr;
        let n_out = outers.len();
        let n_hole = holes.len();
        let mut all = outers;
        all.extend(holes);
        let out_expr = if n_out == 1 {
            Expr::Var(0)
        } else {
            Expr::Or((0..n_out).map(|i| Expr::Var(i as u32)).collect())
        };
        let combined_expr = if n_hole == 0 {
            out_expr
        } else {
            let hole_expr = if n_hole == 1 {
                Expr::Var(n_out as u32)
            } else {
                Expr::Or((0..n_hole).map(|i| Expr::Var((n_out + i) as u32)).collect())
            };
            Expr::And(vec![out_expr, Expr::Not(Box::new(hole_expr))])
        };
        combine_leaves_bool(&all, combined_expr, "2d extrusion outer minus holes")?
    };
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        tag,
        worst_eta,
        scale.max(TOL_REL_12),
    );
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

fn emit_sphere_cap_hemisphere(
    k: &mut AuthoredK,
    center: P3,
    ax_x: P3,
    ax_y: P3,
    ax_z: P3,
    radius: f64,
    eq_vids: &[usize],
    pole_bot: bool,
) -> Result<(), Cause> {
    let qs = 8usize;
    let ring_n = 4 * qs;
    if eq_vids.len() != ring_n {
        return Err(refuse(
            RefusalKind::Conditioning,
            "sphere cap ring vertex count mismatch",
        ));
    }
    let quarter = std::f64::consts::FRAC_PI_2;
    let n_lat = 4usize;
    let u_params: Vec<f64> = (0..=qs)
        .map(|s| conic_arc_u((s as f64) * quarter / (qs as f64), 0.0, quarter))
        .collect();
    let pole = k.vertex(if pole_bot {
        sub(center, scale(ax_z, radius))
    } else {
        add(center, scale(ax_z, radius))
    });
    let mut rings = Vec::with_capacity(n_lat);
    for l in 1..n_lat {
        let phi = if pole_bot {
            -quarter + quarter * (l as f64) / (n_lat as f64)
        } else {
            quarter * (l as f64) / (n_lat as f64)
        };
        let (sp, cp) = phi.sin_cos();
        let rad = radius * cp;
        let zc = add(center, scale(ax_z, radius * sp));
        let mut rv = Vec::with_capacity(ring_n);
        for i in 0..ring_n {
            let th = std::f64::consts::TAU * (i as f64) / (ring_n as f64);
            let (st, ct) = th.sin_cos();
            rv.push(k.vertex(add(zc, add(scale(ax_x, rad * ct), scale(ax_y, rad * st)))));
        }
        rings.push(rv);
    }

    let make_band = |phi_a: f64, phi_b: f64, q: usize, is_pole: bool| -> Option<RationalNet> {
        let th_a = (q as f64) * quarter;
        let th_m = th_a + 0.5 * quarter;
        let th_b = th_a + quarter;
        let w_u = (0.5 * quarter).cos();
        let w_v = (0.5 * (phi_b - phi_a)).cos();
        let phi_m = 0.5 * (phi_a + phi_b);
        let mut pts = Vec::with_capacity(9);
        let mut wts = Vec::with_capacity(9);
        for &(phi, wv) in &[(phi_a, 1.0), (phi_m, w_v), (phi_b, 1.0)] {
            let (sp, cp) = phi.sin_cos();
            let rad = radius * cp / wv;
            let z = radius * sp / wv;
            let z_pt = add(center, scale(ax_z, z));
            for &(th, wu) in &[(th_a, 1.0), (th_m, w_u), (th_b, 1.0)] {
                let (st, ct) = th.sin_cos();
                let r_eff = rad / wu;
                pts.push(add(
                    z_pt,
                    add(scale(ax_x, r_eff * ct), scale(ax_y, r_eff * st)),
                ));
                wts.push(wu * wv);
            }
        }
        if is_pole {
            let mut luv = Vec::with_capacity(qs + 2);
            if pole_bot {
                luv.push([0.0, 0.0]);
                for &u in u_params.iter().rev() {
                    luv.push([u, 1.0]);
                }
            } else {
                luv.push([1.0, 1.0]);
                for &u in &u_params {
                    luv.push([u, 0.0]);
                }
            }
            RationalNet::from_parts_with_pole(
                2,
                2,
                bezier_knots(2),
                bezier_knots(2),
                pts,
                wts,
                luv,
                0,
                if pole_bot { [1.0, 0.0] } else { [0.0, 1.0] },
            )
        } else {
            let mut luv = Vec::with_capacity(2 * qs + 2);
            for &u in &u_params {
                luv.push([u, 0.0]);
            }
            for &u in u_params.iter().rev() {
                luv.push([u, 1.0]);
            }
            RationalNet::from_parts(2, 2, bezier_knots(2), bezier_knots(2), pts, wts, luv)
        }
    };

    for q in 0..4 {
        let i0 = q * qs;
        for l in 0..n_lat {
            let (phi_a, phi_b) = if pole_bot {
                (
                    -quarter + quarter * (l as f64) / (n_lat as f64),
                    -quarter + quarter * ((l + 1) as f64) / (n_lat as f64),
                )
            } else {
                (
                    quarter * (l as f64) / (n_lat as f64),
                    quarter * ((l + 1) as f64) / (n_lat as f64),
                )
            };
            let is_pole = (pole_bot && l == 0) || (!pole_bot && l + 1 == n_lat);
            let net = make_band(phi_a, phi_b, q, is_pole)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "canal sphere cap net"))?;
            if pole_bot && l == 0 {
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                verts.push(pole);
                geoms.push(EdgeGeom::Circle);
                for s in (0..=qs).rev() {
                    verts.push(rings[0][(i0 + s) % ring_n]);
                    geoms.push(EdgeGeom::Circle);
                }
                k.face_with_net(&verts, &geoms, Some(net));
            } else if !pole_bot && l + 1 == n_lat {
                let mut verts = Vec::with_capacity(qs + 2);
                let mut geoms = Vec::with_capacity(qs + 2);
                verts.push(pole);
                geoms.push(EdgeGeom::Circle);
                for s in 0..=qs {
                    verts.push(rings[n_lat - 2][(i0 + s) % ring_n]);
                    geoms.push(EdgeGeom::Circle);
                }
                k.face_with_net(&verts, &geoms, Some(net));
            } else {
                let lower = if pole_bot {
                    &rings[l - 1]
                } else if l == 0 {
                    eq_vids
                } else {
                    &rings[l - 1]
                };
                let upper = if pole_bot {
                    if l + 1 == n_lat { eq_vids } else { &rings[l] }
                } else {
                    &rings[l]
                };
                let mut verts = Vec::with_capacity(2 * qs + 2);
                let mut geoms = Vec::with_capacity(2 * qs + 2);
                for s in 0..=qs {
                    verts.push(lower[(i0 + s) % ring_n]);
                    geoms.push(EdgeGeom::Circle);
                }
                for s in (0..=qs).rev() {
                    verts.push(upper[(i0 + s) % ring_n]);
                    geoms.push(EdgeGeom::Circle);
                }
                k.face_with_net(&verts, &geoms, Some(net));
            }
        }
    }
    Ok(())
}

fn build_ball_curve_canal<F, DF>(
    eval_c: F,
    eval_dc: DF,
    plane_n: P3,
    radius: f64,
    n_stations: usize,
    tag: &'static str,
) -> Result<SolidSweepOutput, Cause>
where
    F: Fn(f64) -> P3,
    DF: Fn(f64) -> P3,
{
    if !(radius > 0.0 && radius.is_finite()) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid ball canal radius",
        ));
    }
    let n_u = n_stations.max(16);
    let qs = 8usize;
    let ring_n = 4 * qs;
    let mut k = AuthoredK::default();
    let mut rings = Vec::with_capacity(n_u + 1);
    let mut frames = Vec::with_capacity(n_u + 1);

    for iu in 0..=n_u {
        let u = (iu as f64) / (n_u as f64);
        let c = eval_c(u);
        let t_hat = unit(eval_dc(u))
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "canal curve tangent singular"))?;
        let n_rad = unit(cross(plane_n, t_hat))
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "canal normal singular"))?;
        let b_hat = unit(cross(t_hat, n_rad))
            .ok_or_else(|| refuse(RefusalKind::FrameSingular, "canal binormal singular"))?;
        frames.push((c, n_rad, b_hat, t_hat));
        let mut rv = Vec::with_capacity(ring_n);
        for ia in 0..ring_n {
            let alpha = std::f64::consts::TAU * (ia as f64) / (ring_n as f64);
            let (sa, ca) = alpha.sin_cos();
            rv.push(k.vertex(add(
                c,
                add(scale(n_rad, radius * ca), scale(b_hat, radius * sa)),
            )));
        }
        rings.push(rv);
    }

    let mut worst_eta = 0.0_f64;
    let quarter = std::f64::consts::FRAC_PI_2;
    let u_params: Vec<f64> = (0..=qs).map(|s| (s as f64) / (qs as f64)).collect();
    for iu in 0..n_u {
        let u0 = (iu as f64) / (n_u as f64);
        let u1 = ((iu + 1) as f64) / (n_u as f64);
        for q in 0..4 {
            let th0 = (q as f64) * quarter;
            let eval_uv = |s: f64, v: f64| -> P3 {
                let u = u0 + (u1 - u0) * v;
                let alpha = th0 + quarter * s;
                let c = eval_c(u);
                let t_hat = unit(eval_dc(u)).unwrap_or(frames[iu].3);
                let n_rad = unit(cross(plane_n, t_hat)).unwrap_or(frames[iu].1);
                let b_hat = unit(cross(t_hat, n_rad)).unwrap_or(frames[iu].2);
                let (sa, ca) = alpha.sin_cos();
                add(c, add(scale(n_rad, radius * ca), scale(b_hat, radius * sa)))
            };
            let (ku, kv, pts, wts, eta) = fit_cheb5_multispan_surface(eval_uv, 6, 1);
            worst_eta = worst_eta.max(eta);
            let mut verts = Vec::with_capacity(2 * qs + 2);
            let mut geoms = Vec::with_capacity(2 * qs + 2);
            let mut luv = Vec::with_capacity(2 * qs + 2);
            let i0 = q * qs;
            for s in 0..=qs {
                verts.push(rings[iu][(i0 + s) % ring_n]);
                geoms.push(if s == qs {
                    EdgeGeom::Spline
                } else {
                    EdgeGeom::Spline
                });
                luv.push([u_params[s], 0.0]);
            }
            for s in (0..=qs).rev() {
                verts.push(rings[iu + 1][(i0 + s) % ring_n]);
                geoms.push(EdgeGeom::Spline);
                luv.push([u_params[s], 1.0]);
            }
            let net = RationalNet::from_parts(5, 5, ku, kv, pts, wts, luv)
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "ball canal tube net"))?;
            k.face_with_net(&verts, &geoms, Some(net));
        }
    }

    let (c0, n0, b0, t0) = frames[0];
    emit_sphere_cap_hemisphere(&mut k, c0, n0, b0, t0, radius, &rings[0], true)?;
    let (c1, n1, b1, t1) = frames[n_u];
    emit_sphere_cap_hemisphere(&mut k, c1, n1, b1, t1, radius, &rings[n_u], false)?;

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(&mut grade, &mut residuals, tag, worst_eta, radius);
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

fn build_helical_coil_translation(
    origin: P3,
    axis: P3,
    start_vec: P3,
    helix_radius: f64,
    tube_radius: f64,
    pitch: f64,
    turn_rad: f64,
    _spherical_caps: bool,
    delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    let ax = unit(axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "coil axis"))?;
    let d_len = norm(delta);
    if !(d_len > 0.0
        && helix_radius > 0.0
        && tube_radius > 0.0
        && turn_rad.abs() > 0.0
        && pitch.is_finite())
    {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid helical coil translation",
        ));
    }
    let ez = scale(delta, 1.0 / d_len);
    let (ex, ey) = orthonormal_basis(ez)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "coil push basis"))?;
    let sv_perp = sub(start_vec, scale(ax, dot(start_vec, ax)));
    let e_r0 = unit(sv_perp).unwrap_or_else(|| {
        orthonormal_basis(ax)
            .map(|b| b.0)
            .unwrap_or([1.0, 0.0, 0.0])
    });
    let e_t0 = cross(ax, e_r0);

    let th_lo = 0.0_f64.min(turn_rad);
    let th_hi = 0.0_f64.max(turn_rad);
    let c3d = |th: f64| -> P3 {
        let (st, ct) = th.sin_cos();
        let z = pitch * (th / std::f64::consts::TAU);
        add(
            origin,
            add(
                scale(ax, z),
                add(
                    scale(e_r0, helix_radius * ct),
                    scale(e_t0, helix_radius * st),
                ),
            ),
        )
    };
    let dc3d = |th: f64| -> P3 {
        let (st, ct) = th.sin_cos();
        let dz = pitch / std::f64::consts::TAU;
        add(
            scale(ax, dz),
            add(
                scale(e_r0, -helix_radius * st),
                scale(e_t0, helix_radius * ct),
            ),
        )
    };
    let c2 = |th: f64| -> [f64; 2] {
        let p = sub(c3d(th), origin);
        [dot(p, ex), dot(p, ey)]
    };
    let dc2 = |th: f64| -> [f64; 2] {
        let dp = dc3d(th);
        [dot(dp, ex), dot(dp, ey)]
    };

    // Determine axial span along ez of initial + final coils.
    let mut s_lo = f64::INFINITY;
    let mut s_hi = f64::NEG_INFINITY;
    let n_z_samp = 256usize;
    for k in 0..=n_z_samp {
        let th = th_lo + (th_hi - th_lo) * (k as f64) / (n_z_samp as f64);
        let s_c = dot(sub(c3d(th), origin), ez);
        s_lo = s_lo.min(s_c - tube_radius);
        s_hi = s_hi.max(s_c + d_len + tube_radius);
    }

    let n_samp = ((turn_rad.abs() / std::f64::consts::TAU * 120.0).ceil() as usize).max(60);
    let off_pos = |th: f64| -> [f64; 2] {
        let c = c2(th);
        let d = dc2(th);
        let l = d[0].hypot(d[1]).max(TOL_DET_15);
        [
            c[0] + tube_radius * (-d[1] / l),
            c[1] + tube_radius * (d[0] / l),
        ]
    };
    let off_neg = |th: f64| -> [f64; 2] {
        let c = c2(th);
        let d = dc2(th);
        let l = d[0].hypot(d[1]).max(TOL_DET_15);
        [
            c[0] - tube_radius * (-d[1] / l),
            c[1] - tube_radius * (d[0] / l),
        ]
    };
    let cs = c2(th_lo);
    let dcs = dc2(th_lo);
    let a_s = dcs[1].atan2(dcs[0]);
    let cap_start =
        |a: f64| -> [f64; 2] { [cs[0] + tube_radius * a.cos(), cs[1] + tube_radius * a.sin()] };
    let ce = c2(th_hi);
    let dce = dc2(th_hi);
    let a_e = dce[1].atan2(dce[0]);
    let cap_end =
        |a: f64| -> [f64; 2] { [ce[0] + tube_radius * a.cos(), ce[1] + tube_radius * a.sin()] };

    let segs = [
        Curve2dSeg {
            eval: &off_pos,
            t0: th_lo,
            t1: th_hi,
            n_samp,
            extra_splits: Vec::new(),
        },
        Curve2dSeg {
            eval: &off_neg,
            t0: th_lo,
            t1: th_hi,
            n_samp,
            extra_splits: Vec::new(),
        },
        Curve2dSeg {
            eval: &cap_start,
            t0: a_s + std::f64::consts::FRAC_PI_2,
            t1: a_s + 1.5 * std::f64::consts::PI,
            n_samp: 24,
            extra_splits: Vec::new(),
        },
        Curve2dSeg {
            eval: &cap_end,
            t0: a_e - std::f64::consts::FRAC_PI_2,
            t1: a_e + std::f64::consts::FRAC_PI_2,
            n_samp: 24,
            extra_splits: Vec::new(),
        },
    ];

    let n_grid = (n_samp * 2).max(360);
    let th_grid: Vec<f64> = (0..=n_grid)
        .map(|i| th_lo + (th_hi - th_lo) * (i as f64) / (n_grid as f64))
        .collect();
    let pts_grid: Vec<[f64; 2]> = th_grid.iter().map(|&t| c2(t)).collect();
    let r2_limit = tube_radius * tube_radius;
    let r_pad2 = (tube_radius + 0.1 * helix_radius.max(tube_radius)).powi(2);
    let inside_fn = |x: f64, y: f64| -> bool {
        let mut best_i = 0usize;
        let mut best_d2 = f64::INFINITY;
        for (i, p) in pts_grid.iter().enumerate() {
            let d2 = (p[0] - x).powi(2) + (p[1] - y).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_i = i;
            }
        }
        if best_d2 <= r2_limit {
            return true;
        }
        if best_d2 > r_pad2 {
            return false;
        }
        let step = (th_hi - th_lo) / (n_grid as f64);
        let mut lo = (th_grid[best_i] - step).max(th_lo);
        let mut hi = (th_grid[best_i] + step).min(th_hi);
        let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
        let f = |t: f64| -> f64 {
            let p = c2(t);
            (p[0] - x).powi(2) + (p[1] - y).powi(2)
        };
        let mut c1 = hi - gr * (hi - lo);
        let mut d1 = lo + gr * (hi - lo);
        let mut fc = f(c1);
        let mut fd = f(d1);
        for _ in 0..32 {
            if fc < fd {
                hi = d1;
                d1 = c1;
                fd = fc;
                c1 = hi - gr * (hi - lo);
                fc = f(c1);
            } else {
                lo = c1;
                c1 = d1;
                fc = fd;
                d1 = lo + gr * (hi - lo);
                fd = f(d1);
            }
        }
        fc.min(fd) <= r2_limit
    };

    let scale = (helix_radius + tube_radius).max(TOL_REL_12);
    let loops = arrange_2d_loops(&segs, &inside_fn, scale)?;
    extrude_2d_loops_leaf(
        origin,
        ex,
        ey,
        ez,
        s_lo,
        s_hi,
        &segs,
        &loops,
        scale,
        "solid_sweep.helical_coil_translation",
    )
}

fn point_in_poly_2d(poly: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i][0];
        let yi = poly[i][1];
        let xj = poly[j][0];
        let yj = poly[j][1];
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn signed_dist_poly_2d(poly: &[[f64; 2]], x: f64, y: f64) -> f64 {
    let mut min_d2 = f64::INFINITY;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let abx = b[0] - a[0];
        let aby = b[1] - a[1];
        let l2 = abx * abx + aby * aby;
        let t = if l2 > TOL_ZERO_30 {
            (((x - a[0]) * abx + (y - a[1]) * aby) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dx = x - (a[0] + t * abx);
        let dy = y - (a[1] + t * aby);
        min_d2 = min_d2.min(dx * dx + dy * dy);
    }
    let d = min_d2.sqrt();
    if point_in_poly_2d(poly, x, y) { -d } else { d }
}

enum Planar2dMotion {
    DualRot {
        ca: [f64; 2],
        rate_a: f64,
        cb: [f64; 2],
        rate_b: f64,
        t_min: f64,
        t_max: f64,
    },
    RackRoll {
        c_axis: [f64; 2],
        slide_u: [f64; 2],
        pitch_r: f64,
        t_min: f64,
        t_max: f64,
    },
    Bezier2d {
        ctrl: [[f64; 2]; 4],
    },
}

#[inline]
fn eval_bezier_2d_frame(ctrl: &[[f64; 2]; 4], t: f64) -> ([f64; 2], [f64; 2], [f64; 2], f64) {
    let omt = 1.0 - t;
    let c = [
        omt * omt * omt * ctrl[0][0]
            + 3.0 * omt * omt * t * ctrl[1][0]
            + 3.0 * omt * t * t * ctrl[2][0]
            + t * t * t * ctrl[3][0],
        omt * omt * omt * ctrl[0][1]
            + 3.0 * omt * omt * t * ctrl[1][1]
            + 3.0 * omt * t * t * ctrl[2][1]
            + t * t * t * ctrl[3][1],
    ];
    let dp = [
        3.0 * (omt * omt * (ctrl[1][0] - ctrl[0][0])
            + 2.0 * omt * t * (ctrl[2][0] - ctrl[1][0])
            + t * t * (ctrl[3][0] - ctrl[2][0])),
        3.0 * (omt * omt * (ctrl[1][1] - ctrl[0][1])
            + 2.0 * omt * t * (ctrl[2][1] - ctrl[1][1])
            + t * t * (ctrl[3][1] - ctrl[2][1])),
    ];
    let ddp = [
        6.0 * (omt * (ctrl[2][0] - 2.0 * ctrl[1][0] + ctrl[0][0])
            + t * (ctrl[3][0] - 2.0 * ctrl[2][0] + ctrl[1][0])),
        6.0 * (omt * (ctrl[2][1] - 2.0 * ctrl[1][1] + ctrl[0][1])
            + t * (ctrl[3][1] - 2.0 * ctrl[2][1] + ctrl[1][1])),
    ];
    let sp = dp[0].hypot(dp[1]).max(TOL_ZERO_18);
    let tx = dp[0] / sp;
    let ty = dp[1] / sp;
    let nx = -ty;
    let ny = tx;
    let kap = (dp[0] * ddp[1] - dp[1] * ddp[0]) / (sp * sp * sp);
    (c, [tx, ty], [nx, ny], kap)
}

fn build_planar_2d_sweep_extrusion(
    origin_f: P3,
    ex: P3,
    ey: P3,
    ez: P3,
    z_lo: f64,
    z_hi: f64,
    poly_in: &[[f64; 2]],
    motion: Planar2dMotion,
) -> Result<SolidSweepOutput, Cause> {
    if poly_in.len() < 3 || !(z_hi > z_lo && z_lo.is_finite() && z_hi.is_finite()) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid 2d planar polygon sweep",
        ));
    }
    let mut area2 = 0.0_f64;
    for i in 0..poly_in.len() {
        let a = poly_in[i];
        let b = poly_in[(i + 1) % poly_in.len()];
        area2 += a[0] * b[1] - b[0] * a[1];
    }
    let mut poly = poly_in.to_vec();
    if area2 < 0.0 {
        poly.reverse();
    }
    let n_p = poly.len();
    let mut max_r = 0.0_f64;
    for p in &poly {
        max_r = max_r.max(p[0].hypot(p[1]));
    }

    let (t_min, t_max) = match &motion {
        Planar2dMotion::DualRot { t_min, t_max, .. }
        | Planar2dMotion::RackRoll { t_min, t_max, .. } => (*t_min, *t_max),
        Planar2dMotion::Bezier2d { .. } => (0.0, 1.0),
    };
    if !(t_max > t_min) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid planar 2d sweep interval",
        ));
    }

    let to_world = |qx: f64, qy: f64, t: f64| -> [f64; 2] {
        match &motion {
            Planar2dMotion::DualRot {
                ca,
                rate_a,
                cb,
                rate_b,
                ..
            } => {
                let (sa, ca_t) = (*rate_a * t).sin_cos();
                let dx = qx - ca[0];
                let dy = qy - ca[1];
                let px = ca[0] + ca_t * dx - sa * dy - cb[0];
                let py = ca[1] + sa * dx + ca_t * dy - cb[1];
                let (sb, cb_t) = (*rate_b * t).sin_cos();
                [cb[0] + cb_t * px - sb * py, cb[1] + sb * px + cb_t * py]
            }
            Planar2dMotion::RackRoll {
                c_axis,
                slide_u,
                pitch_r,
                ..
            } => {
                let (st, ct) = t.sin_cos();
                let dx = qx + *pitch_r * t * slide_u[0] - c_axis[0];
                let dy = qy + *pitch_r * t * slide_u[1] - c_axis[1];
                [c_axis[0] + ct * dx - st * dy, c_axis[1] + st * dx + ct * dy]
            }
            Planar2dMotion::Bezier2d { ctrl } => {
                let (c, t_dir, n_dir, _) = eval_bezier_2d_frame(ctrl, t);
                [
                    c[0] + qx * t_dir[0] + qy * n_dir[0],
                    c[1] + qx * t_dir[1] + qy * n_dir[1],
                ]
            }
        }
    };

    let from_world = |wx: f64, wy: f64, t: f64| -> [f64; 2] {
        match &motion {
            Planar2dMotion::DualRot {
                ca,
                rate_a,
                cb,
                rate_b,
                ..
            } => {
                let (sb, cb_t) = (-*rate_b * t).sin_cos();
                let dx = wx - cb[0];
                let dy = wy - cb[1];
                let px = cb[0] + cb_t * dx - sb * dy - ca[0];
                let py = cb[1] + sb * dx + cb_t * dy - ca[1];
                let (sa, ca_t) = (-*rate_a * t).sin_cos();
                [ca[0] + ca_t * px - sa * py, ca[1] + sa * px + ca_t * py]
            }
            Planar2dMotion::RackRoll {
                c_axis,
                slide_u,
                pitch_r,
                ..
            } => {
                let (st, ct) = (-t).sin_cos();
                let dx = wx - c_axis[0];
                let dy = wy - c_axis[1];
                [
                    c_axis[0] + ct * dx - st * dy - *pitch_r * t * slide_u[0],
                    c_axis[1] + st * dx + ct * dy - *pitch_r * t * slide_u[1],
                ]
            }
            Planar2dMotion::Bezier2d { ctrl } => {
                let (c, t_dir, n_dir, _) = eval_bezier_2d_frame(ctrl, t);
                let dx = wx - c[0];
                let dy = wy - c[1];
                [dx * t_dir[0] + dy * t_dir[1], dx * n_dir[0] + dy * n_dir[1]]
            }
        }
    };

    let omega_at = |t: f64| -> f64 {
        match &motion {
            Planar2dMotion::DualRot { rate_a, rate_b, .. } => *rate_a + *rate_b,
            Planar2dMotion::RackRoll { .. } => 1.0,
            Planar2dMotion::Bezier2d { ctrl } => eval_bezier_2d_frame(ctrl, t).3,
        }
    };

    let v_loc = |qx: f64, qy: f64, t: f64| -> [f64; 2] {
        match &motion {
            Planar2dMotion::DualRot {
                ca,
                rate_a,
                cb,
                rate_b,
                ..
            } => {
                let w = *rate_a + *rate_b;
                let jcx = -(ca[1] - cb[1]);
                let jcy = ca[0] - cb[0];
                let (sa, ca_t) = (-*rate_a * t).sin_cos();
                let rjx = ca_t * jcx - sa * jcy;
                let rjy = sa * jcx + ca_t * jcy;
                [
                    -w * (qy - ca[1]) + *rate_b * rjx,
                    w * (qx - ca[0]) + *rate_b * rjy,
                ]
            }
            Planar2dMotion::RackRoll {
                c_axis,
                slide_u,
                pitch_r,
                ..
            } => {
                let sx = qx + *pitch_r * t * slide_u[0] - c_axis[0];
                let sy = qy + *pitch_r * t * slide_u[1] - c_axis[1];
                [-sy + *pitch_r * slide_u[0], sx + *pitch_r * slide_u[1]]
            }
            Planar2dMotion::Bezier2d { ctrl } => {
                let (_, _, _, kap) = eval_bezier_2d_frame(ctrl, t);
                [1.0 - qy * kap, qx * kap]
            }
        }
    };

    let max_turn = match motion {
        Planar2dMotion::DualRot { rate_a, rate_b, .. } => {
            ((rate_a.abs() + rate_b.abs()) * (t_max - t_min)).max(1.0)
        }
        Planar2dMotion::RackRoll { .. } => (t_max - t_min).max(1.0),
        Planar2dMotion::Bezier2d { .. } => std::f64::consts::TAU,
    };
    let n_corner_samp = ((max_turn / std::f64::consts::TAU * 120.0).ceil() as usize).clamp(48, 360);
    let n_env_scan = (n_corner_samp * 2).max(240);

    // Prepare corner closures and extra split locations from side envelopes.
    let mut corner_fns: Vec<Box<dyn Fn(f64) -> [f64; 2] + '_>> = Vec::with_capacity(n_p);
    let mut corner_splits = vec![Vec::<f64>::new(); n_p];
    for k in 0..n_p {
        let pk = poly[k];
        corner_fns.push(Box::new(move |t: f64| to_world(pk[0], pk[1], t)));
    }

    struct EdgeEnvItem<'a> {
        fn_box: Box<dyn Fn(f64) -> [f64; 2] + 'a>,
        a: f64,
        b: f64,
        n_samp: usize,
    }
    let mut env_items: Vec<EdgeEnvItem<'_>> = Vec::new();
    let mut end_fns: Vec<Box<dyn Fn(f64) -> [f64; 2] + '_>> = Vec::new();

    for k in 0..n_p {
        let p0 = poly[k];
        let p1 = poly[(k + 1) % n_p];
        let ex_e = p1[0] - p0[0];
        let ey_e = p1[1] - p0[1];
        let elen = ex_e.hypot(ey_e);
        if elen <= TOL_REL_12 * max_r.max(1.0) {
            continue;
        }
        let ux = ex_e / elen;
        let uy = ey_e / elen;
        let nx = uy;
        let ny = -ux;
        let is_bezier = matches!(motion, Planar2dMotion::Bezier2d { .. });
        let omega_const = omega_at(0.5 * (t_min + t_max));
        if is_bezier && nx.abs() <= TOL_REL_12 {
            let s_const = p0[0] * ny - p0[1] * nx;
            if s_const >= 0.0 && s_const <= elen {
                let ns = n_corner_samp.clamp(8, 120);
                env_items.push(EdgeEnvItem {
                    fn_box: Box::new(move |t: f64| {
                        to_world(p0[0] + s_const * ux, p0[1] + s_const * uy, t)
                    }),
                    a: t_min,
                    b: t_max,
                    n_samp: ns,
                });
            }
        } else if is_bezier || omega_const.abs() > TOL_REL_12 {
            let s_of_t = move |t: f64| -> f64 {
                if is_bezier {
                    let kap = omega_at(t);
                    (p0[0] * ny - p0[1] * nx) + nx / kap
                } else {
                    let v = v_loc(p0[0], p0[1], t);
                    (v[0] * nx + v[1] * ny) / omega_const
                }
            };
            let phi_at_bound = move |t: f64, bound: f64| -> f64 {
                if is_bezier {
                    nx + omega_at(t) * ((p0[0] * ny - p0[1] * nx) - bound)
                } else {
                    let v = v_loc(p0[0], p0[1], t);
                    (v[0] * nx + v[1] * ny) - omega_const * bound
                }
            };
            let mut events = Vec::new();
            for &(bound, c_idx) in &[(0.0, k), (elen, (k + 1) % n_p)] {
                let mut v_prev = phi_at_bound(t_min, bound);
                for idx_t in 0..n_env_scan {
                    let ta = t_min + (t_max - t_min) * (idx_t as f64) / (n_env_scan as f64);
                    let tb = t_min + (t_max - t_min) * ((idx_t + 1) as f64) / (n_env_scan as f64);
                    let v_next = phi_at_bound(tb, bound);
                    if (v_prev * v_next) <= 0.0 && (v_prev != 0.0 || v_next != 0.0) {
                        let mut la = ta;
                        let mut lb = tb;
                        for _ in 0..42 {
                            let lm = 0.5 * (la + lb);
                            if phi_at_bound(la, bound) * phi_at_bound(lm, bound) <= 0.0 {
                                lb = lm;
                            } else {
                                la = lm;
                            }
                        }
                        let tr = 0.5 * (la + lb);
                        events.push(tr);
                        corner_splits[c_idx].push(tr);
                    }
                    v_prev = v_next;
                }
            }
            events.sort_by(|a, b| a.total_cmp(b));
            let mut knots = Vec::with_capacity(events.len() + 2);
            knots.push(t_min);
            for tr in events {
                if tr - knots.last().copied().unwrap_or(t_min) > TOL_REL_9 * (t_max - t_min) {
                    knots.push(tr);
                }
            }
            if t_max - knots.last().copied().unwrap_or(t_min) > TOL_REL_9 * (t_max - t_min) {
                knots.push(t_max);
            } else if let Some(last) = knots.last_mut() {
                *last = t_max;
            }
            for w in knots.windows(2) {
                let (a, b) = (w[0], w[1]);
                let tm = 0.5 * (a + b);
                if omega_at(tm).abs() <= TOL_REL_10 {
                    continue;
                }
                let sm = s_of_t(tm);
                if sm >= 0.0 && sm <= elen {
                    let ns = (((n_corner_samp as f64) * (b - a) / (t_max - t_min)).ceil() as usize)
                        .clamp(8, 120);
                    env_items.push(EdgeEnvItem {
                        fn_box: Box::new(move |t: f64| {
                            let s = s_of_t(t);
                            to_world(p0[0] + s * ux, p0[1] + s * uy, t)
                        }),
                        a,
                        b,
                        n_samp: ns,
                    });
                }
            }
        }
        for &t_end in &[t_min, t_max] {
            end_fns.push(Box::new(move |u: f64| {
                to_world(p0[0] + u * ex_e, p0[1] + u * ey_e, t_end)
            }));
        }
    }

    let mut segs: Vec<Curve2dSeg<'_>> =
        Vec::with_capacity(corner_fns.len() + env_items.len() + end_fns.len());
    for (k, cf) in corner_fns.iter().enumerate() {
        segs.push(Curve2dSeg {
            eval: cf.as_ref(),
            t0: t_min,
            t1: t_max,
            n_samp: n_corner_samp,
            extra_splits: corner_splits[k].clone(),
        });
    }
    for item in &env_items {
        segs.push(Curve2dSeg {
            eval: item.fn_box.as_ref(),
            t0: item.a,
            t1: item.b,
            n_samp: item.n_samp,
            extra_splits: Vec::new(),
        });
    }
    for ef in &end_fns {
        segs.push(Curve2dSeg {
            eval: ef.as_ref(),
            t0: 0.0,
            t1: 1.0,
            n_samp: 8,
            extra_splits: Vec::new(),
        });
    }

    let n_oracle = (n_corner_samp * 2).max(360);
    let t_grid: Vec<f64> = (0..=n_oracle)
        .map(|i| t_min + (t_max - t_min) * (i as f64) / (n_oracle as f64))
        .collect();
    let step_t = (t_max - t_min) / (n_oracle as f64);
    let scale = max_r.max(1.0);
    let inside_fn = |x: f64, y: f64| -> bool {
        let mut best_i = 0usize;
        let mut best_d = f64::INFINITY;
        for (i, &t) in t_grid.iter().enumerate() {
            let q = from_world(x, y, t);
            let d = signed_dist_poly_2d(&poly, q[0], q[1]);
            if d <= 0.0 {
                return true;
            }
            if d < best_d {
                best_d = d;
                best_i = i;
            }
        }
        if best_d > 0.25 * scale {
            return false;
        }
        let mut lo = (t_grid[best_i] - step_t).max(t_min);
        let mut hi = (t_grid[best_i] + step_t).min(t_max);
        let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
        let f = |t: f64| -> f64 {
            let q = from_world(x, y, t);
            signed_dist_poly_2d(&poly, q[0], q[1])
        };
        let mut c1 = hi - gr * (hi - lo);
        let mut d1 = lo + gr * (hi - lo);
        let mut fc = f(c1);
        let mut fd = f(d1);
        for _ in 0..32 {
            if fc < fd {
                hi = d1;
                d1 = c1;
                fd = fc;
                c1 = hi - gr * (hi - lo);
                fc = f(c1);
            } else {
                lo = c1;
                c1 = d1;
                fc = fd;
                d1 = lo + gr * (hi - lo);
                fd = f(d1);
            }
        }
        fc.min(fd) <= 0.0
    };

    let loops = arrange_2d_loops(&segs, &inside_fn, scale)?;
    extrude_2d_loops_leaf(
        origin_f,
        ex,
        ey,
        ez,
        z_lo,
        z_hi,
        &segs,
        &loops,
        scale,
        "solid_sweep.planar_2d_sweep",
    )
}

fn build_upright_bull_nose_bezier_sweep(
    segs_m: &[MeridianSeg],
    r_orig: P3,
    r_ax: P3,
    ctrl: &[P3],
    up: P3,
) -> Result<SolidSweepOutput, Cause> {
    if ctrl.len() != 4 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "bull-nose bezier requires 4 cubic control points",
        ));
    }
    let uz = unit(up).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier up axis"))?;
    let ax = unit(r_ax).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bull-nose axis"))?;
    if norm(cross(ax, uz)) > TOL_REL_8 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "curved spline path requires upright revolved tool",
        ));
    }
    let orient_s = if dot(ax, uz) >= 0.0 { 1.0 } else { -1.0 };
    // Extract flat bottom radius r0, corner radius rc, outer radius r1 = r0 + rc, z_bot, z_top.
    let mut r_flat = None;
    let mut corner_r = None;
    let mut r_outer = None;
    let mut z_bot = f64::INFINITY;
    let mut z_top = f64::NEG_INFINITY;
    for seg in segs_m {
        match *seg {
            MeridianSeg::Line { r0, z0, r1, z1 } => {
                let wz0 = dot(sub(r_orig, ctrl[0]), uz) + orient_s * z0;
                let wz1 = dot(sub(r_orig, ctrl[0]), uz) + orient_s * z1;
                z_bot = z_bot.min(wz0).min(wz1);
                z_top = z_top.max(wz0).max(wz1);
                if (z1 - z0).abs() <= TOL_REL_12 * (r0.max(r1) + 1.0) && r0.min(r1) <= TOL_REL_12 {
                    r_flat = Some(r_flat.unwrap_or(0.0_f64).max(r0.max(r1)));
                } else if (r1 - r0).abs() <= TOL_REL_12 * (r0 + 1.0) && r0 > TOL_REL_12 {
                    r_outer = Some(r0);
                }
            }
            MeridianSeg::Arc { radius, .. } => {
                corner_r = Some(radius);
            }
            MeridianSeg::Ellipse { .. } => {}
        }
    }
    let (r0, rc, r1) = match (r_flat, corner_r, r_outer) {
        (Some(a), Some(b), Some(c)) if (a + b - c).abs() <= TOL_REL_6 * c && b > 0.0 => (a, b, c),
        _ => {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "only upright bull-nose profile supported for looping spline",
            ));
        }
    };

    let (ex, ey) = orthonormal_basis(uz)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier plane basis"))?;
    let c0 = ctrl[0];
    let p_ctrl: [P3; 4] = [ctrl[0], ctrl[1], ctrl[2], ctrl[3]];
    let bez2 = |t: f64| -> [f64; 2] {
        let p = sub(eval_cubic_bezier_3d(&p_ctrl, t), c0);
        [dot(p, ex), dot(p, ey)]
    };
    let dbez2 = |t: f64| -> [f64; 2] {
        let dp = d_cubic_bezier_3d(&p_ctrl, t);
        [dot(dp, ex), dot(dp, ey)]
    };

    let n_grid = 1000usize;
    let cg: Vec<[f64; 2]> = (0..=n_grid)
        .map(|i| bez2((i as f64) / (n_grid as f64)))
        .collect();
    let true_dist_t = |x: f64, y: f64| -> (f64, f64) {
        let mut best_i = 0usize;
        let mut best_d2 = f64::INFINITY;
        for (i, p) in cg.iter().enumerate() {
            let d2 = (p[0] - x).powi(2) + (p[1] - y).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_i = i;
            }
        }
        let h = 1.0 / (n_grid as f64);
        let mut lo = ((best_i as f64) * h - h).max(0.0);
        let mut hi = ((best_i as f64) * h + h).min(1.0);
        let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
        let f = |t: f64| -> f64 {
            let p = bez2(t);
            (p[0] - x).powi(2) + (p[1] - y).powi(2)
        };
        let mut c1 = hi - gr * (hi - lo);
        let mut d1 = lo + gr * (hi - lo);
        let mut fc = f(c1);
        let mut fd = f(d1);
        for _ in 0..32 {
            if fc < fd {
                hi = d1;
                d1 = c1;
                fd = fc;
                c1 = hi - gr * (hi - lo);
                fc = f(c1);
            } else {
                lo = c1;
                c1 = d1;
                fc = fd;
                d1 = lo + gr * (hi - lo);
                fd = f(d1);
            }
        }
        (fc.min(fd).sqrt(), 0.5 * (lo + hi))
    };

    let build_level =
        |rad: f64| -> Result<(Vec<Loop2d>, Vec<Box<dyn Fn(f64) -> [f64; 2]>>), Cause> {
            let off_pos = move |t: f64| -> [f64; 2] {
                let c = bez2(t);
                let d = dbez2(t);
                let l = d[0].hypot(d[1]).max(TOL_DET_15);
                [c[0] + rad * (-d[1] / l), c[1] + rad * (d[0] / l)]
            };
            let off_neg = move |t: f64| -> [f64; 2] {
                let c = bez2(t);
                let d = dbez2(t);
                let l = d[0].hypot(d[1]).max(TOL_DET_15);
                [c[0] - rad * (-d[1] / l), c[1] - rad * (d[0] / l)]
            };
            let p0 = bez2(0.0);
            let dp0 = dbez2(0.0);
            let a0 = dp0[1].atan2(dp0[0]);
            let cap0 = move |a: f64| -> [f64; 2] { [p0[0] + rad * a.cos(), p0[1] + rad * a.sin()] };
            let p1 = bez2(1.0);
            let dp1 = dbez2(1.0);
            let a1 = dp1[1].atan2(dp1[0]);
            let cap1 = move |a: f64| -> [f64; 2] { [p1[0] + rad * a.cos(), p1[1] + rad * a.sin()] };
            let fns: Vec<Box<dyn Fn(f64) -> [f64; 2]>> = vec![
                Box::new(off_pos),
                Box::new(off_neg),
                Box::new(cap0),
                Box::new(cap1),
            ];
            let segs = [
                Curve2dSeg {
                    eval: fns[0].as_ref(),
                    t0: 0.0,
                    t1: 1.0,
                    n_samp: 200,
                    extra_splits: Vec::new(),
                },
                Curve2dSeg {
                    eval: fns[1].as_ref(),
                    t0: 0.0,
                    t1: 1.0,
                    n_samp: 200,
                    extra_splits: Vec::new(),
                },
                Curve2dSeg {
                    eval: fns[2].as_ref(),
                    t0: a0 + std::f64::consts::FRAC_PI_2,
                    t1: a0 + 1.5 * std::f64::consts::PI,
                    n_samp: 32,
                    extra_splits: Vec::new(),
                },
                Curve2dSeg {
                    eval: fns[3].as_ref(),
                    t0: a1 - std::f64::consts::FRAC_PI_2,
                    t1: a1 + std::f64::consts::FRAC_PI_2,
                    n_samp: 32,
                    extra_splits: Vec::new(),
                },
            ];
            let inside_fn = |x: f64, y: f64| -> bool { true_dist_t(x, y).0 <= rad };
            let loops = arrange_2d_loops(&segs, &inside_fn, rad.max(1.0))?;
            Ok((loops, fns))
        };

    let (loops_top, _) = build_level(r1)?;
    let (loops_bot, _) = build_level(r0)?;
    let outer_top = loops_top
        .iter()
        .find(|l| l.signed_area > 0.0)
        .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "no outer R1 loop"))?;
    let outer_bot = loops_bot
        .iter()
        .find(|l| l.signed_area > 0.0)
        .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "no outer R0 loop"))?;
    if outer_top.segs.len() != outer_bot.segs.len() {
        return Err(refuse(
            RefusalKind::NotBuilt {
                link: "R3-split".into(),
            },
            "mismatched outer R0/R1 loop segment counts",
        ));
    }

    let z_mid = z_bot + rc;
    let to_3d = |xy: [f64; 2], z: f64| -> P3 {
        add(
            c0,
            add(scale(ex, xy[0]), add(scale(ey, xy[1]), scale(uz, z))),
        )
    };
    let ray_of = |src: usize, u: f64| -> ([f64; 2], [f64; 2]) {
        match src {
            0 => {
                let c = bez2(u);
                let d = dbez2(u);
                let l = d[0].hypot(d[1]).max(TOL_DET_15);
                (c, [-d[1] / l, d[0] / l])
            }
            1 => {
                let c = bez2(u);
                let d = dbez2(u);
                let l = d[0].hypot(d[1]).max(TOL_DET_15);
                (c, [d[1] / l, -d[0] / l])
            }
            2 => (bez2(0.0), [u.cos(), u.sin()]),
            _ => (bez2(1.0), [u.cos(), u.sin()]),
        }
    };

    let m_seg = outer_top.segs.len();
    let nv_bevel = 6usize;
    let mut miter_rows: Vec<Vec<(f64, f64)>> = Vec::with_capacity(m_seg);
    let mut k = AuthoredK::default();
    let mut worst_eta = 0.0_f64;
    let mut corner_bot_v = Vec::with_capacity(m_seg);
    let mut corner_bot_p = Vec::with_capacity(m_seg);
    let mut corner_mid_v = Vec::with_capacity(m_seg);
    let mut corner_top_v = Vec::with_capacity(m_seg);
    let mut corner_top_p = Vec::with_capacity(m_seg);

    for idx in 0..m_seg {
        let prev = (idx + m_seg - 1) % m_seg;
        let sb_prev = &outer_bot.segs[prev];
        let sb_cur = &outer_bot.segs[idx];
        let st_prev = &outer_top.segs[prev];
        let st_cur = &outer_top.segs[idx];

        let p_b = to_3d(sb_cur.p0, z_bot);
        let p_m = to_3d(st_cur.p0, z_mid);
        let p_t = to_3d(st_cur.p0, z_top);
        corner_bot_v.push(k.vertex(p_b));
        corner_bot_p.push(p_b);
        corner_mid_v.push(k.vertex(p_m));
        corner_top_v.push(k.vertex(p_t));
        corner_top_p.push(p_t);

        let mut row = Vec::with_capacity(nv_bevel + 1);
        let mut ua = sb_prev.u1;
        let mut ub = sb_cur.u0;
        row.push((ua, ub));
        let same_corner =
            (sb_prev.p1[0] - st_prev.p1[0]).hypot(sb_prev.p1[1] - st_prev.p1[1]) > TOL_REL_5 * rc;
        for j in 1..nv_bevel {
            let phi = std::f64::consts::FRAC_PI_2 * (j as f64) / (nv_bevel as f64);
            let rad = r0 + rc * phi.sin();
            if same_corner && sb_prev.src_idx != sb_cur.src_idx {
                let fa = |t: f64| -> [f64; 2] {
                    let (b, n) = ray_of(sb_prev.src_idx, t);
                    [b[0] + rad * n[0], b[1] + rad * n[1]]
                };
                let fb = |t: f64| -> [f64; 2] {
                    let (b, n) = ray_of(sb_cur.src_idx, t);
                    [b[0] + rad * n[0], b[1] + rad * n[1]]
                };
                let lo_a = sb_prev.u0.min(st_prev.u1).min(ua);
                let hi_a = sb_prev.u1.max(st_prev.u1).max(ua);
                let lo_b = sb_cur.u0.min(st_cur.u0).min(ub);
                let hi_b = sb_cur.u1.max(st_cur.u0).max(ub);
                if let Some((na, nb)) =
                    newton_2d_cross(&fa, ua, lo_a, hi_a, &fb, ub, lo_b, hi_b, rad)
                {
                    ua = na;
                    ub = nb;
                }
            } else {
                let frac = (j as f64) / (nv_bevel as f64);
                ua = sb_prev.u1 + frac * (st_prev.u1 - sb_prev.u1);
                ub = sb_cur.u0 + frac * (st_cur.u0 - sb_cur.u0);
            }
            row.push((ua, ub));
        }
        row.push((st_prev.u1, st_cur.u0));
        miter_rows.push(row);
    }

    // Emit outer quarter-torus bevel + outer vertical wall (matched span subdivisions!)
    let mut bot_cap_verts = Vec::new();
    let mut bot_cap_pts = Vec::new();
    let mut top_cap_verts = Vec::new();
    let mut top_cap_pts = Vec::new();
    for idx in 0..m_seg {
        let inext = (idx + 1) % m_seg;
        let sb = &outer_bot.segs[idx];
        let st = &outer_top.segs[idx];
        let n_u = (sb.n_sub / 4).clamp(4, 24);
        let row_l = &miter_rows[idx];
        let row_r = &miter_rows[inext];
        // Precompute interpolated parameter paths u_left(phi), u_right(phi) on 0..=nv_bevel
        let mut ul_pts = Vec::with_capacity(nv_bevel + 1);
        let mut ur_pts = Vec::with_capacity(nv_bevel + 1);
        for j in 0..=nv_bevel {
            ul_pts.push(row_l[j].1);
            ur_pts.push(row_r[j].0);
        }
        // Build shared vertices across the u_spans for bot, mid, and top so walls + caps share every edge!
        let mut span_bot = Vec::with_capacity(n_u + 1);
        let mut span_bot_p = Vec::with_capacity(n_u + 1);
        let mut span_mid = Vec::with_capacity(n_u + 1);
        let mut span_top = Vec::with_capacity(n_u + 1);
        let mut span_top_p = Vec::with_capacity(n_u + 1);
        span_bot.push(corner_bot_v[idx]);
        span_bot_p.push(corner_bot_p[idx]);
        span_mid.push(corner_mid_v[idx]);
        span_top.push(corner_top_v[idx]);
        span_top_p.push(corner_top_p[idx]);
        for s in 1..n_u {
            let f = (s as f64) / (n_u as f64);
            let ub = sb.u0 + f * (sb.u1 - sb.u0);
            let ut = st.u0 + f * (st.u1 - st.u0);
            let (bb, nb) = ray_of(sb.src_idx, ub);
            let (bt, nt) = ray_of(st.src_idx, ut);
            let pb = to_3d([bb[0] + r0 * nb[0], bb[1] + r0 * nb[1]], z_bot);
            let pm = to_3d([bt[0] + r1 * nt[0], bt[1] + r1 * nt[1]], z_mid);
            let pt = to_3d([bt[0] + r1 * nt[0], bt[1] + r1 * nt[1]], z_top);
            span_bot.push(k.vertex(pb));
            span_bot_p.push(pb);
            span_mid.push(k.vertex(pm));
            span_top.push(k.vertex(pt));
            span_top_p.push(pt);
        }
        span_bot.push(corner_bot_v[inext]);
        span_bot_p.push(corner_bot_p[inext]);
        span_mid.push(corner_mid_v[inext]);
        span_top.push(corner_top_v[inext]);
        span_top_p.push(corner_top_p[inext]);

        for s in 0..n_u {
            bot_cap_verts.push(span_bot[s]);
            bot_cap_pts.push(span_bot_p[s]);
            top_cap_verts.push(span_top[s]);
            top_cap_pts.push(span_top_p[s]);
            let f0 = (s as f64) / (n_u as f64);
            let f1 = ((s + 1) as f64) / (n_u as f64);
            // Vertical wall span
            let eval_wall_u = |t: f64| -> P3 {
                let f = f0 + (f1 - f0) * t;
                let ut = st.u0 + f * (st.u1 - st.u0);
                let (bt, nt) = ray_of(st.src_idx, ut);
                to_3d([bt[0] + r1 * nt[0], bt[1] + r1 * nt[1]], z_mid)
            };
            let (w_pts, w_wts, eta_w) =
                fit_cheb5_1_ruled_wall(&eval_wall_u, scale(uz, z_top - z_mid));
            worst_eta = worst_eta.max(eta_w);
            let w_net = RationalNet::from_parts(
                5,
                1,
                bezier_knots(5),
                bezier_knots(1),
                w_pts,
                w_wts,
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "bull-nose outer wall net"))?;
            k.face_with_net(
                &[span_mid[s], span_mid[s + 1], span_top[s + 1], span_top[s]],
                &[
                    EdgeGeom::Spline,
                    EdgeGeom::Line,
                    EdgeGeom::Spline,
                    EdgeGeom::Line,
                ],
                Some(w_net),
            );
        }

        // Bevel patch across entire segment (if interior spans exist, connect left miter edge and right miter edge cleanly by keeping mid/bot vertices!)
        // Subdivide into `n_u` u-patches with shared vertical seam vertices on intermediate u-lines so every edge is 1:1!
        let mut bevel_cols: Vec<Vec<usize>> = Vec::with_capacity(n_u + 1);
        for s in 0..=n_u {
            bevel_cols.push(vec![span_bot[s], span_mid[s]]);
        }
        for s in 0..n_u {
            let f0 = (s as f64) / (n_u as f64);
            let f1 = ((s + 1) as f64) / (n_u as f64);
            let eval_bevel = |u_frac: f64, v_frac: f64| -> P3 {
                let f = f0 + (f1 - f0) * u_frac;
                let phi = std::f64::consts::FRAC_PI_2 * v_frac;
                // Interpolate ul(phi) and ur(phi) piecewise linearly along nv_bevel exact miter samples
                let vf = v_frac.clamp(0.0, 1.0) * (nv_bevel as f64);
                let j0 = (vf.floor() as usize).min(nv_bevel - 1);
                let alpha = vf - (j0 as f64);
                let ua = ul_pts[j0] + alpha * (ul_pts[j0 + 1] - ul_pts[j0]);
                let ub = ur_pts[j0] + alpha * (ur_pts[j0 + 1] - ur_pts[j0]);
                let u_param = ua + f * (ub - ua);
                let (b, n) = ray_of(sb.src_idx, u_param);
                let rad = r0 + rc * phi.sin();
                let z = z_bot + rc * (1.0 - phi.cos());
                to_3d([b[0] + rad * n[0], b[1] + rad * n[1]], z)
            };
            let (ku, kv, b_pts, b_wts, eta_b) =
                fit_cheb5_multispan_surface(eval_bevel, 1, nv_bevel);
            worst_eta = worst_eta.max(eta_b);
            let b_net = RationalNet::from_parts(
                5,
                5,
                ku,
                kv,
                b_pts,
                b_wts,
                vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "bull-nose bevel net"))?;
            k.face_with_net(
                &[
                    bevel_cols[s][0],
                    bevel_cols[s + 1][0],
                    bevel_cols[s + 1][1],
                    bevel_cols[s][1],
                ],
                &[
                    EdgeGeom::Spline,
                    EdgeGeom::Spline,
                    EdgeGeom::Spline,
                    EdgeGeom::Spline,
                ],
                Some(b_net),
            );
        }
    }
    let bot_rev: Vec<usize> = bot_cap_verts.iter().copied().rev().collect();
    let bot_rev_pts: Vec<P3> = bot_cap_pts.iter().copied().rev().collect();
    emit_planar_spline_face(
        &mut k,
        &bot_rev,
        &bot_rev_pts,
        &vec![EdgeGeom::Spline; bot_rev.len()],
    )?;
    emit_planar_spline_face(
        &mut k,
        &top_cap_verts,
        &top_cap_pts,
        &vec![EdgeGeom::Spline; top_cap_verts.len()],
    )?;
    let outer_groove = finalize_authored_k(k)?;

    // Build any interior island pillars (negative-area loops at R0) and subtract cleanly from OuterGroove!
    let mut islands = Vec::new();
    for hole_lp in loops_bot.iter().filter(|l| l.signed_area < 0.0) {
        if hole_lp.segs.len() != 1 {
            return Err(refuse(
                RefusalKind::NotBuilt {
                    link: "R3-split".into(),
                },
                "multi-segment inner island bevel requires general medial graph",
            ));
        }
        let seg = &hole_lp.segs[0];
        let ua = seg.u0.min(seg.u1);
        let ub = seg.u0.max(seg.u1);
        let island_dmax = |t: f64| -> (f64, P3, f64) {
            let (b, n) = ray_of(seg.src_idx, t);
            let mut lo = r0;
            let mut hi = r1;
            if true_dist_t(b[0] + hi * n[0], b[1] + hi * n[1]).0 >= hi - TOL_REL_10 * rc {
                let p_m = to_3d([b[0] + hi * n[0], b[1] + hi * n[1]], z_mid);
                return (hi, p_m, 0.5);
            }
            for _ in 0..48 {
                let mid = 0.5 * (lo + hi);
                if true_dist_t(b[0] + mid * n[0], b[1] + mid * n[1]).0 >= mid - TOL_REL_11 * rc {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let dm = 0.5 * (lo + hi);
            let phi_m = ((dm - r0) / rc).clamp(0.0, 1.0).asin();
            let z = z_bot + rc * (1.0 - phi_m.cos());
            let q = [b[0] + dm * n[0], b[1] + dm * n[1]];
            let (_, t_other) = true_dist_t(
                b[0] + (dm + TOL_REL_5 * rc) * n[0],
                b[1] + (dm + TOL_REL_5 * rc) * n[1],
            );
            (dm, to_3d(q, z), t_other)
        };

        // Trace t_other(t) across [ua, ub] to locate the triple junction and fold cusps!
        let n_scan = 200usize;
        let ts: Vec<f64> = (0..=n_scan)
            .map(|i| ua + (ub - ua) * (i as f64) / (n_scan as f64))
            .collect();
        let data: Vec<(f64, P3, f64)> = ts.iter().map(|&t| island_dmax(t)).collect();
        // Find max jump in t_other (triple junction on right side `t < mid` & left side `t > mid`)
        let mid_t = 0.5 * (ua + ub);
        let mut t_trip_l = ua;
        let mut best_jmp_l = 0.0_f64;
        for i in 1..(n_scan / 2) {
            let jmp = (data[i].2 - data[i - 1].2).abs();
            if jmp > best_jmp_l {
                best_jmp_l = jmp;
                t_trip_l = 0.5 * (ts[i - 1] + ts[i]);
            }
        }
        let mut t_trip_r = ub;
        let mut best_jmp_r = 0.0_f64;
        for i in (n_scan / 2 + 1)..n_scan {
            let jmp = (data[i].2 - data[i - 1].2).abs();
            if jmp > best_jmp_r {
                best_jmp_r = jmp;
                t_trip_r = 0.5 * (ts[i - 1] + ts[i]);
            }
        }
        // Bisect triple junction on left & right accurately:
        let refine_trip = |t_lo_in: f64, t_hi_in: f64, expect_jump_side: bool| -> f64 {
            let mut a = t_lo_in;
            let mut b = t_hi_in;
            let side0 = island_dmax(a).2 > mid_t;
            for _ in 0..36 {
                let m = 0.5 * (a + b);
                if (island_dmax(m).2 > mid_t) == side0 {
                    a = m;
                } else {
                    b = m;
                }
            }
            let _ = expect_jump_side;
            0.5 * (a + b)
        };
        let dt_s = (ub - ua) / (n_scan as f64);
        let t_tr1 = refine_trip(
            (t_trip_l - dt_s).max(ua),
            (t_trip_l + dt_s).min(mid_t),
            true,
        );
        let t_tr2 = refine_trip(
            (t_trip_r - dt_s).max(mid_t),
            (t_trip_r + dt_s).min(ub),
            false,
        );

        // Find fold cusp (minimum dmax) in [t_tr1, mid_t] and [mid_t, t_tr2]:
        let min_dmax_in = |a_in: f64, b_in: f64| -> f64 {
            let mut a = a_in;
            let mut b = b_in;
            let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
            let mut c1 = b - gr * (b - a);
            let mut d1 = a + gr * (b - a);
            let mut fc = island_dmax(c1).0;
            let mut fd = island_dmax(d1).0;
            for _ in 0..32 {
                if fc < fd {
                    b = d1;
                    d1 = c1;
                    fd = fc;
                    c1 = b - gr * (b - a);
                    fc = island_dmax(c1).0;
                } else {
                    a = c1;
                    c1 = d1;
                    fc = fd;
                    d1 = a + gr * (b - a);
                    fd = island_dmax(d1).0;
                }
            }
            0.5 * (a + b)
        };
        let t_cusp1 = min_dmax_in(t_tr1 + TOL_REL_4, mid_t - TOL_REL_4);
        let t_cusp2 = min_dmax_in(mid_t + TOL_REL_4, t_tr2 - TOL_REL_4);

        let mut ki = AuthoredK::default();
        let z_skirt = z_bot - 0.2 * rc;
        let p_pinch = to_3d(
            {
                let (b, n) = ray_of(seg.src_idx, ua);
                [b[0] + r0 * n[0], b[1] + r0 * n[1]]
            },
            z_bot,
        );
        let v_pinch_top = ki.vertex(p_pinch);
        let p_pinch_sk = add(p_pinch, scale(uz, -0.2 * rc));
        let v_pinch_sk = ki.vertex(p_pinch_sk);
        let (_, p_trip, _) = island_dmax(t_tr1);
        let v_trip = ki.vertex(p_trip);
        let (_, p_cusp1, _) = island_dmax(t_cusp1);
        let v_cusp1 = ki.vertex(p_cusp1);
        let (_, p_cusp2, _) = island_dmax(t_cusp2);
        let v_cusp2 = ki.vertex(p_cusp2);

        let base_pt = |t: f64, z: f64| -> P3 {
            let (b, n) = ray_of(seg.src_idx, t);
            to_3d([b[0] + r0 * n[0], b[1] + r0 * n[1]], z)
        };
        let v_tr1_b = ki.vertex(base_pt(t_tr1, z_bot));
        let v_c1_b = ki.vertex(base_pt(t_cusp1, z_bot));
        let v_mid_b = ki.vertex(base_pt(mid_t, z_bot));
        let v_c2_b = ki.vertex(base_pt(t_cusp2, z_bot));
        let v_tr2_b = ki.vertex(base_pt(t_tr2, z_bot));
        let p_tr1_s = base_pt(t_tr1, z_skirt);
        let p_c1_s = base_pt(t_cusp1, z_skirt);
        let p_mid_s = base_pt(mid_t, z_skirt);
        let p_c2_s = base_pt(t_cusp2, z_skirt);
        let p_tr2_s = base_pt(t_tr2, z_skirt);
        let v_tr1_s = ki.vertex(p_tr1_s);
        let v_c1_s = ki.vertex(p_c1_s);
        let v_mid_s = ki.vertex(p_mid_s);
        let v_c2_s = ki.vertex(p_c2_s);
        let v_tr2_s = ki.vertex(p_tr2_s);

        // Vertical skirt faces along [ua -> t_tr1 -> t_cusp1 -> mid_t -> t_cusp2 -> t_tr2 -> ub] (CW seen from top => island exterior!)
        let sk_knots = [
            (
                ua,
                t_tr1,
                v_pinch_sk,
                v_tr1_s,
                v_pinch_top,
                v_tr1_b,
                p_pinch_sk,
            ),
            (t_tr1, t_cusp1, v_tr1_s, v_c1_s, v_tr1_b, v_c1_b, p_tr1_s),
            (t_cusp1, mid_t, v_c1_s, v_mid_s, v_c1_b, v_mid_b, p_c1_s),
            (mid_t, t_cusp2, v_mid_s, v_c2_s, v_mid_b, v_c2_b, p_mid_s),
            (t_cusp2, t_tr2, v_c2_s, v_tr2_s, v_c2_b, v_tr2_b, p_c2_s),
            (
                t_tr2,
                ub,
                v_tr2_s,
                v_pinch_sk,
                v_tr2_b,
                v_pinch_top,
                p_tr2_s,
            ),
        ];
        // Note: hole_lp has interior of island on RIGHT of ua->ub, so outward normal of island goes RIGHT!
        // Thus CW loop `[t_0 -> t_1]` has outward normal when wall vertices are `[s_1, s_0, b_0, b_1]`? Check:
        // Wait: loop_lp runs ua -> ub with island interior on RIGHT (Wait: for CW loop, right-hand interior = CW, so `[ua -> ub]` has island on RIGHT, outward of island = LEFT -> `tan x (+z)` points OUTWARD when moving `ua -> ub` (`[sk0 -> sk1 -> b1 -> b0]`)!).
        let mut sk_bot_verts = Vec::new();
        let mut sk_bot_pts = Vec::new();
        let mut top_rows: Vec<Vec<usize>> = Vec::with_capacity(6);
        for &(ta_s, tb_s, s0, s1, b0, b1, ps0) in &sk_knots {
            let n_sp = 6usize;
            let mut vs_sk = Vec::with_capacity(n_sp + 1);
            let mut ps_sk = Vec::with_capacity(n_sp + 1);
            let mut vs_tp = Vec::with_capacity(n_sp + 1);
            vs_sk.push(s0);
            ps_sk.push(ps0);
            vs_tp.push(b0);
            for q in 1..n_sp {
                let t = ta_s + (tb_s - ta_s) * (q as f64) / (n_sp as f64);
                let p_sk = base_pt(t, z_skirt);
                vs_sk.push(ki.vertex(p_sk));
                ps_sk.push(p_sk);
                vs_tp.push(ki.vertex(base_pt(t, z_bot)));
            }
            vs_sk.push(s1);
            vs_tp.push(b1);
            for q in 0..n_sp {
                sk_bot_verts.push(vs_sk[q]);
                sk_bot_pts.push(ps_sk[q]);
                let fa = ta_s + (tb_s - ta_s) * (q as f64) / (n_sp as f64);
                let fb = ta_s + (tb_s - ta_s) * ((q + 1) as f64) / (n_sp as f64);
                let eval_sk = |u: f64| -> P3 { base_pt(fa + (fb - fa) * u, z_skirt) };
                let (pts, wts, eta_s) = fit_cheb5_1_ruled_wall(&eval_sk, scale(uz, 0.2 * rc));
                worst_eta = worst_eta.max(eta_s);
                let net = RationalNet::from_parts(
                    5,
                    1,
                    bezier_knots(5),
                    bezier_knots(1),
                    pts,
                    wts,
                    vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                )
                .ok_or_else(|| refuse(RefusalKind::Conditioning, "island skirt wall"))?;
                ki.face_with_net(
                    &[vs_sk[q], vs_sk[q + 1], vs_tp[q + 1], vs_tp[q]],
                    &[
                        EdgeGeom::Spline,
                        EdgeGeom::Line,
                        EdgeGeom::Spline,
                        EdgeGeom::Line,
                    ],
                    Some(net),
                );
            }
            top_rows.push(vs_tp);
        }
        let sk_rev: Vec<usize> = sk_bot_verts.iter().copied().rev().collect();
        let sk_rev_pts: Vec<P3> = sk_bot_pts.iter().copied().rev().collect();
        emit_planar_spline_face(
            &mut ki,
            &sk_rev,
            &sk_rev_pts,
            &vec![EdgeGeom::Spline; sk_rev.len()],
        )?;

        // Helper finding matched parameter on [t_lo, t_hi] reaching medial point `q` at distance `dm`,
        // so both sides of every medial ridge evaluate identical (v=1) curves even under asymmetry.
        let match_t_on = |t_lo: f64, t_hi: f64, q: [f64; 2]| -> f64 {
            let ns = 48usize;
            let mut best_t = 0.5 * (t_lo + t_hi);
            let mut best_d2 = f64::INFINITY;
            for j in 0..=ns {
                let t = t_lo + (t_hi - t_lo) * (j as f64) / (ns as f64);
                let p = bez2(t);
                let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_t = t;
                }
            }
            let step = (t_hi - t_lo) / (ns as f64);
            let mut a = (best_t - step).max(t_lo);
            let mut b = (best_t + step).min(t_hi);
            let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
            let f = |t: f64| -> f64 {
                let p = bez2(t);
                (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)
            };
            let mut c1 = b - gr * (b - a);
            let mut d1 = a + gr * (b - a);
            let mut fc = f(c1);
            let mut fd = f(d1);
            for _ in 0..32 {
                if fc < fd {
                    b = d1;
                    d1 = c1;
                    fd = fc;
                    c1 = b - gr * (b - a);
                    fc = f(c1);
                } else {
                    a = c1;
                    c1 = d1;
                    fc = fd;
                    d1 = a + gr * (b - a);
                    fd = f(d1);
                }
            }
            0.5 * (a + b)
        };

        // Emit 6 paired smooth dome strips:
        // 0: [ua..t_tr1] (pinch start -> v_trip) paired with 5: [t_tr2..ub] (v_trip -> pinch end)
        // 1: [t_tr1..t_cusp1] (v_trip -> v_cusp1) paired with 2: [t_cusp1..mid_t] (v_cusp1 -> v_trip)
        // 3: [mid_t..t_cusp2] (v_trip -> v_cusp2) paired with 4: [t_cusp2..t_tr2] (v_cusp2 -> v_trip)
        let emit_paired_dome = |ki: &mut AuthoredK,
                                worst_eta: &mut f64,
                                ta_p: f64,
                                tb_p: f64,
                                mate_lo: f64,
                                mate_hi: f64,
                                use_mate_ridge: bool,
                                b_row: &[usize],
                                v_m0: usize,
                                v_m1: usize,
                                is_pinch_start: bool,
                                is_pinch_end: bool|
         -> Result<(), Cause> {
            let n_sp = b_row.len() - 1;
            let eval_patch = |u_frac: f64, v_frac: f64| -> P3 {
                let t = ta_p + (tb_p - ta_p) * u_frac;
                let (b, n) = ray_of(seg.src_idx, t);
                let (dm, _, _) = island_dmax(t);
                let phi_m = ((dm - r0) / rc).clamp(0.0, 1.0).asin();
                let phi = phi_m * v_frac;
                let rad = r0 + rc * phi.sin();
                let z = z_bot + rc * (1.0 - phi.cos());
                let p_ray = to_3d([b[0] + rad * n[0], b[1] + rad * n[1]], z);
                if !use_mate_ridge || v_frac < TOL_REL_12 {
                    return p_ray;
                }
                let t_mate = mate_lo + (mate_hi - mate_lo) * (1.0 - u_frac);
                let (_, q_mate, _) = island_dmax(t_mate);
                if (1.0 - v_frac).abs() < TOL_REL_12 {
                    return q_mate;
                }
                let (dm_m, _, _) = island_dmax(t_mate);
                let t_match = match_t_on(ta_p.min(tb_p), ta_p.max(tb_p), {
                    let q3 = sub(q_mate, c0);
                    [dot(q3, ex), dot(q3, ey)]
                });
                let _ = dm_m;
                let t_blend = t + v_frac * (t_match - t);
                let (bm, nm) = ray_of(seg.src_idx, t_blend);
                let phi_mm = ((island_dmax(t_blend).0 - r0) / rc).clamp(0.0, 1.0).asin();
                let phi_b = phi_mm * v_frac;
                let rad_b = r0 + rc * phi_b.sin();
                let z_b = z_bot + rc * (1.0 - phi_b.cos());
                let p_blend = to_3d([bm[0] + rad_b * nm[0], bm[1] + rad_b * nm[1]], z_b);
                if v_frac > 0.999999 { q_mate } else { p_blend }
            };
            let (ku, kv, pts, wts, eta_d) = fit_cheb5_multispan_surface(eval_patch, n_sp, 4);
            *worst_eta = (*worst_eta).max(eta_d);
            if is_pinch_start {
                let mut verts = Vec::with_capacity(n_sp + 2);
                let mut luv = Vec::with_capacity(n_sp + 2);
                for (q, &vb) in b_row.iter().enumerate() {
                    verts.push(vb);
                    luv.push([(q as f64) / (n_sp as f64), 0.0]);
                }
                verts.push(v_m1);
                luv.push([1.0, 1.0]);
                let net =
                    RationalNet::from_parts_with_pole(5, 5, ku, kv, pts, wts, luv, 0, [0.0, 1.0])
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "island pinch0 net"))?;
                ki.face_with_net(&verts, &vec![EdgeGeom::Spline; verts.len()], Some(net));
            } else if is_pinch_end {
                let mut verts = Vec::with_capacity(n_sp + 2);
                let mut luv = Vec::with_capacity(n_sp + 2);
                for (q, &vb) in b_row.iter().enumerate() {
                    verts.push(vb);
                    luv.push([(q as f64) / (n_sp as f64), 0.0]);
                }
                verts.push(v_m0);
                luv.push([0.0, 1.0]);
                let net =
                    RationalNet::from_parts_with_pole(5, 5, ku, kv, pts, wts, luv, 0, [1.0, 1.0])
                        .ok_or_else(|| refuse(RefusalKind::Conditioning, "island pinch1 net"))?;
                ki.face_with_net(&verts, &vec![EdgeGeom::Spline; verts.len()], Some(net));
            } else {
                let mut verts = Vec::with_capacity(n_sp + 3);
                let mut luv = Vec::with_capacity(n_sp + 3);
                for (q, &vb) in b_row.iter().enumerate() {
                    verts.push(vb);
                    luv.push([(q as f64) / (n_sp as f64), 0.0]);
                }
                verts.push(v_m1);
                luv.push([1.0, 1.0]);
                verts.push(v_m0);
                luv.push([0.0, 1.0]);
                let net = RationalNet::from_parts(5, 5, ku, kv, pts, wts, luv)
                    .ok_or_else(|| refuse(RefusalKind::Conditioning, "island dome net"))?;
                ki.face_with_net(&verts, &vec![EdgeGeom::Spline; verts.len()], Some(net));
            }
            Ok(())
        };

        emit_paired_dome(
            &mut ki,
            &mut worst_eta,
            ua,
            t_tr1,
            ua,
            t_tr1,
            false,
            &top_rows[0],
            v_pinch_top,
            v_trip,
            true,
            false,
        )?;
        emit_paired_dome(
            &mut ki,
            &mut worst_eta,
            t_tr2,
            ub,
            ua,
            t_tr1,
            true,
            &top_rows[5],
            v_trip,
            v_pinch_top,
            false,
            true,
        )?;
        emit_paired_dome(
            &mut ki,
            &mut worst_eta,
            t_tr1,
            t_cusp1,
            t_tr1,
            t_cusp1,
            false,
            &top_rows[1],
            v_trip,
            v_cusp1,
            false,
            false,
        )?;
        emit_paired_dome(
            &mut ki,
            &mut worst_eta,
            t_cusp1,
            mid_t,
            t_tr1,
            t_cusp1,
            true,
            &top_rows[2],
            v_cusp1,
            v_trip,
            false,
            false,
        )?;
        emit_paired_dome(
            &mut ki,
            &mut worst_eta,
            mid_t,
            t_cusp2,
            mid_t,
            t_cusp2,
            false,
            &top_rows[3],
            v_trip,
            v_cusp2,
            false,
            false,
        )?;
        emit_paired_dome(
            &mut ki,
            &mut worst_eta,
            t_cusp2,
            t_tr2,
            mid_t,
            t_cusp2,
            true,
            &top_rows[4],
            v_cusp2,
            v_trip,
            false,
            false,
        )?;
        islands.push(finalize_authored_k(ki)?);
    }

    let final_leaf = if islands.is_empty() {
        outer_groove
    } else {
        use truck_shapeops::boolean::boolfn::Expr;
        let n_isl = islands.len();
        let mut all = vec![outer_groove];
        all.extend(islands);
        let isl_expr = if n_isl == 1 {
            Expr::Var(1)
        } else {
            Expr::Or((1..=n_isl).map(|i| Expr::Var(i as u32)).collect())
        };
        combine_leaves_bool(
            &all,
            Expr::And(vec![Expr::Var(0), Expr::Not(Box::new(isl_expr))]),
            "bull-nose groove minus inner island",
        )?
    };
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.bull_nose_bezier",
        worst_eta,
        rc,
    );
    Ok(SolidSweepOutput {
        leaves: vec![final_leaf],
        grade,
        residuals,
    })
}

fn emit_cheb5_quad_face<F: Fn(f64, f64) -> P3>(
    k: &mut AuthoredK,
    verts: &[usize; 4],
    eval_uv: F,
    orient_pos: bool,
    nu: usize,
    nv: usize,
    worst_eta: &mut f64,
    tag: &'static str,
) -> Result<(), Cause> {
    let (ku, kv, pts, wts, eta) = fit_cheb5_multispan_surface(eval_uv, nu, nv);
    *worst_eta = (*worst_eta).max(eta);
    let (v_loop, luv) = if orient_pos {
        (*verts, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
    } else {
        (
            [verts[0], verts[3], verts[2], verts[1]],
            vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        )
    };
    let net = RationalNet::from_parts(5, 5, ku, kv, pts, wts, luv)
        .ok_or_else(|| refuse(RefusalKind::Conditioning, tag))?;
    k.face_with_net(&v_loop, &[EdgeGeom::Spline; 4], Some(net));
    Ok(())
}

fn emit_cheb5_pole_tri_face<F: Fn(f64, f64) -> P3>(
    k: &mut AuthoredK,
    verts: &[usize; 3],
    eval_uv: F,
    orient_pos: bool,
    nu: usize,
    nv: usize,
    worst_eta: &mut f64,
    tag: &'static str,
) -> Result<(), Cause> {
    let (ku, kv, pts, wts, eta) = fit_cheb5_multispan_surface(eval_uv, nu, nv);
    *worst_eta = (*worst_eta).max(eta);
    // Pole collapses at u = 0 (`v in [0, 1]`).
    let (v_loop, luv, depart) = if orient_pos {
        (*verts, vec![[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]], [0.0, 0.0])
    } else {
        (
            [verts[0], verts[2], verts[1]],
            vec![[0.0, 0.0], [1.0, 1.0], [1.0, 0.0]],
            [0.0, 1.0],
        )
    };
    let net = RationalNet::from_parts_with_pole(5, 5, ku, kv, pts, wts, luv, 0, depart)
        .ok_or_else(|| refuse(RefusalKind::Conditioning, tag))?;
    k.face_with_net(&v_loop, &[EdgeGeom::Spline; 3], Some(net));
    Ok(())
}

fn build_bezier_planar_2d_sweep(
    poly_world: &[[f64; 3]],
    z_lo: f64,
    z_hi: f64,
    ctrl: &[P3],
    up: P3,
) -> Result<SolidSweepOutput, Cause> {
    if ctrl.len() != 4 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "bezier planar sweep requires 4 cubic control points",
        ));
    }
    let ez = unit(up).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier planar up"))?;
    let c0 = ctrl[0];
    let z_ref = dot(c0, ez);
    for cp in ctrl {
        if (dot(*cp, ez) - z_ref).abs() > TOL_REL_8 * (1.0 + norm(*cp)) {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "bezier control points not planar",
            ));
        }
    }
    let dp0 = d_cubic_bezier_3d(&[ctrl[0], ctrl[1], ctrl[2], ctrl[3]], 0.0);
    let dp0_p = sub(dp0, scale(ez, dot(dp0, ez)));
    let ex = unit(dp0_p).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier t=0 tangent"))?;
    let ey = cross(ez, ex);
    let ctrl_2d: [[f64; 2]; 4] = [
        [0.0, 0.0],
        [dot(sub(ctrl[1], c0), ex), dot(sub(ctrl[1], c0), ey)],
        [dot(sub(ctrl[2], c0), ex), dot(sub(ctrl[2], c0), ey)],
        [dot(sub(ctrl[3], c0), ex), dot(sub(ctrl[3], c0), ey)],
    ];
    let poly_2d: Vec<[f64; 2]> = poly_world
        .iter()
        .map(|p| {
            let d = sub(*p, c0);
            [dot(d, ex), dot(d, ey)]
        })
        .collect();
    build_planar_2d_sweep_extrusion(
        c0,
        ex,
        ey,
        ez,
        z_lo,
        z_hi,
        &poly_2d,
        Planar2dMotion::Bezier2d { ctrl: ctrl_2d },
    )
}

fn build_helical_then_translation(
    tool: &SweepToolSpec,
    origin: P3,
    axis: P3,
    lead: f64,
    turn_rad: f64,
    withdraw_delta: P3,
) -> Result<SolidSweepOutput, Cause> {
    let axis_u =
        unit(axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "helical+trans axis"))?;
    let helix_out = build_motion_sweep(
        tool,
        &SweepMotionSpec::Helical {
            origin,
            axis: axis_u,
            lead,
            turn_rad,
        },
    )?;
    if norm(withdraw_delta) <= TOL_REL_12 {
        return Ok(helix_out);
    }
    let xform_pt = |p: P3| screw_point(p, origin, axis_u, lead, turn_rad);
    let xform_dir = |d: P3| rotate_dir(d, axis_u, turn_rad);
    let end_tool = match tool {
        SweepToolSpec::Box {
            center,
            half_extents,
            x_dir,
            y_dir,
            z_dir,
        } => SweepToolSpec::Box {
            center: xform_pt(*center),
            half_extents: *half_extents,
            x_dir: xform_dir(*x_dir),
            y_dir: xform_dir(*y_dir),
            z_dir: xform_dir(*z_dir),
        },
        SweepToolSpec::Sphere { center, radius } => SweepToolSpec::Sphere {
            center: xform_pt(*center),
            radius: *radius,
        },
        SweepToolSpec::Cylinder {
            origin: co,
            axis: ca,
            radius,
            height,
        } => SweepToolSpec::Cylinder {
            origin: xform_pt(*co),
            axis: xform_dir(*ca),
            radius: *radius,
            height: *height,
        },
        _ => {
            return Err(refuse(
                RefusalKind::NotBuilt {
                    link: "M2-step4".into(),
                },
                "helical_then_translation tool transform",
            ));
        }
    };
    let trans_out = build_motion_sweep(
        &end_tool,
        &SweepMotionSpec::Translation {
            delta: withdraw_delta,
        },
    )?;
    use truck_shapeops::boolean::boolfn::Expr;
    let mut all_leaves = helix_out.leaves;
    let n_h = all_leaves.len();
    all_leaves.extend(trans_out.leaves);
    let n_tot = all_leaves.len();
    let expr = if n_h == 1 && n_tot == 2 {
        Expr::Or(vec![Expr::Var(0), Expr::Var(1)])
    } else {
        Expr::Or(vec![
            Expr::Or((0..n_h).map(|i| Expr::Var(i as u32)).collect()),
            Expr::Or((n_h..n_tot).map(|i| Expr::Var(i as u32)).collect()),
        ])
    };
    let leaf = combine_leaves_bool(&all_leaves, expr, "helical_then_translation")?;
    let mut grade = helix_out.grade;
    grade.join_grade(&trans_out.grade);
    let mut residuals = helix_out.residuals;
    residuals.extend(trans_out.residuals);
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

fn build_bezier_carried_revolved(
    segs: &[MeridianSeg],
    r_orig: P3,
    r_ax: P3,
    ctrl: &[P3],
    up: P3,
) -> Result<SolidSweepOutput, Cause> {
    if ctrl.len() != 4 {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "bezier carried revolved requires 4 control points",
        ));
    }
    let ez = unit(up).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier carried up"))?;
    let c_ctrl: [P3; 4] = [ctrl[0], ctrl[1], ctrl[2], ctrl[3]];
    let z_ref = dot(c_ctrl[0], ez);
    for cp in &c_ctrl {
        if (dot(*cp, ez) - z_ref).abs() > TOL_REL_8 * (1.0 + norm(*cp)) {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "bezier carried curve must be planar",
            ));
        }
    }
    let frame_at = |t: f64| -> Result<(P3, P3, P3, P3, f64), Cause> {
        let c = eval_cubic_bezier_3d(&c_ctrl, t);
        let dp = d_cubic_bezier_3d(&c_ctrl, t);
        let ddp = dd_cubic_bezier_3d(&c_ctrl, t);
        let dp_p = sub(dp, scale(ez, dot(dp, ez)));
        let sp = norm(dp_p);
        let tx = unit(dp_p).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier tangent"))?;
        let ny = cross(ez, tx);
        let kap = dot(ddp, ny) / (sp * sp);
        Ok((c, tx, ny, ez, kap))
    };
    let (c0, tx0, ny0, _, _) = frame_at(0.0)?;
    let r_ax_u = unit(r_ax).ok_or_else(|| refuse(RefusalKind::FrameSingular, "revolved axis"))?;
    // Express mill center & axis in t=0 frame (tx0, ny0, ez).
    let to_loc = |v: P3| [dot(v, tx0), dot(v, ny0), dot(v, ez)];
    let c_m = to_loc(sub(r_orig, c0));
    let a_m = to_loc(r_ax_u);
    let (e1, e2) = orthonormal_basis(a_m)
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "mill local basis"))?;
    let (e1, e2) = if dot(cross(e1, e2), a_m) < 0.0 {
        (e1, scale(e2, -1.0))
    } else {
        (e1, e2)
    };

    // Match 4-segment bull-nose meridian: Line(r=0..r_f at s=0), Arc(beta in [-pi/2, 0]), Line(r=r_out, s=s1..s2), Line(r=r_out..0, s=s2).
    if segs.len() != 4 {
        return Err(refuse(
            RefusalKind::NotBuilt {
                link: "M2-step4".into(),
            },
            "bezier-carried revolved currently requires 4-seg bull-nose profile",
        ));
    }
    let (r_flat, r_tube, s_top) = match (&segs[0], &segs[1], &segs[2], &segs[3]) {
        (
            MeridianSeg::Line {
                r0: b_r0,
                z0: b_z0,
                r1: b_r1,
                z1: b_z1,
            },
            MeridianSeg::Arc {
                cr,
                cz,
                radius,
                a0,
                a1,
            },
            MeridianSeg::Line {
                r0: c_r0,
                z0: c_z0,
                r1: c_r1,
                z1: c_z1,
            },
            MeridianSeg::Line {
                r0: t_r0,
                z0: t_z0,
                r1: t_r1,
                z1: t_z1,
            },
        ) if b_r0.abs() <= TOL_REL_9
            && b_z0.abs() <= TOL_REL_9
            && b_z1.abs() <= TOL_REL_9
            && (*b_r1 - *cr).abs() <= TOL_REL_6
            && (*cz - *radius).abs() <= TOL_REL_6
            && (*a0 + std::f64::consts::FRAC_PI_2).abs() <= TOL_REL_6
            && a1.abs() <= TOL_REL_6
            && (*c_r0 - (*cr + *radius)).abs() <= TOL_REL_6
            && (*c_r1 - (*cr + *radius)).abs() <= TOL_REL_6
            && (*c_z0 - *cz).abs() <= TOL_REL_6
            && (*t_z0 - *c_z1).abs() <= TOL_REL_6
            && (*t_z1 - *c_z1).abs() <= TOL_REL_6
            && (*t_r0 - *c_r1).abs() <= TOL_REL_6
            && t_r1.abs() <= TOL_REL_9 =>
        {
            (*cr, *radius, *c_z1)
        }
        _ => {
            return Err(refuse(
                RefusalKind::NotBuilt {
                    link: "M2-step4".into(),
                },
                "unsupported revolved profile for oriented bezier sweep",
            ));
        }
    };
    let r_outer = r_flat + r_tube;
    let s_mid = r_tube;
    let from_loc = |c: P3, tx: P3, ny: P3, p_loc: P3| -> P3 {
        add(
            c,
            add(
                scale(tx, p_loc[0]),
                add(scale(ny, p_loc[1]), scale(ez, p_loc[2])),
            ),
        )
    };
    let vec_loc_to_w = |tx: P3, ny: P3, v_loc: P3| -> P3 {
        add(
            scale(tx, v_loc[0]),
            add(scale(ny, v_loc[1]), scale(ez, v_loc[2])),
        )
    };
    let coeffs_torus_beta = |kap: f64, b: f64| -> (P3, P3, f64, f64, f64, f64, f64) {
        let (sb, cb) = b.sin_cos();
        let rad = r_flat + r_tube * cb;
        let s = r_tube + r_tube * sb;
        let p0 = add(c_m, scale(a_m, s));
        let n0 = scale(a_m, sb);
        let vp0 = [1.0 - kap * p0[1], kap * p0[0], 0.0];
        let c_val = dot(n0, vp0);
        let a_val = cb * dot(e1, vp0) + rad * kap * dot(n0, cross([0.0, 0.0, 1.0], e1));
        let b_val = cb * dot(e2, vp0) + rad * kap * dot(n0, cross([0.0, 0.0, 1.0], e2));
        (p0, n0, rad, cb, a_val, b_val, c_val)
    };
    let coeffs_cyl = |kap: f64, s: f64| -> (P3, f64, f64, f64) {
        let p0 = add(c_m, scale(a_m, s));
        let vp0 = [1.0 - kap * p0[1], kap * p0[0], 0.0];
        (p0, dot(e1, vp0), dot(e2, vp0), 0.0)
    };
    let beta_star_at = |kap: f64| -> Result<f64, Cause> {
        let ratio = |b: f64| -> f64 {
            let (_, _, _, _, av, bv, cv) = coeffs_torus_beta(kap, b);
            cv.abs() - av.hypot(bv)
        };
        let mut lo = -std::f64::consts::FRAC_PI_2;
        let mut hi = 0.0_f64;
        if ratio(lo) <= 0.0 || ratio(hi) >= 0.0 {
            return Err(refuse(
                RefusalKind::Conditioning,
                "bezier carried bull-nose bottom grazing leaves [-pi/2, 0]",
            ));
        }
        for _ in 0..56 {
            let mid = 0.5 * (lo + hi);
            if ratio(mid) > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Ok(0.5 * (lo + hi))
    };

    // Check Phi < 0 on bottom disc & Phi > 0 on top disc across t in [0, 1].
    for it in 0..=40 {
        let t = (it as f64) / 40.0;
        let (_, _, _, _, kap) = frame_at(t)?;
        let _ = beta_star_at(kap)?;
        for ia in 0..16 {
            let al = std::f64::consts::TAU * (ia as f64) / 16.0;
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            let p_top = add(c_m, add(scale(a_m, s_top), scale(er, r_outer)));
            let v_top = [1.0 - kap * p_top[1], kap * p_top[0], 0.0];
            if dot(a_m, v_top) <= TOL_REL_6 {
                return Err(refuse(
                    RefusalKind::Conditioning,
                    "bezier carried bull-nose top disc velocity reversed",
                ));
            }
            let p_bot = add(c_m, scale(er, r_flat));
            let v_bot = [1.0 - kap * p_bot[1], kap * p_bot[0], 0.0];
            if dot(a_m, v_bot) <= TOL_REL_6 {
                return Err(refuse(
                    RefusalKind::Conditioning,
                    "bezier carried bull-nose bottom disc velocity reversed",
                ));
            }
        }
    }

    let n_t = 32usize;
    let n_s = 4usize;
    let n_c = 2usize;
    let n_a = 24usize;
    let mut k = AuthoredK::default();
    let mut worst_eta = 0.0_f64;

    let eval_torus_env = |t: f64, s_u: f64, br: f64| -> Result<(P3, P3), Cause> {
        let (c, tx, ny, _, kap) = frame_at(t)?;
        let bs = beta_star_at(kap)?;
        let b = bs + s_u * s_u * (0.0 - bs);
        let (p0, n0, rad, cb, av, bv, cv) = coeffs_torus_beta(kap, b);
        let mag = av.hypot(bv).max(TOL_ZERO_30);
        let da = (-cv / mag).clamp(-1.0, 1.0).acos();
        let al = bv.atan2(av) + br * da;
        let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
        Ok((
            from_loc(c, tx, ny, add(p0, scale(er, rad))),
            vec_loc_to_w(tx, ny, add(n0, scale(er, cb))),
        ))
    };
    let eval_cyl_env = |t: f64, u_c: f64, br: f64| -> Result<(P3, P3), Cause> {
        let (c, tx, ny, _, kap) = frame_at(t)?;
        let s = s_mid + u_c * (s_top - s_mid);
        let (p0, av, bv, _) = coeffs_cyl(kap, s);
        let al = bv.atan2(av) + br * std::f64::consts::FRAC_PI_2;
        let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
        Ok((
            from_loc(c, tx, ny, add(p0, scale(er, r_outer))),
            vec_loc_to_w(tx, ny, er),
        ))
    };
    let eval_top_rim = |t: f64, w_f: f64| -> Result<P3, Cause> {
        let (c, tx, ny, _, kap) = frame_at(t)?;
        let (p0, av, bv, _) = coeffs_cyl(kap, s_top);
        let a0 = bv.atan2(av);
        // Phi_cyl <= 0 arc from a_pos = a0 + pi/2 to a_neg = a0 + 3pi/2.
        let al = a0 + std::f64::consts::FRAC_PI_2 + w_f * std::f64::consts::PI;
        let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
        Ok(from_loc(c, tx, ny, add(p0, scale(er, r_outer))))
    };

    // Determine exact (dP/dt x dP/du) . N signs for Left (+1) & Right (-1) and TopRim.
    let check_orient = |p00: P3, p10: P3, p01: P3, nw: P3| -> bool {
        dot(cross(sub(p10, p00), sub(p01, p00)), nw) > 0.0
    };
    let (tp_c, tn_c) = eval_torus_env(0.5, 0.5, 1.0)?;
    let tp_u = eval_torus_env(0.5, 0.51, 1.0)?.0;
    let tp_t = eval_torus_env(0.51, 0.5, 1.0)?.0;
    let left_pos_orient = check_orient(tp_c, tp_t, tp_u, tn_c);

    let (rm_c, rm_n) = eval_torus_env(0.5, 0.5, -1.0)?;
    let rm_u = eval_torus_env(0.5, 0.51, -1.0)?.0;
    let rm_t = eval_torus_env(0.51, 0.5, -1.0)?.0;
    let right_pos_orient = check_orient(rm_c, rm_t, rm_u, rm_n);

    let tr_c = eval_top_rim(0.5, 0.5)?;
    let tr_t = eval_top_rim(0.51, 0.5)?;
    let tr_w = eval_top_rim(0.5, 0.51)?;
    let (_, tx_m, ny_m, _, kap_m) = frame_at(0.5)?;
    let (_, av_m, bv_m, _) = coeffs_cyl(kap_m, s_top);
    let al_m = bv_m.atan2(av_m) + std::f64::consts::PI;
    let tr_nout = vec_loc_to_w(
        tx_m,
        ny_m,
        add(a_m, add(scale(e1, al_m.cos()), scale(e2, al_m.sin()))),
    );
    let rim_pos_orient = check_orient(tr_c, tr_t, tr_w, tr_nout);

    // Shared grid vertices along t = 0..=n_t.
    let mut v_ridge = Vec::with_capacity(n_t + 1);
    let mut v_tor_pos = vec![vec![0usize; n_s + 1]; n_t + 1];
    let mut v_tor_neg = vec![vec![0usize; n_s + 1]; n_t + 1];
    let mut v_cyl_pos = vec![vec![0usize; n_c + 1]; n_t + 1];
    let mut v_cyl_neg = vec![vec![0usize; n_c + 1]; n_t + 1];
    let mut v_rim = vec![vec![0usize; n_a + 1]; n_t + 1];
    for it in 0..=n_t {
        let t = (it as f64) / (n_t as f64);
        let p_r = eval_torus_env(t, 0.0, 1.0)?.0;
        let vid_r = k.vertex(p_r);
        v_ridge.push(vid_r);
        v_tor_pos[it][0] = vid_r;
        v_tor_neg[it][0] = vid_r;
        for iu in 1..=n_s {
            let su = (iu as f64) / (n_s as f64);
            v_tor_pos[it][iu] = k.vertex(eval_torus_env(t, su, 1.0)?.0);
            v_tor_neg[it][iu] = k.vertex(eval_torus_env(t, su, -1.0)?.0);
        }
        v_cyl_pos[it][0] = v_tor_pos[it][n_s];
        v_cyl_neg[it][0] = v_tor_neg[it][n_s];
        for ic in 1..n_c {
            let uc = (ic as f64) / (n_c as f64);
            v_cyl_pos[it][ic] = k.vertex(eval_cyl_env(t, uc, 1.0)?.0);
            v_cyl_neg[it][ic] = k.vertex(eval_cyl_env(t, uc, -1.0)?.0);
        }
        v_rim[it][0] = k.vertex(eval_top_rim(t, 0.0)?);
        v_rim[it][n_a] = k.vertex(eval_top_rim(t, 1.0)?);
        v_cyl_pos[it][n_c] = v_rim[it][0];
        v_cyl_neg[it][n_c] = v_rim[it][n_a];
        for ia in 1..n_a {
            let wf = (ia as f64) / (n_a as f64);
            v_rim[it][ia] = k.vertex(eval_top_rim(t, wf)?);
        }
    }

    // 1. Emit Left/Right torus strips & Left/Right cylinder strips & TopRim strips!
    for it in 0..n_t {
        let ta = (it as f64) / (n_t as f64);
        let tb = ((it + 1) as f64) / (n_t as f64);
        for iu in 0..n_s {
            let sa = (iu as f64) / (n_s as f64);
            let sb = ((iu + 1) as f64) / (n_s as f64);
            for &(br, orient, grid) in &[
                (1.0_f64, left_pos_orient, &v_tor_pos),
                (-1.0_f64, right_pos_orient, &v_tor_neg),
            ] {
                if iu == 0 {
                    // Triangle at ridge: v_ridge[it], v_ridge[it+1], grid[it+1][1], grid[it][1] -> actually quad with shared edge? No! All v_ridge[it] != v_ridge[it+1], so it IS a non-degenerate QUAD!
                    emit_cheb5_quad_face(
                        &mut k,
                        &[grid[it][0], grid[it + 1][0], grid[it + 1][1], grid[it][1]],
                        |u, v| {
                            eval_torus_env(ta + u * (tb - ta), sa + v * (sb - sa), br)
                                .map(|x| x.0)
                                .unwrap_or([0.0; 3])
                        },
                        orient,
                        1,
                        1,
                        &mut worst_eta,
                        "bezier bull-nose torus ridge quad",
                    )?;
                } else {
                    emit_cheb5_quad_face(
                        &mut k,
                        &[
                            grid[it][iu],
                            grid[it + 1][iu],
                            grid[it + 1][iu + 1],
                            grid[it][iu + 1],
                        ],
                        |u, v| {
                            eval_torus_env(ta + u * (tb - ta), sa + v * (sb - sa), br)
                                .map(|x| x.0)
                                .unwrap_or([0.0; 3])
                        },
                        orient,
                        1,
                        1,
                        &mut worst_eta,
                        "bezier bull-nose torus quad",
                    )?;
                }
            }
        }
        for ic in 0..n_c {
            let ca = (ic as f64) / (n_c as f64);
            let cb = ((ic + 1) as f64) / (n_c as f64);
            for &(br, orient, grid) in &[
                (1.0_f64, left_pos_orient, &v_cyl_pos),
                (-1.0_f64, right_pos_orient, &v_cyl_neg),
            ] {
                emit_cheb5_quad_face(
                    &mut k,
                    &[
                        grid[it][ic],
                        grid[it + 1][ic],
                        grid[it + 1][ic + 1],
                        grid[it][ic + 1],
                    ],
                    |u, v| {
                        eval_cyl_env(ta + u * (tb - ta), ca + v * (cb - ca), br)
                            .map(|x| x.0)
                            .unwrap_or([0.0; 3])
                    },
                    orient,
                    1,
                    1,
                    &mut worst_eta,
                    "bezier bull-nose cyl quad",
                )?;
            }
        }
        for ia in 0..n_a {
            let wa = (ia as f64) / (n_a as f64);
            let wb = ((ia + 1) as f64) / (n_a as f64);
            emit_cheb5_quad_face(
                &mut k,
                &[
                    v_rim[it][ia],
                    v_rim[it + 1][ia],
                    v_rim[it + 1][ia + 1],
                    v_rim[it][ia + 1],
                ],
                |u, v| eval_top_rim(ta + u * (tb - ta), wa + v * (wb - wa)).unwrap_or([0.0; 3]),
                rim_pos_orient,
                1,
                1,
                &mut worst_eta,
                "bezier bull-nose top rim quad",
            )?;
        }
    }

    // 2. Emit K(0) (Phi <= 0): bottom disc, lower torus [-pi/2, bs0], upper torus [bs0, 0], cyl [s_mid, s_top].
    {
        let (c_s, tx_s, ny_s, _, kap_s) = frame_at(0.0)?;
        let bs0 = beta_star_at(0.0)?;
        let (_, _, _, _, av_bs, bv_bs, _) = coeffs_torus_beta(kap_s, bs0);
        let a_bs0 = bv_bs.atan2(av_bs);

        let eval_k0_upper = |s_u: f64, w_f: f64| -> (P3, P3) {
            let b = bs0 + s_u * s_u * (0.0 - bs0);
            let (p0, n0, rad, cb, av, bv, cv) = coeffs_torus_beta(kap_s, b);
            let mag = av.hypot(bv).max(TOL_ZERO_30);
            let da = (-cv / mag).clamp(-1.0, 1.0).acos();
            let a_start = bv.atan2(av) + da;
            let span = std::f64::consts::TAU - 2.0 * da;
            let al = a_start + w_f * span;
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            (
                from_loc(c_s, tx_s, ny_s, add(p0, scale(er, rad))),
                vec_loc_to_w(tx_s, ny_s, add(n0, scale(er, cb))),
            )
        };
        let eval_k0_cyl = |u_c: f64, w_f: f64| -> (P3, P3) {
            let s = s_mid + u_c * (s_top - s_mid);
            let (p0, av, bv, _) = coeffs_cyl(kap_s, s);
            let al = bv.atan2(av) + std::f64::consts::FRAC_PI_2 + w_f * std::f64::consts::PI;
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            (
                from_loc(c_s, tx_s, ny_s, add(p0, scale(er, r_outer))),
                vec_loc_to_w(tx_s, ny_s, er),
            )
        };
        let (ku_p, ku_n) = eval_k0_upper(0.5, 0.5);
        let ku_s = eval_k0_upper(0.51, 0.5).0;
        let ku_w = eval_k0_upper(0.5, 0.51).0;
        let k0_up_orient = check_orient(ku_p, ku_s, ku_w, ku_n);

        // Shared ring at s = 0 (beta = bs0) and s = 1 (beta = 0):
        let mut v_k0_bs = vec![0usize; n_a + 1];
        v_k0_bs[0] = v_ridge[0];
        v_k0_bs[n_a] = v_ridge[0];
        for ia in 1..n_a {
            let al = a_bs0 + std::f64::consts::TAU * (ia as f64) / (n_a as f64);
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            let p_loc = add(
                c_m,
                add(
                    scale(a_m, r_tube + r_tube * bs0.sin()),
                    scale(er, r_flat + r_tube * bs0.cos()),
                ),
            );
            v_k0_bs[ia] = k.vertex(from_loc(c_s, tx_s, ny_s, p_loc));
        }

        // Bottom disc center & rim at beta = -pi/2:
        let v_bot_c = k.vertex(from_loc(c_s, tx_s, ny_s, c_m));
        let mut v_bot_rim = vec![0usize; n_a + 1];
        for ia in 0..n_a {
            let al = a_bs0 + std::f64::consts::TAU * (ia as f64) / (n_a as f64);
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            v_bot_rim[ia] = k.vertex(from_loc(c_s, tx_s, ny_s, add(c_m, scale(er, r_flat))));
        }
        v_bot_rim[n_a] = v_bot_rim[0];

        // Emit bottom disc triangles (`n = -a_m`): check orientation at ia=0!
        let p_b0 = from_loc(c_s, tx_s, ny_s, c_m);
        let p_b1 = from_loc(c_s, tx_s, ny_s, add(c_m, scale(e1, r_flat)));
        let p_b2 = from_loc(c_s, tx_s, ny_s, add(c_m, scale(e2, r_flat)));
        let bot_orient = check_orient(p_b0, p_b1, p_b2, vec_loc_to_w(tx_s, ny_s, scale(a_m, -1.0)));
        for ia in 0..n_a {
            let aa = a_bs0 + std::f64::consts::TAU * (ia as f64) / (n_a as f64);
            let ab = a_bs0 + std::f64::consts::TAU * ((ia + 1) as f64) / (n_a as f64);
            emit_cheb5_pole_tri_face(
                &mut k,
                &[v_bot_c, v_bot_rim[ia], v_bot_rim[ia + 1]],
                |u, v| {
                    let al = aa + v * (ab - aa);
                    let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
                    from_loc(c_s, tx_s, ny_s, add(c_m, scale(er, u * r_flat)))
                },
                bot_orient,
                1,
                1,
                &mut worst_eta,
                "bezier bull-nose bot disc",
            )?;
            // Lower torus [-pi/2, bs0] (`u in [0, 1]` -> b):
            emit_cheb5_quad_face(
                &mut k,
                &[
                    v_bot_rim[ia],
                    v_k0_bs[ia],
                    v_k0_bs[ia + 1],
                    v_bot_rim[ia + 1],
                ],
                |u, v| {
                    let b = -std::f64::consts::FRAC_PI_2 + u * (bs0 + std::f64::consts::FRAC_PI_2);
                    let al = aa + v * (ab - aa);
                    let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
                    let p_loc = add(
                        c_m,
                        add(
                            scale(a_m, r_tube + r_tube * b.sin()),
                            scale(er, r_flat + r_tube * b.cos()),
                        ),
                    );
                    from_loc(c_s, tx_s, ny_s, p_loc)
                },
                k0_up_orient,
                1,
                1,
                &mut worst_eta,
                "bezier bull-nose lower torus",
            )?;
        }

        // Upper torus K(0) grid (`iu in 0..=n_s`, `ia in 0..=n_a`):
        let mut g_k0_tor = vec![vec![0usize; n_a + 1]; n_s + 1];
        for iu in 0..=n_s {
            for ia in 0..=n_a {
                g_k0_tor[iu][ia] = if iu == 0 {
                    v_k0_bs[ia]
                } else if ia == 0 {
                    v_tor_pos[0][iu]
                } else if ia == n_a {
                    v_tor_neg[0][iu]
                } else {
                    k.vertex(
                        eval_k0_upper((iu as f64) / (n_s as f64), (ia as f64) / (n_a as f64)).0,
                    )
                };
            }
        }
        for iu in 0..n_s {
            let sa = (iu as f64) / (n_s as f64);
            let sb = ((iu + 1) as f64) / (n_s as f64);
            for ia in 0..n_a {
                let wa = (ia as f64) / (n_a as f64);
                let wb = ((ia + 1) as f64) / (n_a as f64);
                emit_cheb5_quad_face(
                    &mut k,
                    &[
                        g_k0_tor[iu][ia],
                        g_k0_tor[iu + 1][ia],
                        g_k0_tor[iu + 1][ia + 1],
                        g_k0_tor[iu][ia + 1],
                    ],
                    |u, v| eval_k0_upper(sa + u * (sb - sa), wa + v * (wb - wa)).0,
                    k0_up_orient,
                    1,
                    1,
                    &mut worst_eta,
                    "bezier bull-nose k0 upper torus",
                )?;
            }
        }

        // K(0) cylinder grid (`ic in 0..=n_c`, `ia in 0..=n_a`):
        let mut g_k0_cyl = vec![vec![0usize; n_a + 1]; n_c + 1];
        for ic in 0..=n_c {
            for ia in 0..=n_a {
                g_k0_cyl[ic][ia] = if ic == 0 {
                    g_k0_tor[n_s][ia]
                } else if ic == n_c {
                    v_rim[0][ia]
                } else if ia == 0 {
                    v_cyl_pos[0][ic]
                } else if ia == n_a {
                    v_cyl_neg[0][ic]
                } else {
                    k.vertex(eval_k0_cyl((ic as f64) / (n_c as f64), (ia as f64) / (n_a as f64)).0)
                };
            }
        }
        for ic in 0..n_c {
            let ca = (ic as f64) / (n_c as f64);
            let cb = ((ic + 1) as f64) / (n_c as f64);
            for ia in 0..n_a {
                let wa = (ia as f64) / (n_a as f64);
                let wb = ((ia + 1) as f64) / (n_a as f64);
                emit_cheb5_quad_face(
                    &mut k,
                    &[
                        g_k0_cyl[ic][ia],
                        g_k0_cyl[ic + 1][ia],
                        g_k0_cyl[ic + 1][ia + 1],
                        g_k0_cyl[ic][ia + 1],
                    ],
                    |u, v| eval_k0_cyl(ca + u * (cb - ca), wa + v * (wb - wa)).0,
                    k0_up_orient,
                    1,
                    1,
                    &mut worst_eta,
                    "bezier bull-nose k0 cyl",
                )?;
            }
        }
    }

    // 3. Emit K(1) (Phi >= 0): upper torus [bs1, 0] (pole at v_ridge[n_t]), cyl, and full top disc!
    {
        let (c_e, tx_e, ny_e, _, kap_e) = frame_at(1.0)?;
        let bs1 = beta_star_at(1.0)?;
        let eval_k1_upper = |s_u: f64, w_f: f64| -> (P3, P3) {
            let b = bs1 + s_u * s_u * (0.0 - bs1);
            let (p0, n0, rad, cb, av, bv, cv) = coeffs_torus_beta(kap_e, b);
            let mag = av.hypot(bv).max(TOL_ZERO_30);
            let da = (-cv / mag).clamp(-1.0, 1.0).acos();
            let a_start = bv.atan2(av) - da;
            let al = a_start + w_f * (2.0 * da);
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            (
                from_loc(c_e, tx_e, ny_e, add(p0, scale(er, rad))),
                vec_loc_to_w(tx_e, ny_e, add(n0, scale(er, cb))),
            )
        };
        let eval_k1_cyl = |u_c: f64, w_f: f64| -> (P3, P3) {
            let s = s_mid + u_c * (s_top - s_mid);
            let (p0, av, bv, _) = coeffs_cyl(kap_e, s);
            let al = bv.atan2(av) - std::f64::consts::FRAC_PI_2 + w_f * std::f64::consts::PI;
            let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
            (
                from_loc(c_e, tx_e, ny_e, add(p0, scale(er, r_outer))),
                vec_loc_to_w(tx_e, ny_e, er),
            )
        };
        let (k1_p, k1_n) = eval_k1_upper(0.5, 0.5);
        let k1_s = eval_k1_upper(0.51, 0.5).0;
        let k1_w = eval_k1_upper(0.5, 0.51).0;
        let k1_up_orient = check_orient(k1_p, k1_s, k1_w, k1_n);

        let mut g_k1_tor = vec![vec![0usize; n_a + 1]; n_s + 1];
        for iu in 0..=n_s {
            for ia in 0..=n_a {
                g_k1_tor[iu][ia] = if iu == 0 {
                    v_ridge[n_t]
                } else if ia == 0 {
                    v_tor_neg[n_t][iu]
                } else if ia == n_a {
                    v_tor_pos[n_t][iu]
                } else {
                    k.vertex(
                        eval_k1_upper((iu as f64) / (n_s as f64), (ia as f64) / (n_a as f64)).0,
                    )
                };
            }
        }
        for iu in 0..n_s {
            let sa = (iu as f64) / (n_s as f64);
            let sb = ((iu + 1) as f64) / (n_s as f64);
            for ia in 0..n_a {
                let wa = (ia as f64) / (n_a as f64);
                let wb = ((ia + 1) as f64) / (n_a as f64);
                if iu == 0 {
                    emit_cheb5_pole_tri_face(
                        &mut k,
                        &[v_ridge[n_t], g_k1_tor[1][ia], g_k1_tor[1][ia + 1]],
                        |u, v| eval_k1_upper(u * sb, wa + v * (wb - wa)).0,
                        k1_up_orient,
                        1,
                        1,
                        &mut worst_eta,
                        "bezier bull-nose k1 pole tri",
                    )?;
                } else {
                    emit_cheb5_quad_face(
                        &mut k,
                        &[
                            g_k1_tor[iu][ia],
                            g_k1_tor[iu + 1][ia],
                            g_k1_tor[iu + 1][ia + 1],
                            g_k1_tor[iu][ia + 1],
                        ],
                        |u, v| eval_k1_upper(sa + u * (sb - sa), wa + v * (wb - wa)).0,
                        k1_up_orient,
                        1,
                        1,
                        &mut worst_eta,
                        "bezier bull-nose k1 upper torus",
                    )?;
                }
            }
        }

        let mut g_k1_cyl = vec![vec![0usize; n_a + 1]; n_c + 1];
        for ic in 0..=n_c {
            for ia in 0..=n_a {
                g_k1_cyl[ic][ia] = if ic == 0 {
                    g_k1_tor[n_s][ia]
                } else if ia == 0 {
                    v_cyl_neg[n_t][ic]
                } else if ia == n_a {
                    v_cyl_pos[n_t][ic]
                } else {
                    k.vertex(eval_k1_cyl((ic as f64) / (n_c as f64), (ia as f64) / (n_a as f64)).0)
                };
            }
        }
        for ic in 0..n_c {
            let ca = (ic as f64) / (n_c as f64);
            let cb = ((ic + 1) as f64) / (n_c as f64);
            for ia in 0..n_a {
                let wa = (ia as f64) / (n_a as f64);
                let wb = ((ia + 1) as f64) / (n_a as f64);
                emit_cheb5_quad_face(
                    &mut k,
                    &[
                        g_k1_cyl[ic][ia],
                        g_k1_cyl[ic + 1][ia],
                        g_k1_cyl[ic + 1][ia + 1],
                        g_k1_cyl[ic][ia + 1],
                    ],
                    |u, v| eval_k1_cyl(ca + u * (cb - ca), wa + v * (wb - wa)).0,
                    k1_up_orient,
                    1,
                    1,
                    &mut worst_eta,
                    "bezier bull-nose k1 cyl",
                )?;
            }
        }

        // Top disc (`s = s_top`) split into Phi >= 0 half (`g_k1_cyl[n_c]`) + Phi <= 0 half (`v_rim[n_t]`):
        let p_top_c = from_loc(c_e, tx_e, ny_e, add(c_m, scale(a_m, s_top)));
        let v_top_c = k.vertex(p_top_c);
        let (_, av_top, bv_top, _) = coeffs_cyl(kap_e, s_top);
        let a0_top = bv_top.atan2(av_top);
        let top_n_w = vec_loc_to_w(tx_e, ny_e, a_m);
        let top_orient = check_orient(
            p_top_c,
            from_loc(
                c_e,
                tx_e,
                ny_e,
                add(c_m, add(scale(a_m, s_top), scale(e1, r_outer))),
            ),
            from_loc(
                c_e,
                tx_e,
                ny_e,
                add(c_m, add(scale(a_m, s_top), scale(e2, r_outer))),
            ),
            top_n_w,
        );
        for ia in 0..n_a {
            let wa = (ia as f64) / (n_a as f64);
            let wb = ((ia + 1) as f64) / (n_a as f64);
            // Phi >= 0 half: alpha from a0_top - pi/2 to a0_top + pi/2
            emit_cheb5_pole_tri_face(
                &mut k,
                &[v_top_c, g_k1_cyl[n_c][ia], g_k1_cyl[n_c][ia + 1]],
                |u, v| {
                    let al = a0_top - std::f64::consts::FRAC_PI_2
                        + (wa + v * (wb - wa)) * std::f64::consts::PI;
                    let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
                    from_loc(
                        c_e,
                        tx_e,
                        ny_e,
                        add(c_m, add(scale(a_m, s_top), scale(er, u * r_outer))),
                    )
                },
                top_orient,
                1,
                1,
                &mut worst_eta,
                "bezier bull-nose top disc pos",
            )?;
            // Phi <= 0 half: alpha from a0_top + pi/2 to a0_top + 3pi/2
            emit_cheb5_pole_tri_face(
                &mut k,
                &[v_top_c, v_rim[n_t][ia], v_rim[n_t][ia + 1]],
                |u, v| {
                    let al = a0_top
                        + std::f64::consts::FRAC_PI_2
                        + (wa + v * (wb - wa)) * std::f64::consts::PI;
                    let er = add(scale(e1, al.cos()), scale(e2, al.sin()));
                    from_loc(
                        c_e,
                        tx_e,
                        ny_e,
                        add(c_m, add(scale(a_m, s_top), scale(er, u * r_outer))),
                    )
                },
                top_orient,
                1,
                1,
                &mut worst_eta,
                "bezier bull-nose top disc neg",
            )?;
        }
    }

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.bezier_bull_nose_carried",
        worst_eta,
        r_tube,
    );
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

fn dual_rot_pose(
    ax_a_orig: P3,
    ax_a_u: P3,
    rate_a: f64,
    ax_b_orig: P3,
    ax_b_u: P3,
    rate_b: f64,
    t: f64,
) -> ([P3; 3], P3) {
    let cols_a = [
        rotate_dir([1.0, 0.0, 0.0], ax_a_u, rate_a * t),
        rotate_dir([0.0, 1.0, 0.0], ax_a_u, rate_a * t),
        rotate_dir([0.0, 0.0, 1.0], ax_a_u, rate_a * t),
    ];
    let cols = [
        rotate_dir(cols_a[0], ax_b_u, rate_b * t),
        rotate_dir(cols_a[1], ax_b_u, rate_b * t),
        rotate_dir(cols_a[2], ax_b_u, rate_b * t),
    ];
    let shift_a = sub(ax_a_orig, rotate_dir(ax_a_orig, ax_a_u, rate_a * t));
    let p0 = add(
        ax_b_orig,
        rotate_dir(sub(shift_a, ax_b_orig), ax_b_u, rate_b * t),
    );
    (cols, p0)
}

#[inline]
fn mat3_mul_vec(cols: &[P3; 3], v: P3) -> P3 {
    add(
        scale(cols[0], v[0]),
        add(scale(cols[1], v[1]), scale(cols[2], v[2])),
    )
}

#[inline]
fn mat3_t_mul_vec(cols: &[P3; 3], v: P3) -> P3 {
    [dot(cols[0], v), dot(cols[1], v), dot(cols[2], v)]
}

fn dual_rot_v_loc(
    ax_a_orig: P3,
    ax_a_u: P3,
    rate_a: f64,
    ax_b_orig: P3,
    ax_b_u: P3,
    rate_b: f64,
    t: f64,
) -> (P3, P3) {
    let wb_loc = scale(rotate_dir(ax_b_u, ax_a_u, -rate_a * t), rate_b);
    let wa_loc = scale(ax_a_u, rate_a);
    let d_ab_loc = rotate_dir(sub(ax_a_orig, ax_b_orig), ax_a_u, -rate_a * t);
    let v0 = sub(
        cross(wb_loc, sub(d_ab_loc, ax_a_orig)),
        cross(wa_loc, ax_a_orig),
    );
    (v0, add(wa_loc, wb_loc))
}

// ---------------------------------------------------------------------------
// Unified 2-D Planar Arrangement + Adaptive Cheb-5 Trimmed Shell Builder
// ---------------------------------------------------------------------------

fn solve_linear_dense(a: &mut [Vec<f64>], b: &mut [f64]) -> Option<Vec<f64>> {
    let n = b.len();
    if a.len() != n {
        return None;
    }
    for i in 0..n {
        if a[i].len() != n {
            return None;
        }
        let mut piv_r = i;
        let mut piv_v = a[i][i].abs();
        for (r, row) in a.iter().enumerate().skip(i + 1) {
            let v = row[i].abs();
            if v > piv_v {
                piv_v = v;
                piv_r = r;
            }
        }
        if piv_v <= TOL_REL_13 || !piv_v.is_finite() {
            return None;
        }
        if piv_r != i {
            a.swap(i, piv_r);
            b.swap(i, piv_r);
        }
        let diag = a[i][i];
        for r in (i + 1)..n {
            let f = a[r][i] / diag;
            if f == 0.0 {
                continue;
            }
            a[r][i] = 0.0;
            for c in (i + 1)..n {
                a[r][c] -= f * a[i][c];
            }
            b[r] -= f * b[i];
        }
    }
    let mut x = vec![0.0_f64; n];
    for i in (0..n).rev() {
        let mut sum = b[i];
        for c in (i + 1)..n {
            sum -= a[i][c] * x[c];
        }
        let v = sum / a[i][i];
        if !v.is_finite() {
            return None;
        }
        x[i] = v;
    }
    Some(x)
}

fn null_vec_1d(j_rows: &[Vec<f64>], dim: usize) -> Option<Vec<f64>> {
    if j_rows.len() + 1 != dim {
        return None;
    }
    // Householder QR on J^T (dim x (dim - 1)); last column of Q is the 1-D null vector.
    let cols = j_rows.len();
    let mut m = vec![vec![0.0_f64; cols]; dim];
    for (c, row) in j_rows.iter().enumerate() {
        if row.len() != dim {
            return None;
        }
        for r in 0..dim {
            m[r][c] = row[r];
        }
    }
    let mut q = vec![vec![0.0_f64; dim]; dim];
    for (i, row) in q.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for k in 0..cols {
        let mut norm2 = 0.0_f64;
        for row in m.iter().skip(k) {
            norm2 += row[k] * row[k];
        }
        let nrm = norm2.sqrt();
        if nrm <= TOL_REL_14 || !nrm.is_finite() {
            return None;
        }
        let sign = if m[k][k] >= 0.0 { 1.0 } else { -1.0 };
        let mut v = vec![0.0_f64; dim - k];
        for r in k..dim {
            v[r - k] = m[r][k];
        }
        v[0] += sign * nrm;
        let v2: f64 = v.iter().map(|x| x * x).sum();
        if v2 <= TOL_ZERO_28 {
            continue;
        }
        let beta = 2.0 / v2;
        for c in k..cols {
            let mut d = 0.0_f64;
            for r in k..dim {
                d += v[r - k] * m[r][c];
            }
            for r in k..dim {
                m[r][c] -= beta * d * v[r - k];
            }
        }
        for row in &mut q {
            let mut d = 0.0_f64;
            for c in k..dim {
                d += row[c] * v[c - k];
            }
            for c in k..dim {
                row[c] -= beta * d * v[c - k];
            }
        }
    }
    let mut out = vec![0.0_f64; dim];
    let mut n2 = 0.0_f64;
    for r in 0..dim {
        out[r] = q[r][dim - 1];
        n2 += out[r] * out[r];
    }
    let inv = n2.sqrt();
    if inv <= TOL_REL_14 || !inv.is_finite() {
        return None;
    }
    for x in &mut out {
        *x /= inv;
    }
    Some(out)
}

#[derive(Clone)]
struct RawCurve3D {
    p3: Vec<P3>,
    copies: Vec<(usize, Vec<[f64; 2]>)>,
    exact_seam: bool,
}

#[derive(Clone)]
struct SurfSeg2D {
    uv_pts: Vec<[f64; 2]>,
    v3_pts: Vec<usize>,
    v3_a: usize,
    v3_b: usize,
    exact_seam: bool,
}

struct ArrivedNode2D {
    uv: [f64; 2],
    v3: usize,
}

struct HalfEdge2D {
    seg_idx: usize,
    rev: bool,
    ang: f64,
    twin: usize,
    used: bool,
}

#[derive(Clone)]
struct PlanarLoop2D {
    uvs: Vec<[f64; 2]>,
    v3s: Vec<usize>,
    area: f64,
}

fn hypot2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn point_in_poly_uv(pt: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        if ((yi > pt[1]) != (yj > pt[1]))
            && (pt[0] < (xj - xi) * (pt[1] - yi) / (yj - yi + TOL_ZERO_30) + xi)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn interior_samples_uv(poly: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut ymin = f64::INFINITY;
    let mut ymax = f64::NEG_INFINITY;
    for p in poly {
        ymin = ymin.min(p[1]);
        ymax = ymax.max(p[1]);
    }
    let n = poly.len();
    let mut cands: Vec<(f64, [f64; 2])> = Vec::new();
    for frac in [0.5, 0.35, 0.65, 0.2, 0.8, 0.12, 0.88] {
        let y = ymin + frac * (ymax - ymin);
        let mut xs: Vec<f64> = Vec::new();
        for i in 0..n {
            let (x1, y1) = (poly[i][0], poly[i][1]);
            let (x2, y2) = (poly[(i + 1) % n][0], poly[(i + 1) % n][1]);
            if (y1 <= y && y < y2) || (y2 <= y && y < y1) {
                xs.push(x1 + (y - y1) * (x2 - x1) / (y2 - y1));
            }
        }
        xs.sort_by(|a, b| a.total_cmp(b));
        let mut j = 0usize;
        while j + 1 < xs.len() {
            let w = xs[j + 1] - xs[j];
            if w > TOL_REL_9 {
                cands.push((w, [0.5 * (xs[j] + xs[j + 1]), y]));
            }
            j += 2;
        }
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));
    if !cands.is_empty() {
        return cands.into_iter().take(3).map(|c| c.1).collect();
    }
    let mut cx = 0.0_f64;
    let mut cy = 0.0_f64;
    for p in poly {
        cx += p[0];
        cy += p[1];
    }
    let inv = 1.0 / (n.max(1) as f64);
    vec![[cx * inv, cy * inv]]
}

fn seg_seg_cross_2d(
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
    d: [f64; 2],
) -> Option<(f64, f64, [f64; 2])> {
    let (ax, ay) = (a[0], a[1]);
    let (bx, by) = (b[0], b[1]);
    let (cx, cy) = (c[0], c[1]);
    let (dx, dy) = (d[0], d[1]);
    let den = (bx - ax) * (dy - cy) - (by - ay) * (dx - cx);
    if den.abs() < TOL_REL_14 {
        return None;
    }
    let t = ((cx - ax) * (dy - cy) - (cy - ay) * (dx - cx)) / den;
    let u = ((cx - ax) * (by - ay) - (cy - ay) * (bx - ax)) / den;
    if t > TOL_REL_5 && t < 1.0 - TOL_REL_5 && u > TOL_REL_5 && u < 1.0 - TOL_REL_5 {
        Some((t, u, [ax + t * (bx - ax), ay + t * (by - ay)]))
    } else {
        None
    }
}

fn segs_cross_strict_uv(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let cross2 = |o: [f64; 2], p: [f64; 2], q: [f64; 2]| -> f64 {
        (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0])
    };
    let d1 = cross2(c, d, a);
    let d2 = cross2(c, d, b);
    let d3 = cross2(a, b, c);
    let d4 = cross2(a, b, d);
    d1 * d2 < -TOL_ZERO_22 && d3 * d4 < -TOL_ZERO_22
}

fn extract_planar_loops_2d(segs: &[SurfSeg2D], tol_uv: f64) -> Vec<PlanarLoop2D> {
    let mut nodes: Vec<ArrivedNode2D> = Vec::new();
    let mut get_node = |uv: [f64; 2], v3: usize| -> usize {
        for (i, n) in nodes.iter().enumerate() {
            if n.v3 == v3 && hypot2(uv, n.uv) < tol_uv {
                return i;
            }
        }
        nodes.push(ArrivedNode2D { uv, v3 });
        nodes.len() - 1
    };

    let mut hes: Vec<HalfEdge2D> = Vec::new();
    let mut adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (si, seg) in segs.iter().enumerate() {
        let pts = &seg.uv_pts;
        if pts.len() < 2 {
            continue;
        }
        let na = get_node(pts[0], seg.v3_a);
        let nb = get_node(pts[pts.len() - 1], seg.v3_b);
        if na == nb && pts.len() <= 2 {
            continue;
        }
        let p0 = pts[0];
        let mut p1 = pts[1];
        for p in pts.iter().skip(1) {
            if hypot2(*p, p0) > TOL_REL_10 {
                p1 = *p;
                break;
            }
        }
        let q0 = pts[pts.len() - 1];
        let mut q1 = pts[pts.len() - 2];
        for p in pts.iter().rev().skip(1) {
            if hypot2(*p, q0) > TOL_REL_10 {
                q1 = *p;
                break;
            }
        }
        let ang_f = (p1[1] - p0[1]).atan2(p1[0] - p0[0]);
        let ang_b = (q1[1] - q0[1]).atan2(q1[0] - q0[0]);
        let hf = hes.len();
        let hb = hf + 1;
        hes.push(HalfEdge2D {
            seg_idx: si,
            rev: false,
            ang: ang_f,
            twin: hb,
            used: false,
        });
        hes.push(HalfEdge2D {
            seg_idx: si,
            rev: true,
            ang: ang_b,
            twin: hf,
            used: false,
        });
        adj.entry(na).or_default().push(hf);
        adj.entry(nb).or_default().push(hb);
    }

    let mut next_map: Vec<usize> = vec![0; hes.len()];
    for hlist in adj.values_mut() {
        hlist.sort_by(|&a, &b| hes[a].ang.total_cmp(&hes[b].ang));
        let m = hlist.len();
        for (pos, &hi) in hlist.iter().enumerate() {
            let next_hi = hlist[(pos + m - 1) % m];
            next_map[hes[hi].twin] = next_hi;
        }
    }

    let mut out = Vec::new();
    for hi in 0..hes.len() {
        if hes[hi].used {
            continue;
        }
        let mut lp: Vec<(usize, bool)> = Vec::new();
        let mut cur = hi;
        let mut ok = true;
        for _ in 0..(hes.len() + 4) {
            if hes[cur].used {
                ok = cur == hi;
                break;
            }
            hes[cur].used = true;
            lp.push((hes[cur].seg_idx, hes[cur].rev));
            cur = next_map[cur];
            if cur == hi {
                break;
            }
        }
        if !ok || cur != hi || lp.is_empty() {
            continue;
        }
        let mut uvs: Vec<[f64; 2]> = Vec::new();
        let mut v3s: Vec<usize> = Vec::new();
        for &(si, rev) in &lp {
            let seg = &segs[si];
            if rev {
                let m = seg.uv_pts.len();
                for j in (1..m).rev() {
                    uvs.push(seg.uv_pts[j]);
                    v3s.push(if j == m - 1 { seg.v3_b } else { seg.v3_pts[j] });
                }
            } else {
                let m = seg.uv_pts.len();
                for j in 0..(m - 1) {
                    uvs.push(seg.uv_pts[j]);
                    v3s.push(if j == 0 { seg.v3_a } else { seg.v3_pts[j] });
                }
            }
        }
        if uvs.len() < 3 {
            continue;
        }
        let tup: Vec<(f64, f64)> = uvs.iter().map(|p| (p[0], p[1])).collect();
        let area = signed_area_2d(&tup);
        if area.abs() <= TOL_REL_10 {
            continue;
        }
        out.push(PlanarLoop2D { uvs, v3s, area });
    }
    out
}

fn chord_clear_in_poly(
    a: [f64; 2],
    b: [f64; 2],
    outer: &[[f64; 2]],
    holes: &[&[[f64; 2]]],
    extra_chord: Option<([f64; 2], [f64; 2])>,
) -> bool {
    if hypot2(a, b) <= TOL_REL_10 {
        return false;
    }
    let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    if !point_in_poly_uv(mid, outer) {
        return false;
    }
    for h in holes {
        if point_in_poly_uv(mid, h) {
            return false;
        }
    }
    for ring in std::iter::once(outer).chain(holes.iter().copied()) {
        let m = ring.len();
        for i in 0..m {
            let p0 = ring[i];
            let p1 = ring[(i + 1) % m];
            if segs_cross_strict_uv(a, b, p0, p1) {
                return false;
            }
        }
    }
    if let Some((c, d)) = extra_chord {
        if segs_cross_strict_uv(a, b, c, d) {
            return false;
        }
    }
    true
}

fn split_loop_at_repeated_v3(lp: PlanarLoop2D) -> Vec<PlanarLoop2D> {
    let mut stack = vec![lp];
    let mut done = Vec::new();
    while let Some(cur) = stack.pop() {
        let n = cur.uvs.len();
        if n < 3 {
            continue;
        }
        let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
        let mut split_pair: Option<(usize, usize)> = None;
        for (idx, &v3) in cur.v3s.iter().enumerate() {
            if v3 == usize::MAX {
                continue;
            }
            if let Some(&prev) = seen.get(&v3) {
                split_pair = Some((prev, idx));
                break;
            }
            seen.insert(v3, idx);
        }
        if let Some((i, j)) = split_pair {
            let mut u1 = Vec::new();
            let mut v1 = Vec::new();
            for k in i..j {
                u1.push(cur.uvs[k]);
                v1.push(cur.v3s[k]);
            }
            let mut u2 = Vec::new();
            let mut v2 = Vec::new();
            for k in j..n {
                u2.push(cur.uvs[k]);
                v2.push(cur.v3s[k]);
            }
            for k in 0..i {
                u2.push(cur.uvs[k]);
                v2.push(cur.v3s[k]);
            }
            for (us, vs) in [(u1, v1), (u2, v2)] {
                if us.len() >= 3 {
                    let tup: Vec<(f64, f64)> = us.iter().map(|p| (p[0], p[1])).collect();
                    let area = signed_area_2d(&tup);
                    if area > TOL_REL_10 {
                        stack.push(PlanarLoop2D {
                            uvs: us,
                            v3s: vs,
                            area,
                        });
                    }
                }
            }
        } else {
            done.push(cur);
        }
    }
    done
}

fn resolve_holes_to_simple(
    outer: PlanarLoop2D,
    holes: Vec<PlanarLoop2D>,
) -> Result<Vec<PlanarLoop2D>, Cause> {
    let mut work: Vec<(PlanarLoop2D, Vec<PlanarLoop2D>)> = vec![(outer, holes)];
    let mut out: Vec<PlanarLoop2D> = Vec::new();
    let mut guard = 0usize;
    while let Some((olp, mut hlist)) = work.pop() {
        guard += 1;
        if guard > 64 {
            return Err(refuse(
                RefusalKind::Conditioning,
                "hole split guard exceeded",
            ));
        }
        if hlist.is_empty() {
            out.extend(split_loop_at_repeated_v3(olp));
            continue;
        }
        let mut picked: Option<(usize, usize, usize, usize, usize)> = None;
        for h_pick in 0..hlist.len() {
            let hlp = &hlist[h_pick];
            let h_refs: Vec<&[[f64; 2]]> = hlist
                .iter()
                .enumerate()
                .filter(|&(idx, _)| idx != h_pick)
                .map(|(_, h)| h.uvs.as_slice())
                .collect();
            let mut all_holes = Vec::with_capacity(h_refs.len() + 1);
            all_holes.push(hlp.uvs.as_slice());
            all_holes.extend(h_refs);

            let mut cands: Vec<(f64, usize, usize)> = Vec::new();
            for (oi, o_uv) in olp.uvs.iter().enumerate() {
                for (hi, h_uv) in hlp.uvs.iter().enumerate() {
                    cands.push((hypot2(*o_uv, *h_uv), oi, hi));
                }
            }
            cands.sort_by(|a, b| a.0.total_cmp(&b.0));

            let find_pair = |excl: Option<(usize, usize)>,
                             extra: Option<([f64; 2], [f64; 2])>|
             -> Option<(usize, usize)> {
                for &(_, oi, hi) in &cands {
                    if let Some((eo, eh)) = excl {
                        if oi == eo || hi == eh {
                            continue;
                        }
                    }
                    if olp.v3s[oi] != usize::MAX && olp.v3s[oi] == hlp.v3s[hi] {
                        continue;
                    }
                    if chord_clear_in_poly(olp.uvs[oi], hlp.uvs[hi], &olp.uvs, &all_holes, extra) {
                        return Some((oi, hi));
                    }
                }
                None
            };

            let Some((o1, h1)) = find_pair(None, None) else {
                continue;
            };
            let extra1 = Some((olp.uvs[o1], hlp.uvs[h1]));
            if let Some((o2, h2)) = find_pair(Some((o1, h1)), extra1) {
                picked = Some((h_pick, o1, h1, o2, h2));
                break;
            }
        }
        let Some((h_pick, o1, h1, o2, h2)) = picked else {
            return Err(refuse(
                RefusalKind::Conditioning,
                "no first hole bridge chord",
            ));
        };
        let hlp = hlist.remove(h_pick);

        let no = olp.uvs.len();
        let nh = hlp.uvs.len();
        let build_splice =
            |o_start: usize, o_end: usize, h_start: usize, h_end: usize| -> PlanarLoop2D {
                let mut uvs = Vec::new();
                let mut v3s = Vec::new();
                let mut idx = o_start;
                loop {
                    uvs.push(olp.uvs[idx]);
                    v3s.push(olp.v3s[idx]);
                    if idx == o_end {
                        break;
                    }
                    idx = (idx + 1) % no;
                }
                let mut hidx = h_start;
                loop {
                    uvs.push(hlp.uvs[hidx]);
                    v3s.push(hlp.v3s[hidx]);
                    if hidx == h_end {
                        break;
                    }
                    hidx = (hidx + 1) % nh;
                }
                let tup: Vec<(f64, f64)> = uvs.iter().map(|p| (p[0], p[1])).collect();
                let area = signed_area_2d(&tup);
                PlanarLoop2D { uvs, v3s, area }
            };

        let loop_a = build_splice(o1, o2, h2, h1);
        let loop_b = build_splice(o2, o1, h1, h2);
        let mut ha = Vec::new();
        let mut hb = Vec::new();
        for rem in hlist {
            if point_in_poly_uv(rem.uvs[0], &loop_a.uvs) {
                ha.push(rem);
            } else {
                hb.push(rem);
            }
        }
        if loop_a.area > TOL_REL_10 {
            work.push((loop_a, ha));
        }
        if loop_b.area > TOL_REL_10 {
            work.push((loop_b, hb));
        }
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn build_trimmed_authored_k<EvalP, EvalPN, IsActive>(
    n_surfs: usize,
    periodic_u: &[bool],
    periodic_v: &[bool],
    raw_curves: Vec<RawCurve3D>,
    r_scale: f64,
    v3_tol: f64,
    traced_split_tol: f64,
    exact_split_tol: f64,
    arrange_tol: f64,
    eval_p: EvalP,
    eval_pn: EvalPN,
    is_active: IsActive,
    grade_tag: &'static str,
) -> Result<SolidSweepOutput, Cause>
where
    EvalP: Fn(usize, f64, f64) -> P3,
    EvalPN: Fn(usize, f64, f64) -> (P3, P3),
    IsActive: Fn(usize, &[[f64; 2]]) -> bool,
{
    let mut verts_3d: Vec<P3> = Vec::new();
    fn intern_v3(verts_3d: &mut Vec<P3>, v3_tol: f64, pt3: P3) -> usize {
        for (i, &p) in verts_3d.iter().enumerate() {
            if norm(sub(pt3, p)) < v3_tol {
                return i;
            }
        }
        verts_3d.push(pt3);
        verts_3d.len() - 1
    }

    // Synchronous periodic wrap splitting across all copies of each raw curve.
    let mut surf_segs: Vec<Vec<SurfSeg2D>> = vec![Vec::new(); n_surfs];
    for rc in &raw_curves {
        let p3s = &rc.p3;
        if p3s.len() < 2 {
            continue;
        }
        let rc_v3: Vec<usize> = p3s
            .iter()
            .map(|&p| intern_v3(&mut verts_3d, v3_tol, p))
            .collect();
        let mut events: Vec<(usize, f64)> = Vec::new();
        for &(k, ref uvs) in &rc.copies {
            for i in 0..(uvs.len() - 1) {
                if periodic_u[k] {
                    let (u0, u1) = (uvs[i][0], uvs[i + 1][0]);
                    if (u1 - u0).abs() > 0.5 {
                        let tf = if u1 - u0 > 0.5 {
                            -u0 / ((u1 - 1.0) - u0)
                        } else {
                            (1.0 - u0) / ((u1 + 1.0) - u0)
                        };
                        events.push((i, tf.clamp(0.0, 1.0)));
                    }
                }
                if periodic_v[k] {
                    let (v0, v1) = (uvs[i][1], uvs[i + 1][1]);
                    if (v1 - v0).abs() > 0.5 {
                        let tf = if v1 - v0 > 0.5 {
                            -v0 / ((v1 - 1.0) - v0)
                        } else {
                            (1.0 - v0) / ((v1 + 1.0) - v0)
                        };
                        events.push((i, tf.clamp(0.0, 1.0)));
                    }
                }
            }
        }
        events.sort_by(|a, b| (a.0 as f64 + a.1).total_cmp(&(b.0 as f64 + b.1)));
        let mut uevents: Vec<(usize, f64)> = Vec::new();
        for (i, tf) in events {
            let cur_p = (i as f64) + tf;
            if let Some(&(li, ltf)) = uevents.last() {
                if (cur_p - ((li as f64) + ltf)).abs() <= TOL_REL_6 {
                    continue;
                }
            }
            uevents.push((i, tf));
        }
        let mut sub_ranges: Vec<((usize, f64), (usize, f64))> = Vec::new();
        let mut cur_pos = (0usize, 0.0_f64);
        for (i, tf) in uevents {
            if ((i as f64) + tf) - ((cur_pos.0 as f64) + cur_pos.1) > TOL_REL_6 {
                sub_ranges.push((cur_pos, (i, tf)));
                cur_pos = (i, tf);
            }
        }
        if ((p3s.len() - 1) as f64) - ((cur_pos.0 as f64) + cur_pos.1) > TOL_REL_6 {
            sub_ranges.push((cur_pos, (p3s.len() - 1, 0.0)));
        }

        let interp_2d = |uvs: &[[f64; 2]], idx: usize, t: f64, pu: bool, pv: bool| -> [f64; 2] {
            if t <= TOL_REL_12 {
                return uvs[idx];
            }
            if t >= 1.0 - TOL_REL_12 {
                return uvs[idx + 1];
            }
            let (u0, v0) = (uvs[idx][0], uvs[idx][1]);
            let (u1, v1) = (uvs[idx + 1][0], uvs[idx + 1][1]);
            let u_out = if pu && (u1 - u0).abs() > 0.5 {
                let ui = if u1 - u0 > 0.5 {
                    u0 + t * ((u1 - 1.0) - u0)
                } else {
                    u0 + t * ((u1 + 1.0) - u0)
                };
                if ui.abs() < TOL_REL_9 {
                    0.0
                } else if (ui - 1.0).abs() < TOL_REL_9 {
                    1.0
                } else {
                    ui.rem_euclid(1.0)
                }
            } else {
                u0 + t * (u1 - u0)
            };
            let v_out = if pv && (v1 - v0).abs() > 0.5 {
                let vi = if v1 - v0 > 0.5 {
                    v0 + t * ((v1 - 1.0) - v0)
                } else {
                    v0 + t * ((v1 + 1.0) - v0)
                };
                if vi.abs() < TOL_REL_9 {
                    0.0
                } else if (vi - 1.0).abs() < TOL_REL_9 {
                    1.0
                } else {
                    vi.rem_euclid(1.0)
                }
            } else {
                v0 + t * (v1 - v0)
            };
            [u_out, v_out]
        };

        for ((i0, t0_), (i1, t1_)) in sub_ranges {
            let pa = if t0_ <= TOL_REL_12 {
                p3s[i0]
            } else if t0_ >= 1.0 - TOL_REL_12 {
                p3s[i0 + 1]
            } else {
                add(p3s[i0], scale(sub(p3s[i0 + 1], p3s[i0]), t0_))
            };
            let pb = if t1_ <= TOL_REL_12 {
                p3s[i1]
            } else if t1_ >= 1.0 - TOL_REL_12 {
                p3s[i1 + 1]
            } else {
                add(p3s[i1], scale(sub(p3s[i1 + 1], p3s[i1]), t1_))
            };
            let va = if t0_ <= TOL_REL_12 {
                rc_v3[i0]
            } else if t0_ >= 1.0 - TOL_REL_12 {
                rc_v3[i0 + 1]
            } else {
                intern_v3(&mut verts_3d, v3_tol, pa)
            };
            let vb = if t1_ <= TOL_REL_12 {
                rc_v3[i1]
            } else if t1_ >= 1.0 - TOL_REL_12 {
                rc_v3[i1 + 1]
            } else {
                intern_v3(&mut verts_3d, v3_tol, pb)
            };
            let mut sub_v3 = Vec::with_capacity(i1 - i0 + 2);
            sub_v3.push(va);
            for (m, &v3m) in rc_v3.iter().enumerate().take(i1 + 1).skip(i0 + 1) {
                if m == i1 && t1_ <= TOL_REL_12 {
                    continue;
                }
                sub_v3.push(v3m);
            }
            sub_v3.push(vb);
            for &(k, ref uvs) in &rc.copies {
                let mut sub_uv = Vec::with_capacity(i1 - i0 + 2);
                sub_uv.push(interp_2d(uvs, i0, t0_, periodic_u[k], periodic_v[k]));
                for (m, &uv) in uvs.iter().enumerate().take(i1 + 1).skip(i0 + 1) {
                    if m == i1 && t1_ <= TOL_REL_12 {
                        continue;
                    }
                    sub_uv.push(uv);
                }
                sub_uv.push(interp_2d(uvs, i1, t1_, periodic_u[k], periodic_v[k]));
                if periodic_u[k] && sub_uv.len() >= 2 {
                    if (sub_uv[1][0] - sub_uv[0][0]).abs() > 0.5 {
                        sub_uv[0][0] = if sub_uv[1][0] > 0.5 { 1.0 } else { 0.0 };
                    }
                    let l = sub_uv.len();
                    if (sub_uv[l - 1][0] - sub_uv[l - 2][0]).abs() > 0.5 {
                        sub_uv[l - 1][0] = if sub_uv[l - 2][0] > 0.5 { 1.0 } else { 0.0 };
                    }
                }
                if periodic_v[k] && sub_uv.len() >= 2 {
                    if (sub_uv[1][1] - sub_uv[0][1]).abs() > 0.5 {
                        sub_uv[0][1] = if sub_uv[1][1] > 0.5 { 1.0 } else { 0.0 };
                    }
                    let l = sub_uv.len();
                    if (sub_uv[l - 1][1] - sub_uv[l - 2][1]).abs() > 0.5 {
                        sub_uv[l - 1][1] = if sub_uv[l - 2][1] > 0.5 { 1.0 } else { 0.0 };
                    }
                }
                surf_segs[k].push(SurfSeg2D {
                    uv_pts: sub_uv,
                    v3_pts: sub_v3.clone(),
                    v3_a: va,
                    v3_b: vb,
                    exact_seam: rc.exact_seam,
                });
            }
        }
    }

    // Pass 1: find interior 2-D crossings on each surface and record 3-D vertex positions.
    let mut cross_pts: Vec<(usize, P3)> = Vec::new();
    for (k, segs) in surf_segs.iter().enumerate() {
        for i in 0..segs.len() {
            let ui = &segs[i].uv_pts;
            for j in (i + 1)..segs.len() {
                let uj = &segs[j].uv_pts;
                for ii in 0..(ui.len() - 1) {
                    for jj in 0..(uj.len() - 1) {
                        if let Some((_, _, puv)) =
                            seg_seg_cross_2d(ui[ii], ui[ii + 1], uj[jj], uj[jj + 1])
                        {
                            let p3 = eval_p(k, puv[0], puv[1]);
                            let v3 = intern_v3(&mut verts_3d, v3_tol, p3);
                            cross_pts.push((v3, verts_3d[v3]));
                        }
                    }
                }
            }
        }
    }
    // Pass 1b: propagate T-junction endpoints onto twin surface copies (e.g. v_cut on U*M*).
    for segs in &surf_segs {
        let mut pts_k: Vec<([f64; 2], usize)> = Vec::with_capacity(segs.len() * 2);
        for s in segs {
            pts_k.push((s.uv_pts[0], s.v3_a));
            pts_k.push((s.uv_pts[s.uv_pts.len() - 1], s.v3_b));
        }
        for s in segs {
            let uvs = &s.uv_pts;
            let mut cum = Vec::with_capacity(uvs.len());
            cum.push(0.0_f64);
            for i in 0..(uvs.len() - 1) {
                cum.push(cum[i] + hypot2(uvs[i], uvs[i + 1]));
            }
            let tot = cum[cum.len() - 1];
            if tot < TOL_REL_12 {
                continue;
            }
            let tol_s = if s.exact_seam {
                exact_split_tol
            } else {
                traced_split_tol
            };
            for &(puv, pv3) in &pts_k {
                if (pv3 == s.v3_a && hypot2(puv, uvs[0]) < traced_split_tol)
                    || (pv3 == s.v3_b && hypot2(puv, uvs[uvs.len() - 1]) < traced_split_tol)
                {
                    continue;
                }
                for i in 0..(uvs.len() - 1) {
                    let (dx, dy) = (uvs[i + 1][0] - uvs[i][0], uvs[i + 1][1] - uvs[i][1]);
                    let l2 = dx * dx + dy * dy;
                    if l2 < TOL_ZERO_24 {
                        continue;
                    }
                    let t = (((puv[0] - uvs[i][0]) * dx + (puv[1] - uvs[i][1]) * dy) / l2)
                        .clamp(0.0, 1.0);
                    let d = (puv[0] - (uvs[i][0] + t * dx)).hypot(puv[1] - (uvs[i][1] + t * dy));
                    let cs = cum[i] + t * (cum[i + 1] - cum[i]);
                    if d < tol_s && cs > TOL_REL_5 * tot && cs < (1.0 - TOL_REL_5) * tot {
                        cross_pts.push((pv3, verts_3d[pv3]));
                        break;
                    }
                }
            }
        }
    }

    // Pass 2: split segments at T-junctions on the same surface and propagated crossings.
    let mut split_all: Vec<Vec<SurfSeg2D>> = Vec::with_capacity(n_surfs);
    for (k, segs) in surf_segs.iter().enumerate() {
        let mut pts_k: Vec<([f64; 2], usize)> = Vec::with_capacity(segs.len() * 2);
        for s in segs {
            pts_k.push((s.uv_pts[0], s.v3_a));
            pts_k.push((s.uv_pts[s.uv_pts.len() - 1], s.v3_b));
        }
        let mut out_k = Vec::new();
        for s in segs {
            let uvs = &s.uv_pts;
            let p3a = eval_p(k, uvs[0][0], uvs[0][1]);
            let p3b = eval_p(k, uvs[uvs.len() - 1][0], uvs[uvs.len() - 1][1]);
            let mut cum = Vec::with_capacity(uvs.len());
            cum.push(0.0_f64);
            for i in 0..(uvs.len() - 1) {
                cum.push(cum[i] + hypot2(uvs[i], uvs[i + 1]));
            }
            let tot = cum[cum.len() - 1];
            if tot < TOL_REL_8 && norm(sub(p3b, p3a)) < TOL_REL_6 * r_scale {
                continue;
            }
            if tot < TOL_REL_12 {
                continue;
            }
            let tol_s = if s.exact_seam {
                exact_split_tol
            } else {
                traced_split_tol
            };
            let mut cuts: Vec<(f64, [f64; 2], usize)> = Vec::new();
            for &(puv, pv3) in &pts_k {
                if pv3 == s.v3_a && hypot2(puv, uvs[0]) < traced_split_tol {
                    continue;
                }
                if pv3 == s.v3_b && hypot2(puv, uvs[uvs.len() - 1]) < traced_split_tol {
                    continue;
                }
                let mut best_d = tol_s;
                let mut best_hit: Option<(f64, [f64; 2])> = None;
                for i in 0..(uvs.len() - 1) {
                    let (x0, y0) = (uvs[i][0], uvs[i][1]);
                    let (x1, y1) = (uvs[i + 1][0], uvs[i + 1][1]);
                    let (dx, dy) = (x1 - x0, y1 - y0);
                    let l2 = dx * dx + dy * dy;
                    if l2 < TOL_ZERO_24 {
                        continue;
                    }
                    let t = (((puv[0] - x0) * dx + (puv[1] - y0) * dy) / l2).clamp(0.0, 1.0);
                    let px = x0 + t * dx;
                    let py = y0 + t * dy;
                    let d = (puv[0] - px).hypot(puv[1] - py);
                    if d < best_d {
                        best_d = d;
                        best_hit = Some((cum[i] + t * (cum[i + 1] - cum[i]), [px, py]));
                    }
                }
                if let Some((cs, cuv)) = best_hit {
                    if cs > TOL_REL_5 * tot && cs < (1.0 - TOL_REL_5) * tot {
                        cuts.push((cs, cuv, pv3));
                    }
                }
            }
            if !cross_pts.is_empty() {
                let p3_seg: Vec<P3> = uvs.iter().map(|uv| eval_p(k, uv[0], uv[1])).collect();
                for &(cv3, cp3) in &cross_pts {
                    if cv3 == s.v3_a || cv3 == s.v3_b {
                        continue;
                    }
                    let mut best_d3 = (5.0e-4 * r_scale).min(0.25 * r_scale);
                    let mut best_hit: Option<(f64, [f64; 2])> = None;
                    for i in 0..(uvs.len() - 1) {
                        let dv = sub(p3_seg[i + 1], p3_seg[i]);
                        let l2 = dot(dv, dv);
                        if l2 < TOL_ZERO_20 {
                            continue;
                        }
                        let t = (dot(sub(cp3, p3_seg[i]), dv) / l2).clamp(0.0, 1.0);
                        let d3 = norm(sub(cp3, add(p3_seg[i], scale(dv, t))));
                        if d3 < best_d3 {
                            best_d3 = d3;
                            let uv_i = [
                                uvs[i][0] + t * (uvs[i + 1][0] - uvs[i][0]),
                                uvs[i][1] + t * (uvs[i + 1][1] - uvs[i][1]),
                            ];
                            best_hit = Some((cum[i] + t * (cum[i + 1] - cum[i]), uv_i));
                        }
                    }
                    if let Some((cs, cuv)) = best_hit {
                        if cs > TOL_REL_5 * tot && cs < (1.0 - TOL_REL_5) * tot {
                            cuts.push((cs, cuv, cv3));
                        }
                    }
                }
            }
            if cuts.is_empty() {
                out_k.push(s.clone());
                continue;
            }
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut uniq: Vec<(f64, [f64; 2], usize)> = Vec::new();
            for c in cuts {
                if let Some(last) = uniq.last() {
                    if (c.0 - last.0).abs() <= TOL_REL_6 * tot {
                        continue;
                    }
                }
                uniq.push(c);
            }
            let mut ps = 0.0_f64;
            let mut puv = uvs[0];
            let mut pv3 = s.v3_a;
            for (cs, cuv, cv3) in uniq {
                let mut sub_uv = vec![puv];
                let mut sub_v3 = vec![pv3];
                for (i, &uv) in uvs.iter().enumerate() {
                    if cum[i] > ps && cum[i] < cs {
                        sub_uv.push(uv);
                        sub_v3.push(s.v3_pts[i]);
                    }
                }
                sub_uv.push(cuv);
                sub_v3.push(cv3);
                out_k.push(SurfSeg2D {
                    uv_pts: sub_uv,
                    v3_pts: sub_v3,
                    v3_a: pv3,
                    v3_b: cv3,
                    exact_seam: s.exact_seam,
                });
                ps = cs;
                puv = cuv;
                pv3 = cv3;
            }
            let mut sub_uv = vec![puv];
            let mut sub_v3 = vec![pv3];
            for (i, &uv) in uvs.iter().enumerate() {
                if cum[i] > ps && cum[i] < tot {
                    sub_uv.push(uv);
                    sub_v3.push(s.v3_pts[i]);
                }
            }
            sub_uv.push(uvs[uvs.len() - 1]);
            sub_v3.push(s.v3_b);
            out_k.push(SurfSeg2D {
                uv_pts: sub_uv,
                v3_pts: sub_v3,
                v3_a: pv3,
                v3_b: s.v3_b,
                exact_seam: s.exact_seam,
            });
        }
        split_all.push(out_k);
    }

    // Extract active faces on every surface, resolve holes/pinch-splits, and assign missing interior v3s cleanly.
    let mut ak = AuthoredK::default();
    let mut v3_to_ak: Vec<Option<usize>> = vec![None; verts_3d.len()];
    let mut active_faces: Vec<(usize, PlanarLoop2D)> = Vec::new();
    for (k, segs) in split_all.iter().enumerate() {
        let loops = extract_planar_loops_2d(segs, arrange_tol);
        let mut outers: Vec<(PlanarLoop2D, bool)> = Vec::new();
        let mut holes: Vec<PlanarLoop2D> = Vec::new();
        for lp in loops {
            if lp.area > 0.0 {
                let samples = interior_samples_uv(&lp.uvs);
                let active = is_active(k, &samples);
                outers.push((lp, active));
            } else {
                holes.push(lp);
            }
        }
        // Attach each CW hole loop to the smallest active outer loop enclosing it (whose inner side is the hole).
        let mut hole_groups: Vec<Vec<PlanarLoop2D>> = vec![Vec::new(); outers.len()];
        for h in holes {
            let h_pt = interior_samples_uv(&h.uvs)[0];
            let mut best_idx: Option<(f64, usize)> = None;
            for (oi, (olp, _)) in outers.iter().enumerate() {
                if olp.area > -h.area && point_in_poly_uv(h_pt, &olp.uvs) {
                    if best_idx.is_none_or(|(ba, _)| olp.area < ba) {
                        best_idx = Some((olp.area, oi));
                    }
                }
            }
            if let Some((_, oi)) = best_idx {
                if outers[oi].1 {
                    hole_groups[oi].push(h);
                }
            }
        }
        for ((olp, active), hlist) in outers.into_iter().zip(hole_groups.into_iter()) {
            if !active {
                continue;
            }
            let simple_list = resolve_holes_to_simple(olp, hlist)?;
            for slp in simple_list {
                active_faces.push((k, slp));
            }
        }
    }

    if active_faces.is_empty() {
        return Err(refuse(
            RefusalKind::Conditioning,
            "trimmed arrange produced zero active faces",
        ));
    }

    // Ensure every interior polyline vertex gets its exact shared v3 ID via 3-D point interning
    // (two adjacent surfaces trace the exact same raw curve, so their interior p3s agree to v3_tol).
    for (k, slp) in &mut active_faces {
        for i in 0..slp.uvs.len() {
            if slp.v3s[i] == usize::MAX {
                let p3 = eval_p(*k, slp.uvs[i][0], slp.uvs[i][1]);
                let v3 = intern_v3(&mut verts_3d, v3_tol, p3);
                slp.v3s[i] = v3;
            }
        }
        if v3_to_ak.len() < verts_3d.len() {
            v3_to_ak.resize(verts_3d.len(), None);
        }
    }

    // Emit each simple face with adaptive Cheb-5 RationalNet!
    let mut worst_eta = 0.0_f64;
    let h_fd = TOL_REL_6;
    for (k, mut slp) in active_faces {
        let samples = interior_samples_uv(&slp.uvs);
        let pt_in = samples[0];
        let (_, n_in) = eval_pn(k, pt_in[0], pt_in[1]);
        let pu = scale(
            sub(
                eval_p(k, (pt_in[0] + h_fd).min(1.0), pt_in[1]),
                eval_p(k, (pt_in[0] - h_fd).max(0.0), pt_in[1]),
            ),
            1.0 / ((pt_in[0] + h_fd).min(1.0) - (pt_in[0] - h_fd).max(0.0)).max(TOL_REL_12),
        );
        let pv = scale(
            sub(
                eval_p(k, pt_in[0], (pt_in[1] + h_fd).min(1.0)),
                eval_p(k, pt_in[0], (pt_in[1] - h_fd).max(0.0)),
            ),
            1.0 / ((pt_in[1] + h_fd).min(1.0) - (pt_in[1] - h_fd).max(0.0)).max(TOL_REL_12),
        );
        if dot(cross(pu, pv), n_in) < 0.0 {
            slp.uvs.reverse();
            slp.v3s.reverse();
        }
        // Collapse consecutive identical v3 vertices if any micro-step collapsed to v3_tol.
        let mut clean_uv: Vec<[f64; 2]> = Vec::with_capacity(slp.uvs.len());
        let mut clean_v3: Vec<usize> = Vec::with_capacity(slp.v3s.len());
        for (uv, v3) in slp.uvs.into_iter().zip(slp.v3s.into_iter()) {
            if clean_v3.last().copied() == Some(v3) {
                continue;
            }
            clean_uv.push(uv);
            clean_v3.push(v3);
        }
        while clean_v3.len() >= 2 && clean_v3.first() == clean_v3.last() {
            clean_v3.pop();
            clean_uv.pop();
        }
        if clean_v3.len() < 3 {
            continue;
        }
        let uv_tuples: Vec<(f64, f64)> = clean_uv.iter().map(|p| (p[0], p[1])).collect();
        if !is_simple_2d(&uv_tuples) || (clean_uv.len() > 4 && earclip_checked(&uv_tuples).is_err())
        {
            return Err(refuse(
                RefusalKind::Conditioning,
                "trimmed arranged loop failed simple polygon / earclip check",
            ));
        }
        if grade_tag == "solid_sweep.torus_dual_rot_trimmed" {
            let p3s: Vec<P3> = clean_uv.iter().map(|uv| eval_p(k, uv[0], uv[1])).collect();
            let sag_tol = TOL_REL_6 * r_scale;
            let n_seg = clean_uv.len();
            for i in 0..n_seg {
                let j = (i + 1) % n_seg;
                let mid_uv = [
                    0.5 * (clean_uv[i][0] + clean_uv[j][0]),
                    0.5 * (clean_uv[i][1] + clean_uv[j][1]),
                ];
                let p_mid = eval_p(k, mid_uv[0], mid_uv[1]);
                let chord_mid = [
                    0.5 * (p3s[i][0] + p3s[j][0]),
                    0.5 * (p3s[i][1] + p3s[j][1]),
                    0.5 * (p3s[i][2] + p3s[j][2]),
                ];
                if norm(sub(p_mid, chord_mid)) > sag_tol {
                    return Err(refuse(
                        RefusalKind::Conditioning,
                        "trimmed boundary chordal sag exceeds exact tolerance",
                    ));
                }
            }
        }

        let mut umin = f64::INFINITY;
        let mut umax = f64::NEG_INFINITY;
        let mut vmin = f64::INFINITY;
        let mut vmax = f64::NEG_INFINITY;
        for uv in &clean_uv {
            umin = umin.min(uv[0]);
            umax = umax.max(uv[0]);
            vmin = vmin.min(uv[1]);
            vmax = vmax.max(uv[1]);
        }
        let du = (umax - umin).max(TOL_REL_9);
        let dv = (vmax - vmin).max(TOL_REL_9);
        let mut nu = 2usize;
        let mut nv = 2usize;
        let (ku, kv, pts, wts, eta) = loop {
            let (ku, kv, pts, wts, eta) =
                fit_cheb5_multispan_surface(|s, t| eval_p(k, umin + s * du, vmin + t * dv), nu, nv);
            if eta <= TOL_REL_8 * r_scale || (nu >= 16 && nv >= 16) {
                break (ku, kv, pts, wts, eta);
            }
            if nu <= nv && nu < 16 {
                nu *= 2;
            } else if nv < 16 {
                nv *= 2;
            } else {
                nu *= 2;
            }
        };
        worst_eta = worst_eta.max(eta);

        let loop_uv: Vec<[f64; 2]> = clean_uv
            .iter()
            .map(|uv| {
                [
                    ((uv[0] - umin) / du).clamp(0.0, 1.0),
                    ((uv[1] - vmin) / dv).clamp(0.0, 1.0),
                ]
            })
            .collect();
        let mut ak_verts = Vec::with_capacity(clean_v3.len());
        for v3 in clean_v3 {
            let idx = if let Some(existing) = v3_to_ak[v3] {
                existing
            } else {
                let id = ak.vertex(verts_3d[v3]);
                v3_to_ak[v3] = Some(id);
                id
            };
            ak_verts.push(idx);
        }
        let net = RationalNet::from_parts(5, 5, ku, kv, pts, wts, loop_uv)
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "trimmed arrange RationalNet"))?;
        let geoms = vec![EdgeGeom::Spline; ak_verts.len()];
        ak.face_with_net(&ak_verts, &geoms, Some(net));
    }

    let leaf = finalize_preoriented_k(ak)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(&mut grade, &mut residuals, grade_tag, worst_eta, r_scale);
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

fn build_torus_dual_rot_trimmed(
    center: P3,
    axis: P3,
    r_maj: f64,
    r_min: f64,
    ax_a_orig: P3,
    ax_a_dir: P3,
    rate_a: f64,
    ax_b_orig: P3,
    ax_b_dir: P3,
    rate_b: f64,
    t0: f64,
    t1: f64,
) -> Result<SolidSweepOutput, Cause> {
    if !(r_maj > r_min && r_min > 0.0 && t1 > t0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid dual-rotation torus parameters",
        ));
    }
    let ax_t = unit(axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus axis"))?;
    let (ex_t, ey_t_raw) =
        orthonormal_basis(ax_t).ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus basis"))?;
    let ey_t = if dot(cross(ex_t, ey_t_raw), ax_t) < 0.0 {
        scale(ey_t_raw, -1.0)
    } else {
        ey_t_raw
    };
    let ax_a_u = unit(ax_a_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis_a"))?;
    let ax_b_u = unit(ax_b_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis_b"))?;

    let ab_tt = |t: f64, th: f64| -> (f64, f64) {
        let (v0, w) = dual_rot_v_loc(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let er = add(scale(ex_t, th.cos()), scale(ey_t, th.sin()));
        let vc = add(v0, cross(w, add(center, scale(er, r_maj))));
        (dot(vc, er), dot(vc, ax_t))
    };

    // 1. Auto-detect all interior umbilics (A = 0, B = 0).
    let (nu_u, nv_u) = (80usize, 96usize);
    let mut mag_g = vec![vec![0.0_f64; nv_u]; nu_u + 1];
    let mut bnd_min = f64::INFINITY;
    for (iu, row) in mag_g.iter_mut().enumerate() {
        let t = t0 + (t1 - t0) * (iu as f64) / (nu_u as f64);
        for (iv, val) in row.iter_mut().enumerate() {
            let th = std::f64::consts::TAU * (iv as f64) / (nv_u as f64);
            let (a, b) = ab_tt(t, th);
            let m = a.hypot(b);
            *val = m;
            if iu == 0 || iu == nu_u {
                bnd_min = bnd_min.min(m);
            }
        }
    }
    struct Umbilic {
        tu: f64,
        thu: f64,
        r_umb: f64,
    }
    let mut umbilics: Vec<Umbilic> = Vec::new();
    for iu in 1..nu_u {
        for iv in 0..nv_u {
            let m = mag_g[iu][iv];
            if m >= 0.25 {
                continue;
            }
            let mut is_min = true;
            for di in [iu - 1, iu, iu + 1] {
                for dj in [(iv + nv_u - 1) % nv_u, iv, (iv + 1) % nv_u] {
                    if mag_g[di][dj] < m {
                        is_min = false;
                    }
                }
            }
            if !is_min {
                continue;
            }
            let mut tu = t0 + (t1 - t0) * (iu as f64) / (nu_u as f64);
            let mut thu = std::f64::consts::TAU * (iv as f64) / (nv_u as f64);
            let mut ok = true;
            for _ in 0..15 {
                let (a, b) = ab_tt(tu, thu);
                if a.hypot(b) < TOL_REL_12 {
                    break;
                }
                let eps = TOL_REL_7;
                let (a1, b1) = ab_tt(tu + eps, thu);
                let (a2, b2) = ab_tt(tu, thu + eps);
                let mut mat = vec![
                    vec![(a1 - a) / eps, (a2 - a) / eps],
                    vec![(b1 - b) / eps, (b2 - b) / eps],
                ];
                let mut rhs = vec![a, b];
                let Some(mut d) = solve_linear_dense(&mut mat, &mut rhs) else {
                    ok = false;
                    break;
                };
                let st = d[0].hypot(d[1]);
                if st > 0.2 {
                    d[0] *= 0.2 / st;
                    d[1] *= 0.2 / st;
                }
                tu -= d[0];
                thu -= d[1];
            }
            let (af, bf) = ab_tt(tu, thu);
            if ok
                && af.hypot(bf) < TOL_REL_10
                && tu > t0 + 0.02 * (t1 - t0)
                && tu < t1 - 0.02 * (t1 - t0)
            {
                let thu_w = thu.rem_euclid(std::f64::consts::TAU);
                let distinct = umbilics.iter().all(|u| {
                    let dth = (thu_w - u.thu + std::f64::consts::PI)
                        .rem_euclid(std::f64::consts::TAU)
                        - std::f64::consts::PI;
                    (tu - u.tu).abs() + dth.abs() > 0.05
                });
                if distinct {
                    umbilics.push(Umbilic {
                        tu,
                        thu: thu_w,
                        r_umb: 0.14,
                    });
                }
            }
        }
    }
    for i in 0..umbilics.len() {
        let mut ru = 0.16_f64.min(0.35 * bnd_min);
        for j in 0..umbilics.len() {
            if i == j {
                continue;
            }
            let dth = (umbilics[i].thu - umbilics[j].thu + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            let d_tt = (umbilics[i].tu - umbilics[j].tu).hypot(dth);
            if d_tt < 1.0 {
                ru = ru.min(0.08 * d_tt);
            }
        }
        umbilics[i].r_umb = ru;
    }

    let umb_tt = |ui: usize, rho: f64, beta: f64| -> (f64, f64) {
        let target = [-rho * beta.sin(), rho * beta.cos()];
        let mut t = umbilics[ui].tu;
        let mut th = umbilics[ui].thu;
        for _ in 0..18 {
            let (a, b) = ab_tt(t, th);
            let f0 = a - target[0];
            let f1 = b - target[1];
            if f0.hypot(f1) < TOL_REL_13 {
                break;
            }
            let eps = TOL_REL_7;
            let (a1, b1) = ab_tt(t + eps, th);
            let (a2, b2) = ab_tt(t, th + eps);
            let mut mat = vec![
                vec![(a1 - a) / eps, (a2 - a) / eps],
                vec![(b1 - b) / eps, (b2 - b) / eps],
            ];
            let mut rhs = vec![f0, f1];
            let Some(mut d) = solve_linear_dense(&mut mat, &mut rhs) else {
                break;
            };
            let st = d[0].hypot(d[1]);
            if st > 0.1 {
                d[0] *= 0.1 / st;
                d[1] *= 0.1 / st;
            }
            t -= d[0];
            th -= d[1];
        }
        (t, th.rem_euclid(std::f64::consts::TAU))
    };

    let eval_e = |t: f64, th: f64, b: f64| -> (P3, P3, f64) {
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let (v0, w) = dual_rot_v_loc(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let er = add(scale(ex_t, th.cos()), scale(ey_t, th.sin()));
        let n_loc = add(scale(er, b.cos()), scale(ax_t, b.sin()));
        let p_loc = add(center, add(scale(er, r_maj), scale(n_loc, r_min)));
        let vc = add(v0, cross(w, add(center, scale(er, r_maj))));
        (
            add(p0, mat3_mul_vec(&cols, p_loc)),
            mat3_mul_vec(&cols, n_loc),
            dot(vc, n_loc),
        )
    };

    let eval_k = |is_k1: bool, s_u: f64, th: f64| -> (P3, P3) {
        let tc = if is_k1 { t1 } else { t0 };
        let sgn = if is_k1 {
            std::f64::consts::PI
        } else {
            -std::f64::consts::PI
        };
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, tc);
        let (a, bv) = ab_tt(tc, th);
        let b = (-a).atan2(bv) + sgn * s_u;
        let er = add(scale(ex_t, th.cos()), scale(ey_t, th.sin()));
        let n_loc = add(scale(er, b.cos()), scale(ax_t, b.sin()));
        let p_loc = add(center, add(scale(er, r_maj), scale(n_loc, r_min)));
        (
            add(p0, mat3_mul_vec(&cols, p_loc)),
            mat3_mul_vec(&cols, n_loc),
        )
    };

    let n_surfs = 4 + umbilics.len();
    let eval_surf = |k: usize, u: f64, v: f64| -> (P3, P3) {
        if k == 0 || k == 1 {
            let t = t0 + u * (t1 - t0);
            let th = v * std::f64::consts::TAU;
            let (a, bv) = ab_tt(t, th);
            let b = (-a).atan2(bv) + if k == 0 { 0.0 } else { std::f64::consts::PI };
            let (p, n, _) = eval_e(t, th, b);
            (p, n)
        } else if k == 2 || k == 3 {
            eval_k(k == 3, u, v * std::f64::consts::TAU)
        } else {
            let ui = k - 4;
            let ru = umbilics[ui].r_umb;
            let rho = -ru + 2.0 * ru * u;
            let beta = v * std::f64::consts::TAU;
            let (t, th) = umb_tt(ui, rho, beta);
            let (p, n, _) = eval_e(t, th, beta);
            (p, n)
        }
    };

    let n_orb = if (t1 - t0) > std::f64::consts::PI * (220.0 / 180.0) {
        1001usize
    } else {
        721usize
    };
    let mut ts_orb = Vec::with_capacity(n_orb);
    let mut orb_poses = Vec::with_capacity(n_orb);
    for i in 0..n_orb {
        let t = t0 + (t1 - t0) * (i as f64) / ((n_orb - 1) as f64);
        ts_orb.push(t);
        orb_poses.push(dual_rot_pose(
            ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t,
        ));
    }

    let sdf_torus_at = |t: f64, pt: P3| -> f64 {
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let ql = sub(mat3_t_mul_vec(&cols, sub(pt, p0)), center);
        let qx = dot(ql, ex_t);
        let qy = dot(ql, ey_t);
        let qz = dot(ql, ax_t);
        (qx.hypot(qy) - r_maj).hypot(qz) - r_min
    };

    let sdf_sweep = |pt: P3| -> (f64, f64) {
        let mut best_i = 0usize;
        let mut md = f64::INFINITY;
        for (i, (cols, p0)) in orb_poses.iter().enumerate() {
            let ql = sub(mat3_t_mul_vec(cols, sub(pt, *p0)), center);
            let qx = dot(ql, ex_t);
            let qy = dot(ql, ey_t);
            let qz = dot(ql, ax_t);
            let d = (qx.hypot(qy) - r_maj).hypot(qz) - r_min;
            if d < md {
                md = d;
                best_i = i;
            }
        }
        if best_i > 0 && best_i + 1 < n_orb && md < 0.03 * r_min {
            let mut lo = ts_orb[best_i - 1];
            let mut hi = ts_orb[best_i + 1];
            let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
            let mut c1 = hi - gr * (hi - lo);
            let mut d1 = lo + gr * (hi - lo);
            let mut fc = sdf_torus_at(c1, pt);
            let mut fd = sdf_torus_at(d1, pt);
            for _ in 0..18 {
                if fc < fd {
                    hi = d1;
                    d1 = c1;
                    fd = fc;
                    c1 = hi - gr * (hi - lo);
                    fc = sdf_torus_at(c1, pt);
                } else {
                    lo = c1;
                    c1 = d1;
                    fc = fd;
                    d1 = lo + gr * (hi - lo);
                    fd = sdf_torus_at(d1, pt);
                }
            }
            if fc < fd { (fc, c1) } else { (fd, d1) }
        } else {
            (md, ts_orb[best_i])
        }
    };

    #[derive(Clone, Copy)]
    enum Blocker {
        E(f64, f64, f64),
        K0(f64, f64),
        K1(f64, f64),
    }

    let blocker_of = |pw: P3, nw: P3, eps: f64| -> Option<Blocker> {
        let (md, bt) = sdf_sweep(add(pw, scale(nw, eps)));
        if md > 0.0 {
            return None;
        }
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, bt);
        let qb = sub(mat3_t_mul_vec(&cols, sub(pw, p0)), center);
        let qx = dot(qb, ex_t);
        let qy = dot(qb, ey_t);
        let qz = dot(qb, ax_t);
        let th_b = qy.atan2(qx).rem_euclid(std::f64::consts::TAU);
        let b_pt = qz.atan2(qx.hypot(qy) - r_maj);
        if bt <= t0 + TOL_REL_5 {
            let (a, bv) = ab_tt(t0, th_b);
            let b0 = (-a).atan2(bv);
            let su = ((b0 - b_pt).rem_euclid(std::f64::consts::TAU) / std::f64::consts::PI)
                .clamp(0.0, 1.0);
            Some(Blocker::K0(su, th_b))
        } else if bt >= t1 - TOL_REL_5 {
            let (a, bv) = ab_tt(t1, th_b);
            let b0 = (-a).atan2(bv);
            let su = ((b_pt - b0).rem_euclid(std::f64::consts::TAU) / std::f64::consts::PI)
                .clamp(0.0, 1.0);
            Some(Blocker::K1(su, th_b))
        } else {
            Some(Blocker::E(bt, th_b, b_pt))
        }
    };

    let jac_e = |t: f64, th: f64, b: f64| -> ([[f64; 3]; 3], [f64; 3]) {
        let h = TOL_REL_7;
        let (p0, _, ph0) = eval_e(t, th, b);
        let (pt, _, pht) = eval_e(t + h, th, b);
        let (pth, _, phth) = eval_e(t, th + h, b);
        let (pb, _, phb) = eval_e(t, th, b + h);
        (
            [
                scale(sub(pt, p0), 1.0 / h),
                scale(sub(pth, p0), 1.0 / h),
                scale(sub(pb, p0), 1.0 / h),
            ],
            [(pht - ph0) / h, (phth - ph0) / h, (phb - ph0) / h],
        )
    };

    let jac_k = |is_k1: bool, su: f64, th: f64| -> [P3; 2] {
        let h = TOL_REL_7;
        let (p0, _) = eval_k(is_k1, su, th);
        let (pu, _) = eval_k(is_k1, su + h, th);
        let (pv, _) = eval_k(is_k1, su, th + h);
        [scale(sub(pu, p0), 1.0 / h), scale(sub(pv, p0), 1.0 / h)]
    };

    enum Eq6<'a> {
        Fix(usize, f64),
        Plane(&'a [f64; 6], &'a [f64; 6]),
        Rho(f64, bool),
    }

    let newton_ee = |x_init: [f64; 6], eq: Eq6<'_>| -> ([f64; 6], bool) {
        let mut x = x_init;
        for _ in 0..22 {
            let (pa, _, pha) = eval_e(x[0], x[1], x[2]);
            let (pb, _, phb) = eval_e(x[3], x[4], x[5]);
            let (r6, row6) = match eq {
                Eq6::Rho(ru, is_a) => {
                    let (ts, ths) = if is_a { (x[0], x[1]) } else { (x[3], x[4]) };
                    let (a, b) = ab_tt(ts, ths);
                    let m0 = a * a + b * b;
                    let h = TOL_REL_7;
                    let (at, bt) = ab_tt(ts + h, ths);
                    let (ath, bth) = ab_tt(ts, ths + h);
                    let mut r = [0.0_f64; 6];
                    let off = if is_a { 0 } else { 3 };
                    r[off] = ((at * at + bt * bt) - m0) / h;
                    r[off + 1] = ((ath * ath + bth * bth) - m0) / h;
                    (m0 - ru * ru, r)
                }
                Eq6::Fix(idx, val) => {
                    let mut r = [0.0_f64; 6];
                    r[idx] = 1.0;
                    (x[idx] - val, r)
                }
                Eq6::Plane(nt, xref) => {
                    let mut d = 0.0_f64;
                    for i in 0..6 {
                        d += nt[i] * (x[i] - xref[i]);
                    }
                    (d, *nt)
                }
            };
            let rhs = [pa[0] - pb[0], pa[1] - pb[1], pa[2] - pb[2], pha, phb, r6];
            let fnrm: f64 = rhs.iter().map(|v| v * v).sum::<f64>().sqrt();
            if fnrm < TOL_REL_12 {
                return (x, true);
            }
            let (ja, gha) = jac_e(x[0], x[1], x[2]);
            let (jb, ghb) = jac_e(x[3], x[4], x[5]);
            let mut jmat = vec![vec![0.0_f64; 6]; 6];
            for r in 0..3 {
                for c in 0..3 {
                    jmat[r][c] = ja[c][r];
                    jmat[r][3 + c] = -jb[c][r];
                }
            }
            for c in 0..3 {
                jmat[3][c] = gha[c];
                jmat[4][3 + c] = ghb[c];
            }
            jmat[5] = row6.to_vec();
            let mut bvec = rhs.to_vec();
            let Some(mut dx) = solve_linear_dense(&mut jmat, &mut bvec) else {
                return (x, false);
            };
            let st: f64 = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
            if st > 0.08 {
                let s = 0.08 / st;
                for v in &mut dx {
                    *v *= s;
                }
            }
            for i in 0..6 {
                x[i] -= dx[i];
            }
        }
        let (pa, _, pha) = eval_e(x[0], x[1], x[2]);
        let (pb, _, phb) = eval_e(x[3], x[4], x[5]);
        let tol_pos = TOL_REL_10 * (r_maj + r_min);
        (
            x,
            norm(sub(pa, pb)) < tol_pos && pha.abs() < TOL_REL_10 && phb.abs() < TOL_REL_10,
        )
    };

    enum Eq5<'a> {
        Fix(usize, f64),
        Plane(&'a [f64; 5], &'a [f64; 5]),
    }

    let newton_ek = |is_k1: bool, x_init: [f64; 5], eq: Eq5<'_>| -> ([f64; 5], bool) {
        let mut x = x_init;
        for _ in 0..22 {
            let (pe, _, phe) = eval_e(x[0], x[1], x[2]);
            let (pk, _) = eval_k(is_k1, x[3], x[4]);
            let (r5, row5) = match eq {
                Eq5::Fix(idx, val) => {
                    let mut r = [0.0_f64; 5];
                    r[idx] = 1.0;
                    (x[idx] - val, r)
                }
                Eq5::Plane(nt, xref) => {
                    let mut d = 0.0_f64;
                    for i in 0..5 {
                        d += nt[i] * (x[i] - xref[i]);
                    }
                    (d, *nt)
                }
            };
            let rhs = [pe[0] - pk[0], pe[1] - pk[1], pe[2] - pk[2], phe, r5];
            let fnrm: f64 = rhs.iter().map(|v| v * v).sum::<f64>().sqrt();
            if fnrm < TOL_REL_12 {
                return (x, true);
            }
            let (je, ghe) = jac_e(x[0], x[1], x[2]);
            let jk = jac_k(is_k1, x[3], x[4]);
            let mut jmat = vec![vec![0.0_f64; 5]; 5];
            for r in 0..3 {
                for c in 0..3 {
                    jmat[r][c] = je[c][r];
                }
                jmat[r][3] = -jk[0][r];
                jmat[r][4] = -jk[1][r];
            }
            for c in 0..3 {
                jmat[3][c] = ghe[c];
            }
            jmat[4] = row5.to_vec();
            let mut bvec = rhs.to_vec();
            let Some(mut dx) = solve_linear_dense(&mut jmat, &mut bvec) else {
                return (x, false);
            };
            let st: f64 = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
            if st > 0.08 {
                let s = 0.08 / st;
                for v in &mut dx {
                    *v *= s;
                }
            }
            for i in 0..5 {
                x[i] -= dx[i];
            }
        }
        let (pe, _, phe) = eval_e(x[0], x[1], x[2]);
        let (pk, _) = eval_k(is_k1, x[3], x[4]);
        (
            x,
            norm(sub(pe, pk)) < TOL_REL_10 * (r_maj + r_min) && phe.abs() < TOL_REL_10,
        )
    };

    enum Eq4<'a> {
        Fix(usize, f64),
        Plane(&'a [f64; 4], &'a [f64; 4]),
    }

    let newton_kk = |x_init: [f64; 4], eq: Eq4<'_>| -> ([f64; 4], bool) {
        let mut x = x_init;
        for _ in 0..22 {
            let (p0, _) = eval_k(false, x[0], x[1]);
            let (p1, _) = eval_k(true, x[2], x[3]);
            let (r4, row4) = match eq {
                Eq4::Fix(idx, val) => {
                    let mut r = [0.0_f64; 4];
                    r[idx] = 1.0;
                    (x[idx] - val, r)
                }
                Eq4::Plane(nt, xref) => {
                    let mut d = 0.0_f64;
                    for i in 0..4 {
                        d += nt[i] * (x[i] - xref[i]);
                    }
                    (d, *nt)
                }
            };
            let rhs = [p0[0] - p1[0], p0[1] - p1[1], p0[2] - p1[2], r4];
            let fnrm: f64 = rhs.iter().map(|v| v * v).sum::<f64>().sqrt();
            if fnrm < TOL_REL_12 {
                return (x, true);
            }
            let j0 = jac_k(false, x[0], x[1]);
            let j1 = jac_k(true, x[2], x[3]);
            let mut jmat = vec![vec![0.0_f64; 4]; 4];
            for r in 0..3 {
                jmat[r][0] = j0[0][r];
                jmat[r][1] = j0[1][r];
                jmat[r][2] = -j1[0][r];
                jmat[r][3] = -j1[1][r];
            }
            jmat[3] = row4.to_vec();
            let mut bvec = rhs.to_vec();
            let Some(mut dx) = solve_linear_dense(&mut jmat, &mut bvec) else {
                return (x, false);
            };
            let st: f64 = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
            if st > 0.08 {
                let s = 0.08 / st;
                for v in &mut dx {
                    *v *= s;
                }
            }
            for i in 0..4 {
                x[i] -= dx[i];
            }
        }
        let (p0, _) = eval_k(false, x[0], x[1]);
        let (p1, _) = eval_k(true, x[2], x[3]);
        (x, norm(sub(p0, p1)) < TOL_REL_10 * (r_maj + r_min))
    };

    let umb_owner = |t: f64, th: f64| -> Option<usize> {
        let (a, b) = ab_tt(t, th);
        let mag = a.hypot(b);
        for (ui, u) in umbilics.iter().enumerate() {
            if mag < u.r_umb {
                let dth = (th - u.thu + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                if (t - u.tu).abs() + dth.abs() < 0.6 {
                    return Some(ui);
                }
            }
        }
        None
    };

    // Seed curves on grid!
    struct SeedEE {
        x: [f64; 6],
        p3: P3,
        used: bool,
        ds: f64,
    }
    struct SeedEK {
        is_k1: bool,
        x: [f64; 5],
        p3: P3,
        used: bool,
    }
    struct SeedKK {
        x: [f64; 4],
        p3: P3,
        used: bool,
        ds: f64,
    }
    let mut seeds_ee: Vec<SeedEE> = Vec::new();
    let mut seeds_ek: Vec<SeedEK> = Vec::new();
    let mut seeds_kk: Vec<SeedKK> = Vec::new();

    for k in 0..n_surfs {
        let (nu, nv) = match k {
            0 | 1 => (56usize, 72usize),
            2 | 3 => (24usize, 72usize),
            _ => (16usize, 48usize),
        };
        let mut g: Vec<Vec<Option<Blocker>>> = vec![vec![None; nv]; nu + 1];
        for (iu, row) in g.iter_mut().enumerate() {
            for (iv, slot) in row.iter_mut().enumerate() {
                let (pw, nw) = eval_surf(k, (iu as f64) / (nu as f64), (iv as f64) / (nv as f64));
                *slot = blocker_of(pw, nw, 3.0e-5 * r_min);
            }
        }
        for iu in 0..=nu {
            for iv in 0..nv {
                let b0 = g[iu][iv];
                for (du_i, dv_i) in [(1usize, 0usize), (0usize, 1usize)] {
                    let iu2 = iu + du_i;
                    if iu2 > nu {
                        continue;
                    }
                    let iv2 = (iv + dv_i) % nv;
                    let b1 = g[iu2][iv2];
                    let bl = match (b0, b1) {
                        (None, Some(b)) | (Some(b), None) => b,
                        _ => continue,
                    };
                    let um = 0.5 * ((iu + iu2) as f64) / (nu as f64);
                    let vm = ((iv as f64) + 0.5 * (dv_i as f64)) / (nv as f64);
                    if k == 0 || k == 1 || k >= 4 {
                        let (t_s, th_s, b_s) = if k >= 4 {
                            let ui = k - 4;
                            let ru = umbilics[ui].r_umb;
                            let (ts, ths) =
                                umb_tt(ui, -ru + 2.0 * ru * um, vm * std::f64::consts::TAU);
                            (ts, ths, vm * std::f64::consts::TAU)
                        } else {
                            let ts = t0 + um * (t1 - t0);
                            let ths = vm * std::f64::consts::TAU;
                            if umb_owner(ts, ths).is_some() {
                                continue;
                            }
                            let (a, bv) = ab_tt(ts, ths);
                            (
                                ts,
                                ths,
                                (-a).atan2(bv) + if k == 0 { 0.0 } else { std::f64::consts::PI },
                            )
                        };
                        match bl {
                            Blocker::E(tb, thb, bb) => {
                                let dth = (th_s - thb + std::f64::consts::PI)
                                    .rem_euclid(std::f64::consts::TAU)
                                    - std::f64::consts::PI;
                                if (t_s - tb).abs() + dth.abs() < 0.08 {
                                    continue;
                                }
                                let (x, ok) = newton_ee(
                                    [t_s, th_s, b_s, tb, thb, bb],
                                    if dv_i == 1 {
                                        Eq6::Fix(0, t_s)
                                    } else {
                                        Eq6::Fix(1, th_s)
                                    },
                                );
                                if ok
                                    && x[0] >= t0 - TOL_REL_4
                                    && x[0] <= t1 + TOL_REL_4
                                    && x[3] >= t0 - TOL_REL_4
                                    && x[3] <= t1 + TOL_REL_4
                                {
                                    let dth_x = (x[1] - x[4] + std::f64::consts::PI)
                                        .rem_euclid(std::f64::consts::TAU)
                                        - std::f64::consts::PI;
                                    if (x[0] - x[3]).abs() + dth_x.abs() < 0.04 {
                                        continue;
                                    }
                                    let (pa, na, _) = eval_e(x[0], x[1], x[2]);
                                    let (_, nb, _) = eval_e(x[3], x[4], x[5]);
                                    if let Some(nrm) = unit(add(na, nb)) {
                                        if sdf_sweep(add(pa, scale(nrm, 1.5e-4 * r_min))).0 > 0.0 {
                                            seeds_ee.push(SeedEE {
                                                x,
                                                p3: pa,
                                                used: false,
                                                ds: 0.007,
                                            });
                                        }
                                    }
                                }
                            }
                            Blocker::K0(suk, thk) | Blocker::K1(suk, thk) => {
                                let is_k1 = matches!(bl, Blocker::K1(_, _));
                                let (x, ok) = newton_ek(
                                    is_k1,
                                    [t_s, th_s, b_s, suk, thk],
                                    if dv_i == 1 {
                                        Eq5::Fix(0, t_s)
                                    } else {
                                        Eq5::Fix(1, th_s)
                                    },
                                );
                                if ok
                                    && x[0] >= t0 - TOL_REL_4
                                    && x[0] <= t1 + TOL_REL_4
                                    && x[3] >= -TOL_REL_4
                                    && x[3] <= 1.0 + TOL_REL_4
                                {
                                    let (pe, ne, _) = eval_e(x[0], x[1], x[2]);
                                    let (_, nk) = eval_k(is_k1, x[3], x[4]);
                                    if let Some(nrm) = unit(add(ne, nk)) {
                                        if sdf_sweep(add(pe, scale(nrm, 1.5e-4 * r_min))).0 > 0.0 {
                                            seeds_ek.push(SeedEK {
                                                is_k1,
                                                x,
                                                p3: pe,
                                                used: false,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        let is_k1 = k == 3;
                        let fv = if dv_i == 1 {
                            um
                        } else {
                            vm * std::f64::consts::TAU
                        };
                        match bl {
                            Blocker::E(tb, thb, bb) => {
                                let (x, ok) = newton_ek(
                                    is_k1,
                                    [tb, thb, bb, um, vm * std::f64::consts::TAU],
                                    Eq5::Fix(if dv_i == 1 { 3 } else { 4 }, fv),
                                );
                                if ok
                                    && x[0] >= t0 - TOL_REL_4
                                    && x[0] <= t1 + TOL_REL_4
                                    && x[3] >= -TOL_REL_4
                                    && x[3] <= 1.0 + TOL_REL_4
                                {
                                    let (pe, ne, _) = eval_e(x[0], x[1], x[2]);
                                    let (_, nk) = eval_k(is_k1, x[3], x[4]);
                                    if let Some(nrm) = unit(add(ne, nk)) {
                                        if sdf_sweep(add(pe, scale(nrm, 1.5e-4 * r_min))).0 > 0.0 {
                                            seeds_ek.push(SeedEK {
                                                is_k1,
                                                x,
                                                p3: pe,
                                                used: false,
                                            });
                                        }
                                    }
                                }
                            }
                            Blocker::K1(uk, thk) if !is_k1 => {
                                let (x, ok) = newton_kk(
                                    [um, vm * std::f64::consts::TAU, uk, thk],
                                    Eq4::Fix(if dv_i == 1 { 0 } else { 1 }, fv),
                                );
                                if ok
                                    && x[0] >= -TOL_REL_4
                                    && x[0] <= 1.0 + TOL_REL_4
                                    && x[2] >= -TOL_REL_4
                                    && x[2] <= 1.0 + TOL_REL_4
                                {
                                    let (p0, n0) = eval_k(false, x[0], x[1]);
                                    let (_, n1) = eval_k(true, x[2], x[3]);
                                    if let Some(nrm) = unit(add(n0, n1)) {
                                        if sdf_sweep(add(p0, scale(nrm, 1.5e-4 * r_min))).0 > 0.0 {
                                            seeds_kk.push(SeedKK {
                                                x,
                                                p3: p0,
                                                used: false,
                                                ds: 0.007,
                                            });
                                        }
                                    }
                                }
                            }
                            Blocker::K0(uk, thk) if is_k1 => {
                                let (x, ok) = newton_kk(
                                    [uk, thk, um, vm * std::f64::consts::TAU],
                                    Eq4::Fix(if dv_i == 1 { 2 } else { 3 }, fv),
                                );
                                if ok
                                    && x[0] >= -TOL_REL_4
                                    && x[0] <= 1.0 + TOL_REL_4
                                    && x[2] >= -TOL_REL_4
                                    && x[2] <= 1.0 + TOL_REL_4
                                {
                                    let (p0, n0) = eval_k(false, x[0], x[1]);
                                    let (_, n1) = eval_k(true, x[2], x[3]);
                                    if let Some(nrm) = unit(add(n0, n1)) {
                                        if sdf_sweep(add(p0, scale(nrm, 1.5e-4 * r_min))).0 > 0.0 {
                                            seeds_kk.push(SeedKK {
                                                x,
                                                p3: p0,
                                                used: false,
                                                ds: 0.007,
                                            });
                                        }
                                    }
                                }
                            }
                            Blocker::K0(_, _) | Blocker::K1(_, _) => {}
                        }
                    }
                }
            }
        }
    }

    let trace_ee = |x_start: [f64; 6], sign_dir: f64, ds: f64| -> (Vec<[f64; 6]>, bool) {
        let mut pts = vec![x_start];
        let mut cur = x_start;
        let mut prev_tan: Option<[f64; 6]> = None;
        for step_i in 0..2400 {
            let (ja, gha) = jac_e(cur[0], cur[1], cur[2]);
            let (jb, ghb) = jac_e(cur[3], cur[4], cur[5]);
            let mut j5 = vec![vec![0.0_f64; 6]; 5];
            for r in 0..3 {
                for c in 0..3 {
                    j5[r][c] = ja[c][r];
                    j5[r][3 + c] = -jb[c][r];
                }
            }
            for c in 0..3 {
                j5[3][c] = gha[c];
                j5[4][3 + c] = ghb[c];
            }
            let Some(tv) = null_vec_1d(&j5, 6) else {
                return (pts, false);
            };
            let mut tan = [tv[0], tv[1], tv[2], tv[3], tv[4], tv[5]];
            let flip = match prev_tan {
                None => sign_dir < 0.0,
                Some(pt) => {
                    let dp: f64 = tan.iter().zip(pt.iter()).map(|(a, b)| a * b).sum();
                    dp < 0.0
                }
            };
            if flip {
                for v in &mut tan {
                    *v = -*v;
                }
            }
            prev_tan = Some(tan);
            let mut pred = [0.0_f64; 6];
            for i in 0..6 {
                pred[i] = cur[i] + ds * tan[i];
            }
            let (mut nxt, mut ok) = newton_ee(pred, Eq6::Plane(&tan, &pred));
            if !ok {
                let mut pred2 = [0.0_f64; 6];
                for i in 0..6 {
                    pred2[i] = cur[i] + 0.25 * ds * tan[i];
                }
                (nxt, ok) = newton_ee(pred2, Eq6::Plane(&tan, &pred2));
                if !ok {
                    return (pts, false);
                }
            }
            if step_i == 0
                && (((cur[0] - t0).abs() < TOL_REL_6 && nxt[0] < t0 - TOL_REL_6)
                    || ((cur[0] - t1).abs() < TOL_REL_6 && nxt[0] > t1 + TOL_REL_6)
                    || ((cur[3] - t0).abs() < TOL_REL_6 && nxt[3] < t0 - TOL_REL_6)
                    || ((cur[3] - t1).abs() < TOL_REL_6 && nxt[3] > t1 + TOL_REL_6))
            {
                return (vec![x_start], false);
            }
            let mut best_hit: Option<(f64, [f64; 6])> = None;
            for idx in [0usize, 3usize] {
                for bv in [t0, t1] {
                    if step_i == 0 && (cur[idx] - bv).abs() < TOL_REL_6 {
                        continue;
                    }
                    if (cur[idx] - bv) * (nxt[idx] - bv) <= 0.0
                        && (nxt[idx] - cur[idx]).abs() > TOL_REL_12
                    {
                        let tf = (bv - cur[idx]) / (nxt[idx] - cur[idx]);
                        let mut g = [0.0_f64; 6];
                        for i in 0..6 {
                            g[i] = cur[i] + tf * (nxt[i] - cur[i]);
                        }
                        let (xb, okb) = newton_ee(g, Eq6::Fix(idx, bv));
                        if okb && best_hit.is_none_or(|(btf, _)| tf < btf) {
                            best_hit = Some((tf, xb));
                        }
                    }
                }
            }
            if let Some((_, xb)) = best_hit {
                pts.push(xb);
                return (pts, false);
            }
            let diff_ttb = |x: &[f64; 6]| -> [f64; 3] {
                [
                    x[0] - x[3],
                    (x[1] - x[4] + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                        - std::f64::consts::PI,
                    (x[2] - x[5] + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                        - std::f64::consts::PI,
                ]
            };
            let dc = diff_ttb(&cur);
            let dn = diff_ttb(&nxt);
            let dn_n = (dn[0] * dn[0] + dn[1] * dn[1] + dn[2] * dn[2]).sqrt();
            let ddot = dc[0] * dn[0] + dc[1] * dn[1] + dc[2] * dn[2];
            if dn_n < 0.06 && ddot < 0.0 {
                let mut lox = cur;
                let mut hix = nxt;
                let mut dlo = dc;
                for _ in 0..16 {
                    let mut mid = [0.0_f64; 6];
                    for i in 0..6 {
                        mid[i] = 0.5 * (lox[i] + hix[i]);
                    }
                    let (xm, okm) = newton_ee(mid, Eq6::Plane(&tan, &mid));
                    if !okm {
                        break;
                    }
                    let dm = diff_ttb(&xm);
                    if dlo[0] * dm[0] + dlo[1] * dm[1] + dlo[2] * dm[2] > 0.0 {
                        lox = xm;
                        dlo = dm;
                    } else {
                        hix = xm;
                    }
                }
                let mut xm = [0.0_f64; 6];
                for i in 0..6 {
                    xm[i] = 0.5 * (lox[i] + hix[i]);
                }
                let t_p = 0.5 * (xm[0] + xm[3]);
                let th_p = xm[1]
                    + 0.5
                        * ((xm[4] - xm[1] + std::f64::consts::PI)
                            .rem_euclid(std::f64::consts::TAU)
                            - std::f64::consts::PI);
                let b_p = xm[2]
                    + 0.5
                        * ((xm[5] - xm[2] + std::f64::consts::PI)
                            .rem_euclid(std::f64::consts::TAU)
                            - std::f64::consts::PI);
                pts.push([t_p, th_p, b_p, t_p, th_p, b_p]);
                return (pts, false);
            }
            let (pa, na, _) = eval_e(nxt[0], nxt[1], nxt[2]);
            let (_, nb, _) = eval_e(nxt[3], nxt[4], nxt[5]);
            if let Some(nrm) = unit(add(na, nb)) {
                if blocker_of(pa, nrm, 1.5e-4 * r_min).is_some() {
                    pts.push(cur);
                    return (pts, false);
                }
            }
            cur = nxt;
            pts.push(cur);
            if step_i > 24 {
                let (p0s, _, _) = eval_e(x_start[0], x_start[1], x_start[2]);
                if norm(sub(pa, p0s)) < 0.7 * ds * r_maj {
                    return (pts, true);
                }
            }
        }
        (pts, false)
    };

    let snap_ek_tangent = |is_k1: bool, cur: &[f64; 5], nxt_guess: &[f64; 5]| -> Option<[f64; 5]> {
        let tc = if is_k1 { t1 } else { t0 };
        if (cur[0] - tc).abs() < 0.08 && (cur[3] < 0.06 || cur[3] > 0.94) {
            let uk_snap = if cur[3] < 0.5 { 0.0 } else { 1.0 };
            let dt = nxt_guess[0] - cur[0];
            let frac = if dt.abs() > TOL_REL_12 {
                ((tc - cur[0]) / dt).clamp(0.0, 2.0)
            } else {
                0.0
            };
            let th_s = (cur[1] + frac * (nxt_guess[1] - cur[1])).rem_euclid(std::f64::consts::TAU);
            let (a, bv) = ab_tt(tc, th_s);
            let be = (-a).atan2(bv)
                + if uk_snap < 0.5 {
                    0.0
                } else {
                    std::f64::consts::PI
                };
            Some([tc, th_s, be, uk_snap, th_s])
        } else {
            None
        }
    };

    let trace_ek = |is_k1: bool, x_start: [f64; 5], sign_dir: f64| -> (Vec<[f64; 5]>, bool) {
        let mut pts = vec![x_start];
        let mut cur = x_start;
        let mut prev_tan: Option<[f64; 5]> = None;
        let ds = 0.007_f64;
        for step_i in 0..2400 {
            let (je, ghe) = jac_e(cur[0], cur[1], cur[2]);
            let jk = jac_k(is_k1, cur[3], cur[4]);
            let mut j4 = vec![vec![0.0_f64; 5]; 4];
            for r in 0..3 {
                for c in 0..3 {
                    j4[r][c] = je[c][r];
                }
                j4[r][3] = -jk[0][r];
                j4[r][4] = -jk[1][r];
            }
            for c in 0..3 {
                j4[3][c] = ghe[c];
            }
            let Some(tv) = null_vec_1d(&j4, 5) else {
                return (pts, false);
            };
            let mut tan = [tv[0], tv[1], tv[2], tv[3], tv[4]];
            let flip = match prev_tan {
                None => sign_dir < 0.0,
                Some(pt) => {
                    let dp: f64 = tan.iter().zip(pt.iter()).map(|(a, b)| a * b).sum();
                    dp < 0.0
                }
            };
            if flip {
                for v in &mut tan {
                    *v = -*v;
                }
            }
            prev_tan = Some(tan);
            let mut pred = [0.0_f64; 5];
            for i in 0..5 {
                pred[i] = cur[i] + ds * tan[i];
            }
            let (mut nxt, mut ok) = newton_ek(is_k1, pred, Eq5::Plane(&tan, &pred));
            if !ok {
                let mut pred2 = [0.0_f64; 5];
                for i in 0..5 {
                    pred2[i] = cur[i] + 0.25 * ds * tan[i];
                }
                (nxt, ok) = newton_ek(is_k1, pred2, Eq5::Plane(&tan, &pred2));
                if !ok {
                    let mut best_fb: Option<[f64; 5]> = None;
                    for (idx, bv) in [(3usize, 0.0_f64), (3, 1.0), (0, t0), (0, t1)] {
                        let mut g = cur;
                        g[idx] = bv;
                        let (xb, okb) = newton_ek(is_k1, g, Eq5::Fix(idx, bv));
                        if okb
                            && xb[0] >= t0 - TOL_REL_6
                            && xb[0] <= t1 + TOL_REL_6
                            && xb[3] >= -TOL_REL_6
                            && xb[3] <= 1.0 + TOL_REL_6
                        {
                            best_fb = Some(xb);
                            break;
                        }
                    }
                    if let Some(xb) = best_fb {
                        pts.push(xb);
                    } else if let Some(xs) = snap_ek_tangent(is_k1, &cur, &pred) {
                        pts.push(xs);
                    }
                    return (pts, false);
                }
            }
            if step_i == 0
                && (((cur[0] - t0).abs() < TOL_REL_6 && nxt[0] < t0 - TOL_REL_6)
                    || ((cur[0] - t1).abs() < TOL_REL_6 && nxt[0] > t1 + TOL_REL_6)
                    || (cur[3] <= TOL_REL_6 && nxt[3] < cur[3] - TOL_REL_7)
                    || (cur[3] >= 1.0 - TOL_REL_6 && nxt[3] > cur[3] + TOL_REL_7))
            {
                return (vec![x_start], false);
            }
            let mut best_hit: Option<(f64, [f64; 5])> = None;
            for (idx, bv) in [(0usize, t0), (0, t1), (3, 0.0), (3, 1.0)] {
                if step_i == 0 && (cur[idx] - bv).abs() < TOL_REL_6 {
                    continue;
                }
                if (cur[idx] - bv) * (nxt[idx] - bv) <= 0.0
                    && (nxt[idx] - cur[idx]).abs() > TOL_REL_12
                {
                    let tf = (bv - cur[idx]) / (nxt[idx] - cur[idx]);
                    let mut g = [0.0_f64; 5];
                    for i in 0..5 {
                        g[i] = cur[i] + tf * (nxt[i] - cur[i]);
                    }
                    let (xb, okb) = newton_ek(is_k1, g, Eq5::Fix(idx, bv));
                    if okb && best_hit.is_none_or(|(btf, _)| tf < btf) {
                        best_hit = Some((tf, xb));
                    }
                }
            }
            if let Some((_, xb)) = best_hit {
                pts.push(xb);
                return (pts, false);
            }
            if let Some(xs) = snap_ek_tangent(is_k1, &cur, &nxt) {
                pts.push(xs);
                return (pts, false);
            }
            let (pe, ne, _) = eval_e(nxt[0], nxt[1], nxt[2]);
            let (_, nk) = eval_k(is_k1, nxt[3], nxt[4]);
            if let Some(nrm) = unit(add(ne, nk)) {
                if blocker_of(pe, nrm, 1.5e-4 * r_min).is_some() {
                    pts.push(cur);
                    return (pts, false);
                }
            }
            cur = nxt;
            pts.push(cur);
            if step_i > 24 {
                let (p0s, _, _) = eval_e(x_start[0], x_start[1], x_start[2]);
                if norm(sub(pe, p0s)) < 0.7 * ds * r_maj {
                    return (pts, true);
                }
            }
        }
        (pts, false)
    };

    let trace_kk = |x_start: [f64; 4], sign_dir: f64, ds: f64| -> (Vec<[f64; 4]>, bool) {
        let mut pts = vec![x_start];
        let mut cur = x_start;
        let mut prev_tan: Option<[f64; 4]> = None;
        for step_i in 0..2400 {
            let j0 = jac_k(false, cur[0], cur[1]);
            let j1 = jac_k(true, cur[2], cur[3]);
            let mut j3 = vec![vec![0.0_f64; 4]; 3];
            for r in 0..3 {
                j3[r][0] = j0[0][r];
                j3[r][1] = j0[1][r];
                j3[r][2] = -j1[0][r];
                j3[r][3] = -j1[1][r];
            }
            let Some(tv) = null_vec_1d(&j3, 4) else {
                return (pts, false);
            };
            let mut tan = [tv[0], tv[1], tv[2], tv[3]];
            let flip = match prev_tan {
                None => sign_dir < 0.0,
                Some(pt) => {
                    let dp: f64 = tan.iter().zip(pt.iter()).map(|(a, b)| a * b).sum();
                    dp < 0.0
                }
            };
            if flip {
                for v in &mut tan {
                    *v = -*v;
                }
            }
            prev_tan = Some(tan);
            let mut pred = [0.0_f64; 4];
            for i in 0..4 {
                pred[i] = cur[i] + ds * tan[i];
            }
            let (mut nxt, mut ok) = newton_kk(pred, Eq4::Plane(&tan, &pred));
            if !ok {
                let mut pred2 = [0.0_f64; 4];
                for i in 0..4 {
                    pred2[i] = cur[i] + 0.25 * ds * tan[i];
                }
                (nxt, ok) = newton_kk(pred2, Eq4::Plane(&tan, &pred2));
                if !ok {
                    return (pts, false);
                }
            }
            if step_i == 0
                && ((cur[0] <= TOL_REL_6 && nxt[0] < cur[0] - TOL_REL_7)
                    || (cur[0] >= 1.0 - TOL_REL_6 && nxt[0] > cur[0] + TOL_REL_7)
                    || (cur[2] <= TOL_REL_6 && nxt[2] < cur[2] - TOL_REL_7)
                    || (cur[2] >= 1.0 - TOL_REL_6 && nxt[2] > cur[2] + TOL_REL_7))
            {
                return (vec![x_start], false);
            }
            if nxt[0] < -0.02 || nxt[0] > 1.02 || nxt[2] < -0.02 || nxt[2] > 1.02 {
                return (pts, false);
            }
            let mut best_hit: Option<(f64, [f64; 4])> = None;
            for idx in [0usize, 2usize] {
                for bv in [0.0_f64, 1.0_f64] {
                    if step_i == 0 && (cur[idx] - bv).abs() < TOL_REL_6 {
                        continue;
                    }
                    if (cur[idx] - bv) * (nxt[idx] - bv) <= 0.0
                        && (nxt[idx] - cur[idx]).abs() > TOL_REL_12
                    {
                        let tf = (bv - cur[idx]) / (nxt[idx] - cur[idx]);
                        let mut g = [0.0_f64; 4];
                        for i in 0..4 {
                            g[i] = cur[i] + tf * (nxt[i] - cur[i]);
                        }
                        let (xb, okb) = newton_kk(g, Eq4::Fix(idx, bv));
                        if okb && best_hit.is_none_or(|(btf, _)| tf < btf) {
                            best_hit = Some((tf, xb));
                        }
                    }
                }
            }
            if let Some((_, xb)) = best_hit {
                pts.push(xb);
                return (pts, false);
            }
            let (p0_, n0_) = eval_k(false, nxt[0], nxt[1]);
            let (_, n1_) = eval_k(true, nxt[2], nxt[3]);
            if let Some(nrm) = unit(add(n0_, n1_)) {
                if blocker_of(p0_, nrm, 2.0e-5 * r_min).is_some() {
                    pts.push(cur);
                    return (pts, false);
                }
            }
            cur = nxt;
            pts.push(cur);
            if step_i > 24 {
                let (p0s, _) = eval_k(false, x_start[0], x_start[1]);
                if norm(sub(p0_, p0s)) < 0.7 * ds * r_maj {
                    return (pts, true);
                }
            }
        }
        (pts, false)
    };

    // Trace EK first, spawning KK and micro-EE boundary seeds.
    let mut curves_ek: Vec<(bool, Vec<[f64; 5]>)> = Vec::new();
    for i in 0..seeds_ek.len() {
        if seeds_ek[i].used {
            continue;
        }
        let is_k1 = seeds_ek[i].is_k1;
        let x0 = seeds_ek[i].x;
        let (pf, closed) = trace_ek(is_k1, x0, 1.0);
        let pts = if closed {
            pf
        } else {
            let (pb, _) = trace_ek(is_k1, x0, -1.0);
            let mut out: Vec<[f64; 5]> = pb.into_iter().skip(1).rev().collect();
            out.extend(pf);
            out
        };
        if pts.len() < 2 {
            continue;
        }
        let p3s: Vec<P3> = pts.iter().map(|x| eval_e(x[0], x[1], x[2]).0).collect();
        let sc_tor = r_maj + r_min;
        if !closed && norm(sub(p3s[p3s.len() - 1], p3s[0])) < TOL_REL_7 * sc_tor {
            let max_d = p3s
                .iter()
                .map(|&p| norm(sub(p, p3s[0])))
                .fold(0.0_f64, f64::max);
            if max_d < TOL_REL_7 * sc_tor {
                continue;
            }
        }
        for s in &mut seeds_ek {
            if !s.used && s.is_k1 == is_k1 && p3s.iter().any(|&p| norm(sub(p, s.p3)) < 0.05) {
                s.used = true;
            }
        }
        for x_ep in [pts[0], pts[pts.len() - 1]] {
            let t_other = if !is_k1 { t1 } else { t0 };
            if (x_ep[0] - t_other).abs() < TOL_REL_3
                && x_ep[3] >= -TOL_REL_3
                && x_ep[3] <= 1.0 + TOL_REL_3
            {
                let (a_, bv_) = ab_tt(x_ep[0], x_ep[1]);
                let uko = if (-a_ * x_ep[2].sin() + bv_ * x_ep[2].cos()) > 0.0 {
                    0.0
                } else {
                    1.0
                };
                let kk_seed = if !is_k1 {
                    [x_ep[3], x_ep[4], uko, x_ep[1]]
                } else {
                    [uko, x_ep[1], x_ep[3], x_ep[4]]
                };
                let (p0, _) = eval_k(false, kk_seed[0], kk_seed[1]);
                seeds_kk.push(SeedKK {
                    x: kk_seed,
                    p3: p0,
                    used: false,
                    ds: 2.0e-5,
                });
            }
            let ue_ep = (x_ep[0] - t0) / (t1 - t0);
            if (x_ep[3].abs() < TOL_REL_6 || (x_ep[3] - 1.0).abs() < TOL_REL_6)
                && ue_ep > TOL_REL_10
                && ue_ep < 1.0 - TOL_REL_10
            {
                let t_k = if is_k1 { t1 } else { t0 };
                let (a_, bv_) = ab_tt(t_k, x_ep[4]);
                let b_k = (-a_).atan2(bv_)
                    + if x_ep[3] < 0.5 {
                        0.0
                    } else {
                        std::f64::consts::PI
                    };
                let (ee_seed, oke) = newton_ee(
                    [x_ep[0], x_ep[1], x_ep[2], t_k, x_ep[4], b_k],
                    Eq6::Fix(3, t_k),
                );
                if oke {
                    let p3 = eval_e(ee_seed[0], ee_seed[1], ee_seed[2]).0;
                    seeds_ee.push(SeedEE {
                        x: ee_seed,
                        p3,
                        used: false,
                        ds: TOL_REL_5,
                    });
                }
            }
        }
        curves_ek.push((is_k1, pts));
    }

    let mut curves_ee: Vec<Vec<[f64; 6]>> = Vec::new();
    for i in 0..seeds_ee.len() {
        if seeds_ee[i].used {
            continue;
        }
        let x0 = seeds_ee[i].x;
        let ds_ee = seeds_ee[i].ds;
        let (pf, closed) = trace_ee(x0, 1.0, ds_ee);
        let pts = if closed {
            pf
        } else {
            let (pb, _) = trace_ee(x0, -1.0, ds_ee);
            let mut out: Vec<[f64; 6]> = pb.into_iter().skip(1).rev().collect();
            out.extend(pf);
            out
        };
        if pts.len() < 2 {
            continue;
        }
        let p3s: Vec<P3> = pts.iter().map(|x| eval_e(x[0], x[1], x[2]).0).collect();
        let sc_tor = r_maj + r_min;
        if !closed && norm(sub(p3s[p3s.len() - 1], p3s[0])) < TOL_REL_7 * sc_tor {
            let max_d = p3s
                .iter()
                .map(|&p| norm(sub(p, p3s[0])))
                .fold(0.0_f64, f64::max);
            if max_d < TOL_REL_7 * sc_tor {
                continue;
            }
        }
        let dedup_r = if ds_ee >= 0.005 {
            0.05
        } else {
            2.0e-5 * sc_tor
        };
        for s in &mut seeds_ee {
            if !s.used && p3s.iter().any(|&p| norm(sub(p, s.p3)) < dedup_r) {
                s.used = true;
            }
        }
        curves_ee.push(pts);
    }

    let mut curves_kk: Vec<Vec<[f64; 4]>> = Vec::new();
    for i in 0..seeds_kk.len() {
        if seeds_kk[i].used {
            continue;
        }
        let x0 = seeds_kk[i].x;
        let ds_kk = seeds_kk[i].ds;
        let (pf, closed) = trace_kk(x0, 1.0, ds_kk);
        let pts = if closed {
            pf
        } else {
            let (pb, _) = trace_kk(x0, -1.0, ds_kk);
            let mut out: Vec<[f64; 4]> = pb.into_iter().skip(1).rev().collect();
            out.extend(pf);
            out
        };
        if pts.len() < 2 {
            continue;
        }
        let p3s: Vec<P3> = pts.iter().map(|x| eval_k(false, x[0], x[1]).0).collect();
        let sc_tor = r_maj + r_min;
        if !closed && norm(sub(p3s[p3s.len() - 1], p3s[0])) < TOL_REL_7 * sc_tor {
            let max_d = p3s
                .iter()
                .map(|&p| norm(sub(p, p3s[0])))
                .fold(0.0_f64, f64::max);
            if max_d < TOL_REL_7 * sc_tor {
                continue;
            }
        }
        for s in &mut seeds_kk {
            if !s.used && p3s.iter().any(|&p| norm(sub(p, s.p3)) < 0.005) {
                s.used = true;
            }
        }
        curves_kk.push(pts);
    }

    let e_to_uv = |kid: usize, t: f64, th: f64, b: f64| -> [f64; 2] {
        if kid == 0 || kid == 1 {
            [
                (t - t0) / (t1 - t0),
                (th / std::f64::consts::TAU).rem_euclid(1.0),
            ]
        } else {
            let ui = kid - 4;
            let ru = umbilics[ui].r_umb;
            let (a, bv) = ab_tt(t, th);
            let rho = -a * b.sin() + bv * b.cos();
            [
                ((rho + ru) / (2.0 * ru)).clamp(0.0, 1.0),
                (b / std::f64::consts::TAU).rem_euclid(1.0),
            ]
        }
    };

    let surf_id_e = |t: f64, th: f64, b: f64| -> usize {
        if let Some(ui) = umb_owner(t, th) {
            return 4 + ui;
        }
        let (a, bv) = ab_tt(t, th);
        if (-a * b.sin() + bv * b.cos()) > 0.0 {
            0
        } else {
            1
        }
    };

    let split_ee_at_umb = |pts: &[[f64; 6]]| -> Vec<(usize, usize, Vec<[f64; 6]>)> {
        if umbilics.is_empty() {
            let xm = pts[pts.len() / 2];
            return vec![(
                surf_id_e(xm[0], xm[1], xm[2]),
                surf_id_e(xm[3], xm[4], xm[5]),
                pts.to_vec(),
            )];
        }
        let mut pieces = Vec::new();
        let mut cur = vec![pts[0]];
        for i in 0..(pts.len() - 1) {
            let (x0, x1) = (pts[i], pts[i + 1]);
            let (k0a, k0b) = (
                surf_id_e(x0[0], x0[1], x0[2]),
                surf_id_e(x0[3], x0[4], x0[5]),
            );
            let (k1a, k1b) = (
                surf_id_e(x1[0], x1[1], x1[2]),
                surf_id_e(x1[3], x1[4], x1[5]),
            );
            if (k0a, k0b) != (k1a, k1b) {
                let mut splits_here = Vec::new();
                for (is_a, ka0, ka1) in [(true, k0a, k1a), (false, k0b, k1b)] {
                    if ka0 != ka1 && (ka0 >= 4 || ka1 >= 4) {
                        let ui = ka0.max(ka1) - 4;
                        let ru = umbilics[ui].r_umb;
                        let mut mid = [0.0_f64; 6];
                        for m in 0..6 {
                            mid[m] = 0.5 * (x0[m] + x1[m]);
                        }
                        let (xb, ok) = newton_ee(mid, Eq6::Rho(ru, is_a));
                        let xb_f = if ok {
                            xb
                        } else {
                            let idx_t = if is_a { 0 } else { 3 };
                            let (a0, b0) = ab_tt(x0[idx_t], x0[idx_t + 1]);
                            let (a1, b1) = ab_tt(x1[idx_t], x1[idx_t + 1]);
                            let m0 = a0.hypot(b0) - ru;
                            let m1 = a1.hypot(b1) - ru;
                            let tf = if (m1 - m0).abs() > TOL_REL_12 {
                                (-m0 / (m1 - m0)).clamp(0.0, 1.0)
                            } else {
                                0.5
                            };
                            let mut lin = [0.0_f64; 6];
                            for m in 0..6 {
                                lin[m] = x0[m] + tf * (x1[m] - x0[m]);
                            }
                            lin
                        };
                        splits_here.push(xb_f);
                    }
                }
                if splits_here.len() == 1 {
                    let xb = splits_here[0];
                    cur.push(xb);
                    let xm = cur[cur.len() / 2];
                    pieces.push((
                        surf_id_e(xm[0], xm[1], xm[2]),
                        surf_id_e(xm[3], xm[4], xm[5]),
                        cur,
                    ));
                    cur = vec![xb, x1];
                } else {
                    cur.push(x1);
                }
            } else {
                cur.push(x1);
            }
        }
        let xm = cur[cur.len() / 2];
        pieces.push((
            surf_id_e(xm[0], xm[1], xm[2]),
            surf_id_e(xm[3], xm[4], xm[5]),
            cur,
        ));
        pieces
    };

    let mut raw_3d: Vec<RawCurve3D> = Vec::new();
    for pts in &curves_ee {
        for (ka, kb, sub_pts) in split_ee_at_umb(pts) {
            let p3s: Vec<P3> = sub_pts.iter().map(|x| eval_e(x[0], x[1], x[2]).0).collect();
            let uva: Vec<[f64; 2]> = sub_pts
                .iter()
                .map(|x| e_to_uv(ka, x[0], x[1], x[2]))
                .collect();
            let uvb: Vec<[f64; 2]> = sub_pts
                .iter()
                .map(|x| e_to_uv(kb, x[3], x[4], x[5]))
                .collect();
            raw_3d.push(RawCurve3D {
                p3: p3s,
                copies: vec![(ka, uva), (kb, uvb)],
                exact_seam: false,
            });
        }
    }
    for (is_k1, pts) in &curves_ek {
        let xm = pts[pts.len() / 2];
        let ke = surf_id_e(xm[0], xm[1], xm[2]);
        let kk = if *is_k1 { 3 } else { 2 };
        let p3s: Vec<P3> = pts.iter().map(|x| eval_e(x[0], x[1], x[2]).0).collect();
        let uve: Vec<[f64; 2]> = pts.iter().map(|x| e_to_uv(ke, x[0], x[1], x[2])).collect();
        let uvk: Vec<[f64; 2]> = pts
            .iter()
            .map(|x| [x[3], (x[4] / std::f64::consts::TAU).rem_euclid(1.0)])
            .collect();
        raw_3d.push(RawCurve3D {
            p3: p3s,
            copies: vec![(ke, uve), (kk, uvk)],
            exact_seam: false,
        });
    }
    for pts in &curves_kk {
        let p3s: Vec<P3> = pts.iter().map(|x| eval_k(false, x[0], x[1]).0).collect();
        let uv0: Vec<[f64; 2]> = pts
            .iter()
            .map(|x| [x[0], (x[1] / std::f64::consts::TAU).rem_euclid(1.0)])
            .collect();
        let uv1: Vec<[f64; 2]> = pts
            .iter()
            .map(|x| [x[2], (x[3] / std::f64::consts::TAU).rem_euclid(1.0)])
            .collect();
        raw_3d.push(RawCurve3D {
            p3: p3s,
            copies: vec![(2, uv0), (3, uv1)],
            exact_seam: false,
        });
    }
    for (ka, ua, kb, ub) in [
        (0usize, 0.0_f64, 2usize, 0.0_f64),
        (0, 1.0, 3, 0.0),
        (1, 0.0, 2, 1.0),
        (1, 1.0, 3, 1.0),
    ] {
        let n = 32usize;
        let mut p3s = Vec::with_capacity(n + 1);
        let mut uva = Vec::with_capacity(n + 1);
        let mut uvb = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let v = (i as f64) / (n as f64);
            p3s.push(eval_surf(ka, ua, v).0);
            uva.push([ua, v]);
            uvb.push([ub, v]);
        }
        raw_3d.push(RawCurve3D {
            p3: p3s,
            copies: vec![(ka, uva), (kb, uvb)],
            exact_seam: true,
        });
    }
    for (ui, u) in umbilics.iter().enumerate() {
        let ru = u.r_umb;
        let n = 144usize;
        for (rho, u_umb, ke) in [(ru, 1.0_f64, 0usize), (-ru, 0.0_f64, 1usize)] {
            let mut p3s = Vec::with_capacity(n + 1);
            let mut uvu = Vec::with_capacity(n + 1);
            let mut uve = Vec::with_capacity(n + 1);
            for i in 0..=n {
                let v = (i as f64) / (n as f64);
                let beta = v * std::f64::consts::TAU;
                let (t, th) = umb_tt(ui, rho, beta);
                p3s.push(eval_e(t, th, beta).0);
                uvu.push([u_umb, v]);
                uve.push([
                    (t - t0) / (t1 - t0),
                    (th / std::f64::consts::TAU).rem_euclid(1.0),
                ]);
            }
            raw_3d.push(RawCurve3D {
                p3: p3s,
                copies: vec![(4 + ui, uvu), (ke, uve)],
                exact_seam: false,
            });
        }
    }
    // Periodic v-cuts at [0.0/1.0, 0.317, 0.673] so no periodic surface ever wraps onto itself!
    for k in 0..n_surfs {
        let nu = 32usize;
        let mut p3_wrap = Vec::with_capacity(nu + 1);
        let mut uv0 = Vec::with_capacity(nu + 1);
        let mut uv1 = Vec::with_capacity(nu + 1);
        for i in 0..=nu {
            let u = (i as f64) / (nu as f64);
            p3_wrap.push(eval_surf(k, u, 0.0).0);
            uv0.push([u, 0.0]);
            uv1.push([u, 1.0]);
        }
        raw_3d.push(RawCurve3D {
            p3: p3_wrap,
            copies: vec![(k, uv0), (k, uv1)],
            exact_seam: true,
        });
        for vc in [0.317_f64, 0.673_f64] {
            let mut p3_c = Vec::with_capacity(nu + 1);
            let mut uvc = Vec::with_capacity(nu + 1);
            for i in 0..=nu {
                let u = (i as f64) / (nu as f64);
                p3_c.push(eval_surf(k, u, vc).0);
                uvc.push([u, vc]);
            }
            raw_3d.push(RawCurve3D {
                p3: p3_c,
                copies: vec![(k, uvc)],
                exact_seam: true,
            });
        }
    }

    let periodic_u = vec![false; n_surfs];
    let periodic_v = vec![true; n_surfs];
    build_trimmed_authored_k(
        n_surfs,
        &periodic_u,
        &periodic_v,
        raw_3d,
        r_min,
        TOL_REL_6 * r_min,
        3.0e-5,
        TOL_REL_8,
        3.0e-5,
        |k, u, v| eval_surf(k, u, v).0,
        |k, u, v| eval_surf(k, u, v),
        |k, samples| {
            let pt_in = samples[0];
            if (k == 0 || k == 1)
                && umb_owner(t0 + pt_in[0] * (t1 - t0), pt_in[1] * std::f64::consts::TAU).is_some()
            {
                return false;
            }
            samples.iter().all(|&[u, v]| {
                let (p, n) = eval_surf(k, u, v);
                sdf_sweep(add(p, scale(n, 2.0e-5 * r_min))).0 > 0.0
            })
        },
        "solid_sweep.torus_dual_rot_trimmed",
    )
}

fn build_torus_planar_bezier(
    center: P3,
    axis: P3,
    r_maj: f64,
    r_min: f64,
    ctrl: &[P3],
    up: P3,
    orient_with_tangent: bool,
) -> Result<SolidSweepOutput, Cause> {
    if ctrl.len() != 4 || !(r_maj > r_min && r_min > 0.0) || !orient_with_tangent {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "torus planar bezier sweep requires 4 ctrl pts, ring torus, and orient_with_tangent",
        ));
    }
    let p_ctrl = [ctrl[0], ctrl[1], ctrl[2], ctrl[3]];
    let ez = unit(up).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier up"))?;
    let ax_u = unit(axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus axis"))?;
    let z_ref = dot(p_ctrl[0], ez);
    for cp in &p_ctrl {
        if (dot(*cp, ez) - z_ref).abs() > TOL_REL_8 * (1.0 + norm(*cp)) {
            return Err(refuse(
                RefusalKind::ProfileCollapse,
                "bezier control points not planar",
            ));
        }
    }
    let dp0 = d_cubic_bezier_3d(&p_ctrl, 0.0);
    let tx0 = unit(sub(dp0, scale(ez, dot(dp0, ez))))
        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier t=0 tangent"))?;
    let ty0 = cross(ez, tx0);
    let shift = sub(center, p_ctrl[0]);
    let sx = dot(shift, tx0);
    let sy = dot(shift, ty0);
    let sz = dot(shift, ez);
    if sx.abs() > TOL_REL_7 * r_maj
        || sy.abs() > TOL_REL_7 * r_maj
        || dot(ax_u, ty0).abs() < 1.0 - TOL_REL_6
    {
        return Err(refuse(
            RefusalKind::NotBuilt {
                link: "M2-torus-bezier".into(),
            },
            "general tilted/offset torus planar bezier requires general frame",
        ));
    }

    let bez_frame = |t: f64| -> (P3, P3, P3, f64) {
        let pos = add(eval_cubic_bezier_3d(&p_ctrl, t), scale(ez, sz));
        let dp = d_cubic_bezier_3d(&p_ctrl, t);
        let ddp = dd_cubic_bezier_3d(&p_ctrl, t);
        let sp = norm(dp).max(TOL_REL_12);
        let tx = scale(dp, 1.0 / sp);
        let ty = cross(ez, tx);
        let kap = dot(cross(dp, ddp), ez) / (sp * sp * sp);
        (pos, tx, ty, kap)
    };

    let eval_e_tb = |t: f64, th: f64, b: f64| -> (P3, P3) {
        let (pos, tx, ty, _) = bez_frame(t);
        let er = add(scale(tx, th.cos()), scale(ez, th.sin()));
        let n = add(scale(er, b.cos()), scale(ty, b.sin()));
        (add(pos, add(scale(er, r_maj), scale(n, r_min))), n)
    };

    let b_rl = |kap: f64| -> (f64, f64) {
        let br = (-1.0_f64).atan2(kap * r_maj);
        (br, br + std::f64::consts::PI)
    };

    // 6 surfaces:
    // 0: Env(b_left), 1: Env(b_right), 2: M2(th=+pi/2), 3: M3(th=-pi/2), 4: K0(t=0), 5: K1(t=1)
    let eval_surf = |k: usize, u: f64, v: f64| -> (P3, P3) {
        match k {
            0 | 1 => {
                let (_, _, _, kap) = bez_frame(u);
                let (br, bl) = b_rl(kap);
                let b = if k == 0 { bl } else { br };
                eval_e_tb(u, v * std::f64::consts::TAU, b)
            }
            2 | 3 => {
                let (_, _, _, kap) = bez_frame(u);
                let (br, bl) = b_rl(kap);
                let th = if k == 2 {
                    std::f64::consts::FRAC_PI_2
                } else {
                    -std::f64::consts::FRAC_PI_2
                };
                eval_e_tb(u, th, br + v * (bl - br))
            }
            _ => {
                let t = if k == 4 { 0.0 } else { 1.0 };
                let (_, _, _, kap) = bez_frame(t);
                let (br, _) = b_rl(kap);
                eval_e_tb(t, v * std::f64::consts::TAU, br + u * std::f64::consts::TAU)
            }
        }
    };

    let n_orb = 601usize;
    let mut ts_orb = Vec::with_capacity(n_orb);
    let mut orb_frames = Vec::with_capacity(n_orb);
    for i in 0..n_orb {
        let t = (i as f64) / ((n_orb - 1) as f64);
        ts_orb.push(t);
        orb_frames.push(bez_frame(t));
    }

    let sdf_at = |t: f64, pt: P3| -> f64 {
        let (pos, tx, ty, _) = bez_frame(t);
        let q = sub(pt, pos);
        let qx = dot(q, tx);
        let qz = dot(q, ez);
        let qy = dot(q, ty);
        (qx.hypot(qz) - r_maj).hypot(qy) - r_min
    };

    let sdf_sweep = |pt: P3| -> (f64, f64) {
        let mut best_i = 0usize;
        let mut md = f64::INFINITY;
        for (i, &(pos, tx, ty, _)) in orb_frames.iter().enumerate() {
            let q = sub(pt, pos);
            let qx = dot(q, tx);
            let qz = dot(q, ez);
            let qy = dot(q, ty);
            let d = (qx.hypot(qz) - r_maj).hypot(qy) - r_min;
            if d < md {
                md = d;
                best_i = i;
            }
        }
        if best_i > 0 && best_i + 1 < n_orb && md < 0.05 * r_min {
            let mut lo = ts_orb[best_i - 1];
            let mut hi = ts_orb[best_i + 1];
            let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
            let mut c1 = hi - gr * (hi - lo);
            let mut d1 = lo + gr * (hi - lo);
            let mut fc = sdf_at(c1, pt);
            let mut fd = sdf_at(d1, pt);
            for _ in 0..18 {
                if fc < fd {
                    hi = d1;
                    d1 = c1;
                    fd = fc;
                    c1 = hi - gr * (hi - lo);
                    fc = sdf_at(c1, pt);
                } else {
                    lo = c1;
                    c1 = d1;
                    fc = fd;
                    d1 = lo + gr * (hi - lo);
                    fd = sdf_at(d1, pt);
                }
            }
            if fc < fd { (fc, c1) } else { (fd, d1) }
        } else {
            (md, ts_orb[best_i])
        }
    };

    let blocker_of = |pw: P3, nw: P3, eps: f64| -> Option<(usize, f64, f64)> {
        let (md, bt) = sdf_sweep(add(pw, scale(nw, eps)));
        if md > 0.0 {
            return None;
        }
        let (pos, tx, ty, kap) = bez_frame(bt);
        let q = sub(pw, pos);
        let qx = dot(q, tx);
        let qz = dot(q, ez);
        let qy = dot(q, ty);
        let th_b = qz.atan2(qx).rem_euclid(std::f64::consts::TAU);
        let b_pt = qy.atan2(qx.hypot(qz) - r_maj);
        let (br, _) = b_rl(kap);
        if bt <= TOL_REL_5 {
            let ub = ((b_pt - br).rem_euclid(std::f64::consts::TAU)) / std::f64::consts::TAU;
            Some((4, ub, th_b / std::f64::consts::TAU))
        } else if bt >= 1.0 - TOL_REL_5 {
            let ub = ((b_pt - br).rem_euclid(std::f64::consts::TAU)) / std::f64::consts::TAU;
            Some((5, ub, th_b / std::f64::consts::TAU))
        } else {
            let db = (b_pt - br + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            let k_env = if db.abs() < std::f64::consts::FRAC_PI_2 {
                1
            } else {
                0
            };
            Some((k_env, bt, th_b / std::f64::consts::TAU))
        }
    };

    let jac_s = |k: usize, u: f64, v: f64| -> [P3; 2] {
        let h = TOL_REL_7;
        let (p0, _) = eval_surf(k, u, v);
        let (pu, _) = eval_surf(k, u + h, v);
        let (pv, _) = eval_surf(k, u, v + h);
        [scale(sub(pu, p0), 1.0 / h), scale(sub(pv, p0), 1.0 / h)]
    };

    let newton_4 = |k: usize,
                    m: usize,
                    x_init: [f64; 4],
                    fix: Option<(usize, f64)>,
                    plane: Option<(&[f64; 4], &[f64; 4])>|
     -> ([f64; 4], bool) {
        let mut x = x_init;
        for _ in 0..22 {
            let (pk, _) = eval_surf(k, x[0], x[1]);
            let (pm, _) = eval_surf(m, x[2], x[3]);
            let (r4, row4) = if let Some((idx, val)) = fix {
                let mut r = vec![0.0_f64; 4];
                r[idx] = 1.0;
                (x[idx] - val, r)
            } else if let Some((nt, xref)) = plane {
                let d: f64 = (0..4).map(|i| nt[i] * (x[i] - xref[i])).sum();
                (d, nt.to_vec())
            } else {
                return (x, false);
            };
            let rhs = [pk[0] - pm[0], pk[1] - pm[1], pk[2] - pm[2], r4];
            let fnrm: f64 = rhs.iter().map(|v| v * v).sum::<f64>().sqrt();
            if fnrm < TOL_REL_12 {
                return (x, true);
            }
            let jk = jac_s(k, x[0], x[1]);
            let jm = jac_s(m, x[2], x[3]);
            let mut jmat = vec![vec![0.0_f64; 4]; 4];
            for r in 0..3 {
                jmat[r][0] = jk[0][r];
                jmat[r][1] = jk[1][r];
                jmat[r][2] = -jm[0][r];
                jmat[r][3] = -jm[1][r];
            }
            jmat[3] = row4;
            let mut bvec = rhs.to_vec();
            let Some(mut dx) = solve_linear_dense(&mut jmat, &mut bvec) else {
                return (x, false);
            };
            let st: f64 = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
            if st > 0.06 {
                let s = 0.06 / st;
                for v in &mut dx {
                    *v *= s;
                }
            }
            for i in 0..4 {
                x[i] -= dx[i];
            }
        }
        let (pk, _) = eval_surf(k, x[0], x[1]);
        let (pm, _) = eval_surf(m, x[2], x[3]);
        (x, norm(sub(pk, pm)) < TOL_REL_10)
    };

    struct Seed4 {
        k: usize,
        m: usize,
        x: [f64; 4],
        p3: P3,
        used: bool,
    }
    let mut seeds: Vec<Seed4> = Vec::new();
    for k in [0usize, 1usize] {
        let (nu, nv) = (24usize, 48usize);
        let mut g: Vec<Vec<Option<(usize, f64, f64)>>> = vec![vec![None; nv]; nu + 1];
        for (iu, row) in g.iter_mut().enumerate() {
            for (iv, slot) in row.iter_mut().enumerate() {
                let (pw, nw) = eval_surf(k, (iu as f64) / (nu as f64), (iv as f64) / (nv as f64));
                *slot = blocker_of(pw, nw, 2.0e-4 * r_min);
            }
        }
        for iu in 0..=nu {
            for iv in 0..nv {
                let b0 = g[iu][iv];
                for (du_i, dv_i) in [(1usize, 0usize), (0usize, 1usize)] {
                    let iu2 = iu + du_i;
                    if iu2 > nu {
                        continue;
                    }
                    let iv2 = (iv + dv_i) % nv;
                    let b1 = g[iu2][iv2];
                    let (m, ub, vb) = match (b0, b1) {
                        (None, Some(b)) | (Some(b), None) => b,
                        _ => continue,
                    };
                    if m == k || m == 2 || m == 3 {
                        continue;
                    }
                    let um = 0.5 * ((iu + iu2) as f64) / (nu as f64);
                    let vm = ((iv as f64) + 0.5 * (dv_i as f64)) / (nv as f64);
                    let fix_idx = if dv_i == 1 { 0 } else { 1 };
                    let fix_val = if dv_i == 1 { um } else { vm };
                    let (x, ok) = newton_4(k, m, [um, vm, ub, vb], Some((fix_idx, fix_val)), None);
                    if ok && x[0] >= -TOL_REL_3 && x[0] <= 1.0 + TOL_REL_3 {
                        let (p3, nk) = eval_surf(k, x[0], x[1]);
                        let (_, nm) = eval_surf(m, x[2], x[3]);
                        if norm(cross(nk, nm)) > 0.05 {
                            seeds.push(Seed4 {
                                k,
                                m,
                                x,
                                p3,
                                used: false,
                            });
                        }
                    }
                }
            }
        }
    }

    let trace_4 = |k: usize, m: usize, x0: [f64; 4], sgn: f64| -> Vec<[f64; 4]> {
        let mut pts = vec![x0];
        let mut cur = x0;
        let mut prev: Option<[f64; 4]> = None;
        let ds = 0.005_f64;
        for step_i in 0..1600 {
            let jk = jac_s(k, cur[0], cur[1]);
            let jm = jac_s(m, cur[2], cur[3]);
            let mut j3 = vec![vec![0.0_f64; 4]; 3];
            for r in 0..3 {
                j3[r][0] = jk[0][r];
                j3[r][1] = jk[1][r];
                j3[r][2] = -jm[0][r];
                j3[r][3] = -jm[1][r];
            }
            let Some(tv) = null_vec_1d(&j3, 4) else {
                break;
            };
            let mut tan = [tv[0], tv[1], tv[2], tv[3]];
            let flip = match prev {
                None => sgn < 0.0,
                Some(p) => (0..4).map(|i| tan[i] * p[i]).sum::<f64>() < 0.0,
            };
            if flip {
                for v in &mut tan {
                    *v = -*v;
                }
            }
            prev = Some(tan);
            let mut pred = [0.0_f64; 4];
            for i in 0..4 {
                pred[i] = cur[i] + ds * tan[i];
            }
            let (mut nxt, mut ok) = newton_4(k, m, pred, None, Some((&tan, &pred)));
            if !ok {
                let mut pred2 = [0.0_f64; 4];
                for i in 0..4 {
                    pred2[i] = cur[i] + 0.25 * ds * tan[i];
                }
                (nxt, ok) = newton_4(k, m, pred2, None, Some((&tan, &pred2)));
                if !ok {
                    break;
                }
            }
            let mut hit: Option<(f64, [f64; 4])> = None;
            for (idx, bv) in [(0usize, 0.0_f64), (0, 1.0)] {
                if step_i == 0 && (cur[idx] - bv).abs() < TOL_REL_5 {
                    continue;
                }
                if (cur[idx] - bv) * (nxt[idx] - bv) <= 0.0
                    && (nxt[idx] - cur[idx]).abs() > TOL_REL_12
                {
                    let tf = (bv - cur[idx]) / (nxt[idx] - cur[idx]);
                    let mut g = [0.0_f64; 4];
                    for i in 0..4 {
                        g[i] = cur[i] + tf * (nxt[i] - cur[i]);
                    }
                    let (xb, okb) = newton_4(k, m, g, Some((idx, bv)), None);
                    if okb && hit.is_none_or(|(btf, _)| tf < btf) {
                        hit = Some((tf, xb));
                    }
                }
            }
            if let Some((_, xb)) = hit {
                pts.push(xb);
                break;
            }
            if step_i > 0 && (nxt[0] < -0.02 || nxt[0] > 1.02) {
                break;
            }
            cur = nxt;
            pts.push(cur);
        }
        pts
    };

    let mut raw_3d: Vec<RawCurve3D> = Vec::new();
    for i in 0..seeds.len() {
        if seeds[i].used {
            continue;
        }
        let (k, m, x0) = (seeds[i].k, seeds[i].m, seeds[i].x);
        let pf = trace_4(k, m, x0, 1.0);
        let pb = trace_4(k, m, x0, -1.0);
        let mut pts: Vec<[f64; 4]> = pb.into_iter().skip(1).rev().collect();
        pts.extend(pf);
        if pts.len() < 2 {
            continue;
        }
        let p3_scan: Vec<P3> = pts.iter().map(|x| eval_surf(k, x[0], x[1]).0).collect();
        for s in &mut seeds {
            if !s.used && s.k == k && s.m == m && p3_scan.iter().any(|&p| norm(sub(p, s.p3)) < 0.08)
            {
                s.used = true;
            }
        }
        if (k, m) == (0, 5) {
            if pts[0][0] > pts[pts.len() - 1][0] {
                pts.reverse();
            }
            pts[0] = [1.0, 0.25, 0.5, 0.25];
            let l = pts.len() - 1;
            pts[l] = [1.0, -0.25, 0.5, 0.75];
        } else if (k, m) == (1, 4) {
            if pts[0][1].rem_euclid(1.0) < 0.5 {
                pts.reverse();
            }
            pts[0] = [0.0, 0.75, 1.0, -0.25];
            let l = pts.len() - 1;
            pts[l] = [0.0, 0.25, 1.0, 0.25];
        }
        let p3s: Vec<P3> = pts.iter().map(|x| eval_surf(k, x[0], x[1]).0).collect();
        let uvk: Vec<[f64; 2]> = pts.iter().map(|x| [x[0], x[1].rem_euclid(1.0)]).collect();
        let uvm: Vec<[f64; 2]> = pts
            .iter()
            .map(|x| [x[2].rem_euclid(1.0), x[3].rem_euclid(1.0)])
            .collect();
        raw_3d.push(RawCurve3D {
            p3: p3s,
            copies: vec![(k, uvk), (m, uvm)],
            exact_seam: false,
        });
    }

    // Analytic seams: Env(0/1)<->M2/M3, Env(0)<->K(0/1), Env(1)<->K(0/1), M2/M3<->K(0/1)
    let nt = 64usize;
    for (ke, ve) in [(0usize, 1.0_f64), (1usize, 0.0_f64)] {
        for (km, v_env) in [(2usize, 0.25_f64), (3usize, 0.75_f64)] {
            let mut p3s = Vec::with_capacity(nt + 1);
            let mut uve = Vec::with_capacity(nt + 1);
            let mut uvm = Vec::with_capacity(nt + 1);
            for i in 0..=nt {
                let u = (i as f64) / (nt as f64);
                p3s.push(eval_surf(ke, u, v_env).0);
                uve.push([u, v_env]);
                uvm.push([u, ve]);
            }
            raw_3d.push(RawCurve3D {
                p3: p3s,
                copies: vec![(ke, uve), (km, uvm)],
                exact_seam: true,
            });
        }
    }
    for (kk, ue) in [(4usize, 0.0_f64), (5usize, 1.0_f64)] {
        let nth = 4usize;
        let mut p3s = Vec::with_capacity(nth + 1);
        let mut uve = Vec::with_capacity(nth + 1);
        let mut uvk = Vec::with_capacity(nth + 1);
        for i in 0..=nth {
            let v = (i as f64) / (nth as f64);
            p3s.push(eval_surf(0, ue, v).0);
            uve.push([ue, v]);
            uvk.push([0.5, v]);
        }
        raw_3d.push(RawCurve3D {
            p3: p3s,
            copies: vec![(0, uve), (kk, uvk)],
            exact_seam: true,
        });
        let segs_v = if kk == 4 {
            [
                (0.25_f64, 0.75_f64, 0.0_f64),
                (0.75, 1.0, 1.0),
                (0.0, 0.25, 1.0),
            ]
        } else {
            [
                (0.25_f64, 0.75_f64, 1.0_f64),
                (0.75, 1.0, 0.0),
                (0.0, 0.25, 0.0),
            ]
        };
        for (va, vb, uk_val) in segs_v {
            let nn = 4usize;
            let mut p3_1 = Vec::with_capacity(nn + 1);
            let mut uve_1 = Vec::with_capacity(nn + 1);
            let mut uvk_1 = Vec::with_capacity(nn + 1);
            for i in 0..=nn {
                let v = va + (vb - va) * (i as f64) / (nn as f64);
                p3_1.push(eval_surf(1, ue, v).0);
                uve_1.push([ue, v]);
                uvk_1.push([uk_val, v]);
            }
            raw_3d.push(RawCurve3D {
                p3: p3_1,
                copies: vec![(1, uve_1), (kk, uvk_1)],
                exact_seam: true,
            });
        }
    }
    let nb = 4usize;
    for (km, vk) in [(2usize, 0.25_f64), (3usize, 0.75_f64)] {
        for (kk, um) in [(4usize, 0.0_f64), (5usize, 1.0_f64)] {
            let mut p3s = Vec::with_capacity(nb + 1);
            let mut uvm = Vec::with_capacity(nb + 1);
            let mut uvk = Vec::with_capacity(nb + 1);
            for i in 0..=nb {
                let s = (i as f64) / (nb as f64);
                p3s.push(eval_surf(km, um, s).0);
                uvm.push([um, s]);
                uvk.push([0.5 * s, vk]);
            }
            raw_3d.push(RawCurve3D {
                p3: p3s,
                copies: vec![(km, uvm), (kk, uvk)],
                exact_seam: true,
            });
        }
    }
    // Periodic v-cuts at [0.0/1.0, 0.317, 0.673] on Env(0,1) and K(4,5).
    for k in [0usize, 1usize, 4usize, 5usize] {
        let mut p3_w = Vec::with_capacity(5);
        let mut uv0 = Vec::with_capacity(5);
        let mut uv1 = Vec::with_capacity(5);
        for i in 0..=4 {
            let u = (i as f64) / 4.0;
            p3_w.push(eval_surf(k, u, 0.0).0);
            uv0.push([u, 0.0]);
            uv1.push([u, 1.0]);
        }
        raw_3d.push(RawCurve3D {
            p3: p3_w,
            copies: vec![(k, uv0), (k, uv1)],
            exact_seam: true,
        });
        for vc in [0.317_f64, 0.673_f64] {
            let mut p3_c = Vec::with_capacity(5);
            let mut uvc = Vec::with_capacity(5);
            for i in 0..=4 {
                let u = (i as f64) / 4.0;
                p3_c.push(eval_surf(k, u, vc).0);
                uvc.push([u, vc]);
            }
            raw_3d.push(RawCurve3D {
                p3: p3_c,
                copies: vec![(k, uvc)],
                exact_seam: true,
            });
        }
    }

    let periodic_u = [false, false, false, false, true, true];
    let periodic_v = [true, true, false, false, true, true];
    build_trimmed_authored_k(
        6,
        &periodic_u,
        &periodic_v,
        raw_3d,
        r_min,
        TOL_REL_6 * r_min,
        2.0e-4,
        TOL_REL_8,
        2.0e-4,
        |k, u, v| eval_surf(k, u, v).0,
        |k, u, v| eval_surf(k, u, v),
        |k, samples| {
            samples.iter().all(|&[u, v]| {
                let (p, n) = eval_surf(k, u, v);
                blocker_of(p, n, 8.0e-4 * r_min).is_none()
            })
        },
        "solid_sweep.torus_planar_bezier",
    )
}

fn build_poly_dual_rot(
    poly: &PolyRep,
    ax_a_orig: P3,
    ax_a_dir: P3,
    rate_a: f64,
    ax_b_orig: P3,
    ax_b_dir: P3,
    rate_b: f64,
    t0: f64,
    t1: f64,
) -> Result<SolidSweepOutput, Cause> {
    if !(t1 > t0) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid dual-rotation polyhedron time interval",
        ));
    }
    let ax_a_u = unit(ax_a_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis_a"))?;
    let ax_b_u = unit(ax_b_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis_b"))?;
    let sc = poly_scale(poly).max(TOL_REL_6);

    // Extract undirected edges (va, vb, fi, fj) where fi walks va -> vb and fj walks vb -> va.
    struct PolyEdge {
        va: usize,
        vb: usize,
        fi: usize,
        fj: usize,
    }
    let mut half_map: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut edges: Vec<PolyEdge> = Vec::new();
    let n_faces = poly.faces.len();
    for (fi, f) in poly.faces.iter().enumerate() {
        let m = f.len();
        for k in 0..m {
            let va = f[k];
            let vb = f[(k + 1) % m];
            if let Some(&fj) = half_map.get(&(vb, va)) {
                edges.push(PolyEdge { va, vb, fi, fj });
            } else {
                half_map.insert((va, vb), fi);
            }
        }
    }
    if edges.len() * 2 != poly.faces.iter().map(|f| f.len()).sum::<usize>() {
        return Err(refuse(
            RefusalKind::WindingAuditFailed,
            "polyhedron edges are not closed 2-manifold",
        ));
    }
    let n_edges = edges.len();

    // Orthonormal 2-D UV charts [0, 1]^2 for each planar face fi of poly.
    struct FaceChart {
        orig: P3,
        eu: P3,
        ev: P3,
        amin: f64,
        da: f64,
        bmin: f64,
        db: f64,
        poly2d: Vec<[f64; 2]>,
    }
    let mut charts: Vec<FaceChart> = Vec::with_capacity(n_faces);
    for (fi, f) in poly.faces.iter().enumerate() {
        let n_f = poly.normals[fi];
        let orig = poly.verts[f[0]];
        let e0 = unit(sub(poly.verts[f[1]], orig))
            .ok_or_else(|| refuse(RefusalKind::ProfileCollapse, "degenerate poly edge"))?;
        let ev = cross(n_f, e0);
        let mut amin = f64::INFINITY;
        let mut amax = f64::NEG_INFINITY;
        let mut bmin = f64::INFINITY;
        let mut bmax = f64::NEG_INFINITY;
        let mut ab_pts = Vec::with_capacity(f.len());
        for &vi in f {
            let d = sub(poly.verts[vi], orig);
            let a = dot(d, e0);
            let b = dot(d, ev);
            amin = amin.min(a);
            amax = amax.max(a);
            bmin = bmin.min(b);
            bmax = bmax.max(b);
            ab_pts.push([a, b]);
        }
        let da = (amax - amin).max(TOL_REL_12);
        let db = (bmax - bmin).max(TOL_REL_12);
        let poly2d = ab_pts
            .into_iter()
            .map(|[a, b]| [(a - amin) / da, (b - bmin) / db])
            .collect();
        charts.push(FaceChart {
            orig,
            eu: e0,
            ev,
            amin,
            da,
            bmin,
            db,
            poly2d,
        });
    }

    let face_uv_to_local = |fi: usize, u: f64, v: f64| -> P3 {
        let ch = &charts[fi];
        let a = ch.amin + u * ch.da;
        let b = ch.bmin + v * ch.db;
        add(ch.orig, add(scale(ch.eu, a), scale(ch.ev, b)))
    };

    let local_to_face_uv = |fi: usize, q: P3| -> [f64; 2] {
        let ch = &charts[fi];
        let d = sub(q, ch.orig);
        [
            (dot(d, ch.eu) - ch.amin) / ch.da,
            (dot(d, ch.ev) - ch.bmin) / ch.db,
        ]
    };

    let phi_face = |t: f64, fi: usize, q: P3| -> f64 {
        let (v0, w) = dual_rot_v_loc(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        dot(add(v0, cross(w, q)), poly.normals[fi])
    };

    // Detect which faces sweep an interior grazing envelope F_env (min phi < 0 < max phi).
    let fenv_endpoints = |t: f64, fi: usize| -> Option<(P3, P3, usize, usize, f64, f64)> {
        let f = &poly.faces[fi];
        let m = f.len();
        let vals: Vec<f64> = f
            .iter()
            .map(|&vi| phi_face(t, fi, poly.verts[vi]))
            .collect();
        let vmin = vals.iter().copied().fold(f64::INFINITY, f64::min);
        let vmax = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !(vmin < -TOL_REL_10 * sc && vmax > TOL_REL_10 * sc) {
            return None;
        }
        let (_, w) = dual_rot_v_loc(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let dir_zero = cross(poly.normals[fi], cross(poly.normals[fi], w));
        let mut hits: Vec<(P3, usize, usize, f64)> = Vec::new();
        for k in 0..m {
            let kn = (k + 1) % m;
            let (p0, p1) = (vals[k], vals[kn]);
            let (va, vb) = (f[k], f[kn]);
            if (p0 <= 0.0 && p1 >= 0.0) || (p0 >= 0.0 && p1 <= 0.0) {
                if (p1 - p0).abs() > TOL_REL_14 * sc {
                    let s = (-p0 / (p1 - p0)).clamp(0.0, 1.0);
                    let q = add(
                        poly.verts[va],
                        scale(sub(poly.verts[vb], poly.verts[va]), s),
                    );
                    if hits
                        .iter()
                        .all(|&(hp, _, _, _)| norm(sub(hp, q)) > TOL_REL_9 * sc)
                    {
                        hits.push((q, va, vb, s));
                    }
                }
            }
        }
        if hits.len() != 2 {
            return None;
        }
        if dot(sub(hits[1].0, hits[0].0), dir_zero) < 0.0 {
            hits.swap(0, 1);
        }
        Some((
            hits[0].0, hits[1].0, hits[0].1, hits[1].1, hits[0].3, hits[1].3,
        ))
    };

    let mut fenv_faces: Vec<usize> = Vec::new();
    let mut face_to_fenv: Vec<Option<usize>> = vec![None; n_faces];
    for fi in 0..n_faces {
        let mut active = false;
        for q in 0..=160 {
            let t = t0 + (t1 - t0) * (q as f64) / 160.0;
            if fenv_endpoints(t, fi).is_some() {
                active = true;
                break;
            }
        }
        if active {
            face_to_fenv[fi] = Some(fenv_faces.len());
            fenv_faces.push(fi);
        }
    }
    let n_fenv = fenv_faces.len();
    let n_surfs = 2 * n_faces + n_edges + n_fenv;

    let eval_surf = |k: usize, u: f64, v: f64| -> (P3, P3) {
        if k < 2 * n_faces {
            let is_k1 = k >= n_faces;
            let fi = if is_k1 { k - n_faces } else { k };
            let tc = if is_k1 { t1 } else { t0 };
            let (cols, p0) =
                dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, tc);
            let q = face_uv_to_local(fi, u, v);
            (
                add(p0, mat3_mul_vec(&cols, q)),
                mat3_mul_vec(&cols, poly.normals[fi]),
            )
        } else if k < 2 * n_faces + n_edges {
            let ei = k - 2 * n_faces;
            let ed = &edges[ei];
            let t = t0 + u * (t1 - t0);
            let q = add(
                poly.verts[ed.va],
                scale(sub(poly.verts[ed.vb], poly.verts[ed.va]), v),
            );
            let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
            let pi_v = phi_face(t, ed.fi, q);
            let pj_v = phi_face(t, ed.fj, q);
            let n_loc = if pi_v * pj_v <= 0.0 {
                unit(add(
                    scale(poly.normals[ed.fi], pj_v.abs()),
                    scale(poly.normals[ed.fj], pi_v.abs()),
                ))
                .unwrap_or_else(|| {
                    unit(add(poly.normals[ed.fi], poly.normals[ed.fj]))
                        .unwrap_or(poly.normals[ed.fi])
                })
            } else {
                unit(add(poly.normals[ed.fi], poly.normals[ed.fj])).unwrap_or(poly.normals[ed.fi])
            };
            (add(p0, mat3_mul_vec(&cols, q)), mat3_mul_vec(&cols, n_loc))
        } else {
            let gi = k - (2 * n_faces + n_edges);
            let fi = fenv_faces[gi];
            let t = t0 + u * (t1 - t0);
            let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
            if let Some((qa, qb, _, _, _, _)) = fenv_endpoints(t, fi) {
                let q = add(qa, scale(sub(qb, qa), v));
                (
                    add(p0, mat3_mul_vec(&cols, q)),
                    mat3_mul_vec(&cols, poly.normals[fi]),
                )
            } else {
                (p0, mat3_mul_vec(&cols, poly.normals[fi]))
            }
        }
    };

    // Exact convex-polyhedron SDF at pose t: max over faces of dot(q - poly_pt_f, n_f).
    let n_orb = 241usize;
    let mut ts_orb = Vec::with_capacity(n_orb);
    let mut orb_poses = Vec::with_capacity(n_orb);
    for i in 0..n_orb {
        let t = t0 + (t1 - t0) * (i as f64) / ((n_orb - 1) as f64);
        ts_orb.push(t);
        orb_poses.push(dual_rot_pose(
            ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t,
        ));
    }

    let sdf_poly_at = |t: f64, pt: P3| -> (f64, usize) {
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let q = mat3_t_mul_vec(&cols, sub(pt, p0));
        let mut best_f = 0usize;
        let mut md = f64::NEG_INFINITY;
        for (fi, f) in poly.faces.iter().enumerate() {
            let d = dot(sub(q, poly.verts[f[0]]), poly.normals[fi]);
            if d > md {
                md = d;
                best_f = fi;
            }
        }
        (md, best_f)
    };

    let sdf_sweep = |pt: P3| -> (f64, f64) {
        let mut best_i = 0usize;
        let mut md = f64::INFINITY;
        for (i, (cols, p0)) in orb_poses.iter().enumerate() {
            let q = mat3_t_mul_vec(cols, sub(pt, *p0));
            let mut d_f = f64::NEG_INFINITY;
            for (fi, f) in poly.faces.iter().enumerate() {
                d_f = d_f.max(dot(sub(q, poly.verts[f[0]]), poly.normals[fi]));
            }
            if d_f < md {
                md = d_f;
                best_i = i;
            }
        }
        if best_i > 0 && best_i + 1 < n_orb && md < 0.08 * sc {
            let mut lo = ts_orb[best_i - 1];
            let mut hi = ts_orb[best_i + 1];
            let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
            let mut c1 = hi - gr * (hi - lo);
            let mut d1 = lo + gr * (hi - lo);
            let mut fc = sdf_poly_at(c1, pt).0;
            let mut fd = sdf_poly_at(d1, pt).0;
            for _ in 0..18 {
                if fc < fd {
                    hi = d1;
                    d1 = c1;
                    fd = fc;
                    c1 = hi - gr * (hi - lo);
                    fc = sdf_poly_at(c1, pt).0;
                } else {
                    lo = c1;
                    c1 = d1;
                    fc = fd;
                    d1 = lo + gr * (hi - lo);
                    fd = sdf_poly_at(d1, pt).0;
                }
            }
            if fc < fd { (fc, c1) } else { (fd, d1) }
        } else {
            (md, ts_orb[best_i])
        }
    };

    let blocker_of = |pw: P3, nw: P3, eps: f64| -> Option<(usize, f64, f64)> {
        let (md, bt) = sdf_sweep(add(pw, scale(nw, eps)));
        if md > 0.0 {
            return None;
        }
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, bt);
        let q = mat3_t_mul_vec(&cols, sub(pw, p0));
        let mut best_f = 0usize;
        let mut max_d = f64::NEG_INFINITY;
        for (fi, f) in poly.faces.iter().enumerate() {
            let d = dot(sub(q, poly.verts[f[0]]), poly.normals[fi]);
            if d > max_d {
                max_d = d;
                best_f = fi;
            }
        }
        if bt <= t0 + TOL_REL_5 {
            let uv = local_to_face_uv(best_f, q);
            return Some((best_f, uv[0], uv[1]));
        }
        if bt >= t1 - TOL_REL_5 {
            let uv = local_to_face_uv(best_f, q);
            return Some((n_faces + best_f, uv[0], uv[1]));
        }
        let ub = (bt - t0) / (t1 - t0);
        // Nearest edge on polyhedron vs interior F_env:
        let mut best_e: Option<(f64, usize, f64)> = None;
        for (ei, ed) in edges.iter().enumerate() {
            if ed.fi != best_f && ed.fj != best_f {
                continue;
            }
            let ev = sub(poly.verts[ed.vb], poly.verts[ed.va]);
            let l2 = dot(ev, ev).max(TOL_ZERO_24);
            let s = (dot(sub(q, poly.verts[ed.va]), ev) / l2).clamp(0.0, 1.0);
            let de = norm(sub(q, add(poly.verts[ed.va], scale(ev, s))));
            if best_e.is_none_or(|(bd, _, _)| de < bd) {
                best_e = Some((de, ei, s));
            }
        }
        if let Some((de, ei, s)) = best_e {
            if de < 0.05 * sc {
                return Some((2 * n_faces + ei, ub, s));
            }
        }
        if let Some(gi) = face_to_fenv[best_f] {
            if let Some((qa, qb, _, _, _, _)) = fenv_endpoints(bt, best_f) {
                let d = sub(qb, qa);
                let l2 = dot(d, d).max(TOL_ZERO_24);
                let vf = (dot(sub(q, qa), d) / l2).clamp(0.0, 1.0);
                return Some((2 * n_faces + n_edges + gi, ub, vf));
            }
        }
        best_e.map(|(_, ei, s)| (2 * n_faces + ei, ub, s))
    };

    let jac_s = |k: usize, u: f64, v: f64| -> [P3; 2] {
        let h = TOL_REL_7;
        let (p0, _) = eval_surf(k, u, v);
        let (pu, _) = eval_surf(k, u + h, v);
        let (pv, _) = eval_surf(k, u, v + h);
        [scale(sub(pu, p0), 1.0 / h), scale(sub(pv, p0), 1.0 / h)]
    };

    let newton_4 = |k: usize,
                    m: usize,
                    x_init: [f64; 4],
                    fix: Option<(usize, f64)>,
                    plane: Option<(&[f64; 4], &[f64; 4])>|
     -> ([f64; 4], bool) {
        let mut x = x_init;
        for _ in 0..22 {
            let (pk, _) = eval_surf(k, x[0], x[1]);
            let (pm, _) = eval_surf(m, x[2], x[3]);
            let (r4, row4) = if let Some((idx, val)) = fix {
                let mut r = vec![0.0_f64; 4];
                r[idx] = 1.0;
                (x[idx] - val, r)
            } else if let Some((nt, xref)) = plane {
                let d: f64 = (0..4).map(|i| nt[i] * (x[i] - xref[i])).sum();
                (d, nt.to_vec())
            } else {
                return (x, false);
            };
            let rhs = [pk[0] - pm[0], pk[1] - pm[1], pk[2] - pm[2], r4];
            let fnrm: f64 = rhs.iter().map(|v| v * v).sum::<f64>().sqrt();
            if fnrm < TOL_REL_12 * sc {
                return (x, true);
            }
            let jk = jac_s(k, x[0], x[1]);
            let jm = jac_s(m, x[2], x[3]);
            let mut jmat = vec![vec![0.0_f64; 4]; 4];
            for r in 0..3 {
                jmat[r][0] = jk[0][r];
                jmat[r][1] = jk[1][r];
                jmat[r][2] = -jm[0][r];
                jmat[r][3] = -jm[1][r];
            }
            jmat[3] = row4;
            let mut bvec = rhs.to_vec();
            let Some(mut dx) = solve_linear_dense(&mut jmat, &mut bvec) else {
                return (x, false);
            };
            let st: f64 = dx.iter().map(|v| v * v).sum::<f64>().sqrt();
            if st > 0.06 {
                let s = 0.06 / st;
                for v in &mut dx {
                    *v *= s;
                }
            }
            for i in 0..4 {
                x[i] -= dx[i];
            }
        }
        let (pk, _) = eval_surf(k, x[0], x[1]);
        let (pm, _) = eval_surf(m, x[2], x[3]);
        (x, norm(sub(pk, pm)) < TOL_REL_9 * sc)
    };

    let surf_valid_uv = |k: usize, u: f64, v: f64| -> bool {
        if !(u >= -TOL_REL_3 && u <= 1.0 + TOL_REL_3 && v >= -TOL_REL_3 && v <= 1.0 + TOL_REL_3) {
            return false;
        }
        let uc = u.clamp(0.0, 1.0);
        let vc = v.clamp(0.0, 1.0);
        if k < 2 * n_faces {
            let fi = if k >= n_faces { k - n_faces } else { k };
            point_in_poly_uv([uc, vc], &charts[fi].poly2d)
        } else if k < 2 * n_faces + n_edges {
            let ed = &edges[k - 2 * n_faces];
            let t = t0 + uc * (t1 - t0);
            let q = add(
                poly.verts[ed.va],
                scale(sub(poly.verts[ed.vb], poly.verts[ed.va]), vc),
            );
            phi_face(t, ed.fi, q) * phi_face(t, ed.fj, q) <= TOL_REL_7 * sc * sc
        } else {
            let fi = fenv_faces[k - (2 * n_faces + n_edges)];
            fenv_endpoints(t0 + uc * (t1 - t0), fi).is_some()
        }
    };

    struct Seed4 {
        k: usize,
        m: usize,
        x: [f64; 4],
        p3: P3,
        used: bool,
    }
    let mut seeds: Vec<Seed4> = Vec::new();
    for k in 0..n_surfs {
        let (nu, nv) = if k < 2 * n_faces {
            (16usize, 16usize)
        } else {
            (24usize, 24usize)
        };
        let mut g: Vec<Vec<Option<(usize, f64, f64)>>> = vec![vec![None; nv + 1]; nu + 1];
        for (iu, row) in g.iter_mut().enumerate() {
            let u = (iu as f64) / (nu as f64);
            for (iv, slot) in row.iter_mut().enumerate() {
                let v = (iv as f64) / (nv as f64);
                if surf_valid_uv(k, u, v) {
                    let (pw, nw) = eval_surf(k, u, v);
                    *slot = blocker_of(pw, nw, 2.0e-4 * sc);
                }
            }
        }
        for iu in 0..=nu {
            for iv in 0..=nv {
                let b0 = g[iu][iv];
                for (du_i, dv_i) in [(1usize, 0usize), (0usize, 1usize)] {
                    let (iu2, iv2) = (iu + du_i, iv + dv_i);
                    if iu2 > nu || iv2 > nv {
                        continue;
                    }
                    let b1 = g[iu2][iv2];
                    let (m, ub, vb) = match (b0, b1) {
                        (None, Some(b)) | (Some(b), None) => b,
                        _ => continue,
                    };
                    let um = 0.5 * ((iu + iu2) as f64) / (nu as f64);
                    let vm = 0.5 * ((iv + iv2) as f64) / (nv as f64);
                    if !surf_valid_uv(k, um, vm) {
                        continue;
                    }
                    if m == k && (um - ub).abs() + (vm - vb).abs() < 0.08 {
                        continue;
                    }
                    let fix_idx = if dv_i == 1 { 0 } else { 1 };
                    let fix_val = if dv_i == 1 { um } else { vm };
                    let (x, ok) = newton_4(k, m, [um, vm, ub, vb], Some((fix_idx, fix_val)), None);
                    if ok && surf_valid_uv(k, x[0], x[1]) && surf_valid_uv(m, x[2], x[3]) {
                        if m == k && (x[0] - x[2]).abs() + (x[1] - x[3]).abs() < 0.05 {
                            continue;
                        }
                        let (p3, nk) = eval_surf(k, x[0], x[1]);
                        let (_, nm) = eval_surf(m, x[2], x[3]);
                        if norm(cross(nk, nm)) > 0.04 {
                            seeds.push(Seed4 {
                                k,
                                m,
                                x,
                                p3,
                                used: false,
                            });
                        }
                    }
                }
            }
        }
    }

    // Automatic self-intersection seeds along v = 0 and v = 1 of every edge surface E_e!
    for ei in 0..n_edges {
        let k = 2 * n_faces + ei;
        for vb_edge in [0.0_f64, 1.0_f64] {
            for iu in 1..32 {
                let u1 = (iu as f64) / 32.0;
                if !surf_valid_uv(k, u1, vb_edge) {
                    continue;
                }
                let p1 = eval_surf(k, u1, vb_edge).0;
                for ju in 1..32 {
                    let u2 = (ju as f64) / 32.0;
                    for jv in 1..32 {
                        let v2 = (jv as f64) / 32.0;
                        if (u1 - u2).abs() + (vb_edge - v2).abs() < 0.15 {
                            continue;
                        }
                        if !surf_valid_uv(k, u2, v2) {
                            continue;
                        }
                        let p2 = eval_surf(k, u2, v2).0;
                        if norm(sub(p1, p2)) < 0.12 * sc {
                            let (x, ok) =
                                newton_4(k, k, [u2, v2, u1, vb_edge], Some((3, vb_edge)), None);
                            if ok
                                && surf_valid_uv(k, x[0], x[1])
                                && surf_valid_uv(k, x[2], x[3])
                                && (x[0] - x[2]).hypot(x[1] - x[3]) > 0.05
                            {
                                let (p3, nk) = eval_surf(k, x[0], x[1]);
                                let (_, nm) = eval_surf(k, x[2], x[3]);
                                if norm(cross(nk, nm)) > 0.04 {
                                    seeds.push(Seed4 {
                                        k,
                                        m: k,
                                        x,
                                        p3,
                                        used: false,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut raw_3d: Vec<RawCurve3D> = Vec::new();
    let trace_4 = |k: usize, m: usize, x0: [f64; 4], sgn: f64| -> (Vec<[f64; 4]>, bool, bool) {
        let mut pts = vec![x0];
        let mut cur = x0;
        let mut prev: Option<[f64; 4]> = None;
        let ds = 0.008_f64;
        let mut hit_pinch = false;
        let mut dead = false;
        for step_i in 0..800 {
            let jk = jac_s(k, cur[0], cur[1]);
            let jm = jac_s(m, cur[2], cur[3]);
            let mut j3 = vec![vec![0.0_f64; 4]; 3];
            for r in 0..3 {
                j3[r][0] = jk[0][r];
                j3[r][1] = jk[1][r];
                j3[r][2] = -jm[0][r];
                j3[r][3] = -jm[1][r];
            }
            let Some(tv) = null_vec_1d(&j3, 4) else {
                dead = step_i < 2;
                break;
            };
            let mut tan = [tv[0], tv[1], tv[2], tv[3]];
            let flip = match prev {
                None => sgn < 0.0,
                Some(p) => (0..4).map(|i| tan[i] * p[i]).sum::<f64>() < 0.0,
            };
            if flip {
                for v in &mut tan {
                    *v = -*v;
                }
            }
            prev = Some(tan);
            let mut pred = [0.0_f64; 4];
            for i in 0..4 {
                pred[i] = cur[i] + ds * tan[i];
            }
            let (mut nxt, mut ok) = newton_4(k, m, pred, None, Some((&tan, &pred)));
            if !ok {
                let mut pred2 = [0.0_f64; 4];
                for i in 0..4 {
                    pred2[i] = cur[i] + 0.25 * ds * tan[i];
                }
                (nxt, ok) = newton_4(k, m, pred2, None, Some((&tan, &pred2)));
                if !ok {
                    dead = step_i == 0;
                    break;
                }
            }
            if step_i == 0
                && (!surf_valid_uv(k, nxt[0], nxt[1]) || !surf_valid_uv(m, nxt[2], nxt[3]))
            {
                dead = true;
                break;
            }
            if k == m && (nxt[0] - nxt[2]).hypot(nxt[1] - nxt[3]) < 0.012 {
                let um = 0.5 * (nxt[0] + nxt[2]);
                let vm = 0.5 * (nxt[1] + nxt[3]);
                pts.push([um, vm, um, vm]);
                hit_pinch = true;
                break;
            }
            let mut best_hit: Option<(f64, [f64; 4])> = None;
            for idx in 0..4usize {
                for bv in [0.0_f64, 1.0_f64] {
                    if step_i == 0 && (cur[idx] - bv).abs() < TOL_REL_5 {
                        continue;
                    }
                    if (cur[idx] - bv) * (nxt[idx] - bv) <= 0.0
                        && (nxt[idx] - cur[idx]).abs() > TOL_REL_12
                    {
                        let tf = (bv - cur[idx]) / (nxt[idx] - cur[idx]);
                        let mut g = [0.0_f64; 4];
                        for i in 0..4 {
                            g[i] = cur[i] + tf * (nxt[i] - cur[i]);
                        }
                        let (xb, okb) = newton_4(k, m, g, Some((idx, bv)), None);
                        if okb && best_hit.is_none_or(|(btf, _)| tf < btf) {
                            best_hit = Some((tf, xb));
                        }
                    }
                }
            }
            if let Some((_, xb)) = best_hit {
                pts.push(xb);
                break;
            }
            if !surf_valid_uv(k, nxt[0], nxt[1]) || !surf_valid_uv(m, nxt[2], nxt[3]) {
                break;
            }
            let (pk, nk) = eval_surf(k, nxt[0], nxt[1]);
            let (_, nm) = eval_surf(m, nxt[2], nxt[3]);
            if let Some(nrm) = unit(add(nk, nm)) {
                if let Some((mb, _, _)) = blocker_of(pk, nrm, 2.0e-4 * sc) {
                    if mb != k && mb != m {
                        pts.push(cur);
                        break;
                    }
                }
            }
            cur = nxt;
            pts.push(cur);
            if step_i > 20 {
                let p0s = eval_surf(k, x0[0], x0[1]).0;
                if norm(sub(pk, p0s)) < 0.7 * ds * sc {
                    break;
                }
            }
        }
        (pts, hit_pinch, dead)
    };

    for i in 0..seeds.len() {
        if seeds[i].used {
            continue;
        }
        let (k, m, x0) = (seeds[i].k, seeds[i].m, seeds[i].x);
        let (pf, hp_f, dead_f) = trace_4(k, m, x0, 1.0);
        let (pb, hp_b, dead_b) = trace_4(k, m, x0, -1.0);
        if (dead_f && dead_b && !(hp_f || hp_b)) || (pf.len() < 2 && pb.len() < 2) {
            continue;
        }
        let pts = if k == m && (hp_f || hp_b) {
            if hp_f && pf.len() >= 2 { pf } else { pb }
        } else {
            let mut out: Vec<[f64; 4]> = pb.into_iter().skip(1).rev().collect();
            out.extend(pf);
            out
        };
        if pts.len() < 2 {
            continue;
        }
        let p3s: Vec<P3> = pts.iter().map(|x| eval_surf(k, x[0], x[1]).0).collect();
        for s in &mut seeds {
            if !s.used
                && s.k == k
                && s.m == m
                && p3s.iter().any(|&p| norm(sub(p, s.p3)) < 0.04 * sc)
            {
                s.used = true;
            }
        }
        if !(k == m && (hp_f || hp_b)) && norm(sub(p3s[p3s.len() - 1], p3s[0])) < 0.015 * sc {
            continue;
        }
        let mid = pts[pts.len() / 2];
        let (_, nk) = eval_surf(k, mid[0], mid[1]);
        let (_, nm) = eval_surf(m, mid[2], mid[3]);
        if norm(cross(nk, nm)) < 0.04 {
            continue;
        }
        let uvk: Vec<[f64; 2]> = pts.iter().map(|x| [x[0], x[1]]).collect();
        let uvm: Vec<[f64; 2]> = pts.iter().map(|x| [x[2], x[3]]).collect();
        raw_3d.push(RawCurve3D {
            p3: p3s,
            copies: vec![(k, uvk), (m, uvm)],
            exact_seam: false,
        });
    }

    // Exact corner roots where phi_face(t, fi, V_c) == 0.
    let mut corner_u_roots: Vec<f64> = vec![0.0, 1.0];
    for (vi, &vc) in poly.verts.iter().enumerate() {
        for (fi, f) in poly.faces.iter().enumerate() {
            if !f.contains(&vi) {
                continue;
            }
            let ns = 200usize;
            let mut prev_u = 0.0_f64;
            let mut prev_v = phi_face(t0, fi, vc);
            for i in 1..=ns {
                let u = (i as f64) / (ns as f64);
                let v = phi_face(t0 + u * (t1 - t0), fi, vc);
                if prev_v * v <= 0.0 && (prev_v != 0.0 || v != 0.0) {
                    let (mut ua, mut ub, mut fa) = (prev_u, u, prev_v);
                    for _ in 0..44 {
                        let um = 0.5 * (ua + ub);
                        let fm = phi_face(t0 + um * (t1 - t0), fi, vc);
                        if fa * fm <= 0.0 {
                            ub = um;
                        } else {
                            ua = um;
                            fa = fm;
                        }
                    }
                    corner_u_roots.push(0.5 * (ua + ub));
                }
                prev_u = u;
                prev_v = v;
            }
        }
    }
    corner_u_roots.sort_by(|a, b| a.total_cmp(b));
    let mut u_breaks: Vec<f64> = Vec::new();
    for u in corner_u_roots {
        if u_breaks.last().is_none_or(|&lu| u - lu > TOL_REL_8) {
            u_breaks.push(u);
        }
    }

    // Analytic KF, FE, PINCH seams for F_env faces:
    for (gi, &fi) in fenv_faces.iter().enumerate() {
        let fk = 2 * n_faces + n_edges + gi;
        for (is_k1, tc, uf) in [(false, t0, 0.0_f64), (true, t1, 1.0_f64)] {
            if let Some((qa, qb, _, _, _, _)) = fenv_endpoints(tc, fi) {
                let kk = if is_k1 { n_faces + fi } else { fi };
                let nn = 16usize;
                let mut p3s = Vec::with_capacity(nn + 1);
                let mut uvf = Vec::with_capacity(nn + 1);
                let mut uvk = Vec::with_capacity(nn + 1);
                for i in 0..=nn {
                    let s = (i as f64) / (nn as f64);
                    let q = add(qa, scale(sub(qb, qa), s));
                    p3s.push(eval_surf(fk, uf, s).0);
                    uvf.push([uf, s]);
                    uvk.push(local_to_face_uv(fi, q));
                }
                raw_3d.push(RawCurve3D {
                    p3: p3s,
                    copies: vec![(fk, uvf), (kk, uvk)],
                    exact_seam: true,
                });
            }
        }
        let mut active_ivs: Vec<(f64, f64)> = Vec::new();
        for ia in 0..(u_breaks.len().saturating_sub(1)) {
            let (ua, ub) = (u_breaks[ia], u_breaks[ia + 1]);
            let um = 0.5 * (ua + ub);
            let tm = t0 + um * (t1 - t0);
            let Some((qam, qbm, _, _, _, _)) = fenv_endpoints(tm, fi) else {
                continue;
            };
            active_ivs.push((ua, ub));
            for (vf_val, qm) in [(0.0_f64, qam), (1.0_f64, qbm)] {
                let mut best_edge: Option<(f64, usize)> = None;
                for (ei, ed) in edges.iter().enumerate() {
                    if ed.fi != fi && ed.fj != fi {
                        continue;
                    }
                    let ev = sub(poly.verts[ed.vb], poly.verts[ed.va]);
                    let l2 = dot(ev, ev).max(TOL_ZERO_24);
                    let s = (dot(sub(qm, poly.verts[ed.va]), ev) / l2).clamp(0.0, 1.0);
                    let d = norm(sub(qm, add(poly.verts[ed.va], scale(ev, s))));
                    if best_edge.is_none_or(|(bd, _)| d < bd) {
                        best_edge = Some((d, ei));
                    }
                }
                let Some((bd, ei)) = best_edge else {
                    continue;
                };
                if bd > TOL_REL_5 * sc {
                    continue;
                }
                let ek = 2 * n_faces + ei;
                let ed = &edges[ei];
                let nn = ((ub - ua) * 96.0).ceil().max(4.0) as usize;
                let mut p3s = Vec::with_capacity(nn + 1);
                let mut uvf = Vec::with_capacity(nn + 1);
                let mut uve = Vec::with_capacity(nn + 1);
                for j in 0..=nn {
                    let u = ua + (ub - ua) * (j as f64) / (nn as f64);
                    let uc = if j == 0 {
                        ua + TOL_REL_11
                    } else if j == nn {
                        ub - TOL_REL_11
                    } else {
                        u
                    };
                    let ep = fenv_endpoints(t0 + uc * (t1 - t0), fi).or_else(|| {
                        let u_in = if j == 0 {
                            ua + TOL_REL_7 * (ub - ua)
                        } else {
                            ub - TOL_REL_7 * (ub - ua)
                        };
                        fenv_endpoints(t0 + u_in * (t1 - t0), fi)
                    });
                    let Some((qa, qb, _, _, _, _)) = ep else {
                        continue;
                    };
                    let q = if vf_val < 0.5 { qa } else { qb };
                    let ev = sub(poly.verts[ed.vb], poly.verts[ed.va]);
                    let s_frac = (dot(sub(q, poly.verts[ed.va]), ev)
                        / dot(ev, ev).max(TOL_ZERO_24))
                    .clamp(0.0, 1.0);
                    p3s.push(eval_surf(ek, u, s_frac).0);
                    uvf.push([u, vf_val]);
                    uve.push([u, s_frac]);
                }
                raw_3d.push(RawCurve3D {
                    p3: p3s,
                    copies: vec![(fk, uvf), (ek, uve)],
                    exact_seam: false,
                });
            }
        }
        if let (Some(&(ulo, _)), Some(&(_, uhi))) = (active_ivs.first(), active_ivs.last()) {
            for up in [ulo, uhi] {
                if up > TOL_REL_5 && up < 1.0 - TOL_REL_5 {
                    let p_pinch = eval_surf(fk, up, 0.5).0;
                    raw_3d.push(RawCurve3D {
                        p3: vec![p_pinch, p_pinch],
                        copies: vec![(fk, vec![[up, 0.0], [up, 1.0]])],
                        exact_seam: true,
                    });
                }
            }
        }
    }

    // Cap <-> Edge and Cap <-> Cap seams along all polyhedron edges at t0 and t1:
    for (is_k1, tc, ue) in [(false, t0, 0.0_f64), (true, t1, 1.0_f64)] {
        let sgn_cap = if !is_k1 { 1.0_f64 } else { -1.0_f64 };
        for (ei, ed) in edges.iter().enumerate() {
            let ek = 2 * n_faces + ei;
            let k1 = if is_k1 { n_faces + ed.fi } else { ed.fi };
            let k2 = if is_k1 { n_faces + ed.fj } else { ed.fj };
            let qa = poly.verts[ed.va];
            let qb = poly.verts[ed.vb];
            let mut cuts = vec![0.0_f64, 1.0_f64];
            for fi in [ed.fi, ed.fj] {
                let p0 = phi_face(tc, fi, qa);
                let p1 = phi_face(tc, fi, qb);
                if p0 * p1 < 0.0 {
                    cuts.push(-p0 / (p1 - p0));
                }
            }
            cuts.sort_by(|a, b| a.total_cmp(b));
            let mut ucuts: Vec<f64> = Vec::new();
            for c in cuts {
                if ucuts.last().is_none_or(|&lc| c - lc > TOL_REL_6) {
                    ucuts.push(c);
                }
            }
            for ia in 0..(ucuts.len().saturating_sub(1)) {
                let (sa, sb) = (ucuts[ia], ucuts[ia + 1]);
                let sm = 0.5 * (sa + sb);
                let qm = add(qa, scale(sub(qb, qa), sm));
                let v1 = phi_face(tc, ed.fi, qm);
                let v2 = phi_face(tc, ed.fj, qm);
                let a1 = sgn_cap * v1 <= TOL_REL_9 * sc;
                let a2 = sgn_cap * v2 <= TOL_REL_9 * sc;
                let e_alive = v1 * v2 <= TOL_REL_9 * sc * sc;
                let nn = 4usize;
                let mut p3s = Vec::with_capacity(nn + 1);
                let mut uv1 = Vec::with_capacity(nn + 1);
                let mut uv2 = Vec::with_capacity(nn + 1);
                let mut uve = Vec::with_capacity(nn + 1);
                for j in 0..=nn {
                    let s = sa + (sb - sa) * (j as f64) / (nn as f64);
                    let q = add(qa, scale(sub(qb, qa), s));
                    p3s.push(eval_surf(ek, ue, s).0);
                    uv1.push(local_to_face_uv(ed.fi, q));
                    uv2.push(local_to_face_uv(ed.fj, q));
                    uve.push([ue, s]);
                }
                if a1 && a2 {
                    raw_3d.push(RawCurve3D {
                        p3: p3s,
                        copies: vec![(k1, uv1), (k2, uv2)],
                        exact_seam: true,
                    });
                } else if e_alive && a1 && !a2 {
                    raw_3d.push(RawCurve3D {
                        p3: p3s,
                        copies: vec![(ek, uve), (k1, uv1)],
                        exact_seam: true,
                    });
                } else if e_alive && a2 && !a1 {
                    raw_3d.push(RawCurve3D {
                        p3: p3s,
                        copies: vec![(ek, uve), (k2, uv2)],
                        exact_seam: true,
                    });
                }
            }
        }
    }

    // Corner seams along all polyhedron vertices over each [u_a, u_b] in u_breaks:
    for (vi, &vc) in poly.verts.iter().enumerate() {
        let mut inc_edges: Vec<(usize, f64)> = Vec::new();
        for (ei, ed) in edges.iter().enumerate() {
            if ed.va == vi {
                inc_edges.push((ei, 0.0));
            } else if ed.vb == vi {
                inc_edges.push((ei, 1.0));
            }
        }
        for ia in 0..(u_breaks.len().saturating_sub(1)) {
            let (ua, ub) = (u_breaks[ia], u_breaks[ia + 1]);
            let tm = t0 + 0.5 * (ua + ub) * (t1 - t0);
            let mut active_e: Vec<(usize, f64)> = Vec::new();
            for &(ei, s_at_v) in &inc_edges {
                let ed = &edges[ei];
                let p1 = phi_face(tm, ed.fi, vc);
                let p2 = phi_face(tm, ed.fj, vc);
                if p1 * p2 <= 0.0 && (p1.abs() > TOL_REL_12 * sc || p2.abs() > TOL_REL_12 * sc) {
                    active_e.push((2 * n_faces + ei, s_at_v));
                }
            }
            if active_e.len() == 2 {
                let (e1, s1) = active_e[0];
                let (e2, s2) = active_e[1];
                let nn = ((ub - ua) * 96.0).ceil().max(4.0) as usize;
                let mut p3s = Vec::with_capacity(nn + 1);
                let mut uv1 = Vec::with_capacity(nn + 1);
                let mut uv2 = Vec::with_capacity(nn + 1);
                for j in 0..=nn {
                    let u = ua + (ub - ua) * (j as f64) / (nn as f64);
                    p3s.push(eval_surf(e1, u, s1).0);
                    uv1.push([u, s1]);
                    uv2.push([u, s2]);
                }
                raw_3d.push(RawCurve3D {
                    p3: p3s,
                    copies: vec![(e1, uv1), (e2, uv2)],
                    exact_seam: false,
                });
            }
        }
    }

    let periodic_u = vec![false; n_surfs];
    let periodic_v = vec![false; n_surfs];
    build_trimmed_authored_k(
        n_surfs,
        &periodic_u,
        &periodic_v,
        raw_3d,
        sc,
        5.0e-5 * sc,
        1.5e-3,
        TOL_REL_6,
        1.5e-3,
        |k, u, v| eval_surf(k, u, v).0,
        |k, u, v| eval_surf(k, u, v),
        |k, samples| {
            samples.iter().all(|&[u, v]| {
                if !surf_valid_uv(k, u, v) {
                    return false;
                }
                let (p, n) = eval_surf(k, u, v);
                blocker_of(p, n, 1.5e-4 * sc).is_none()
            })
        },
        "solid_sweep.poly_dual_rot",
    )
}

fn build_torus_dual_rot_smooth(
    center: P3,
    axis: P3,
    r_maj: f64,
    r_min: f64,
    ax_a_orig: P3,
    ax_a_dir: P3,
    rate_a: f64,
    ax_b_orig: P3,
    ax_b_dir: P3,
    rate_b: f64,
    t_min: f64,
    t_max: f64,
) -> Result<SolidSweepOutput, Cause> {
    if !(r_maj > r_min && r_min > 0.0 && t_max > t_min) {
        return Err(refuse(
            RefusalKind::ProfileCollapse,
            "invalid dual-rotation torus parameters",
        ));
    }
    let ax_t = unit(axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus axis"))?;
    let (ex_t, ey_t) =
        orthonormal_basis(ax_t).ok_or_else(|| refuse(RefusalKind::FrameSingular, "torus basis"))?;
    let (ex_t, ey_t) = if dot(cross(ex_t, ey_t), ax_t) < 0.0 {
        (ex_t, scale(ey_t, -1.0))
    } else {
        (ex_t, ey_t)
    };
    let ax_a_u = unit(ax_a_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis_a"))?;
    let ax_b_u = unit(ax_b_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "axis_b"))?;

    let eval_pt = |t: f64, th: f64, b_off: f64, beta_override: Option<f64>| -> (P3, P3, f64) {
        let (cols, p0) = dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let (v0, w) = dual_rot_v_loc(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t);
        let er = add(scale(ex_t, th.cos()), scale(ey_t, th.sin()));
        let p_c = add(center, scale(er, r_maj));
        let vc = add(v0, cross(w, p_c));
        let av = dot(vc, er);
        let bv = dot(vc, ax_t);
        let b0 = (-av).atan2(bv);
        let b = beta_override.unwrap_or(b0 + b_off);
        let n_loc = add(scale(er, b.cos()), scale(ax_t, b.sin()));
        let p_loc = add(p_c, scale(n_loc, r_min));
        (
            add(p0, mat3_mul_vec(&cols, p_loc)),
            mat3_mul_vec(&cols, n_loc),
            av.hypot(bv),
        )
    };

    // Guard: check folds == 0 and no far pose overlaps.
    let n_orb = 181usize;
    let mut orb_poses = Vec::with_capacity(n_orb);
    for i in 0..n_orb {
        let t = t_min + (t_max - t_min) * (i as f64) / ((n_orb - 1) as f64);
        orb_poses.push(dual_rot_pose(
            ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, t,
        ));
    }
    let sdf_at = |pw: P3| -> f64 {
        let mut md = f64::INFINITY;
        for (cols, p0) in &orb_poses {
            let q = mat3_t_mul_vec(cols, sub(pw, *p0));
            let d = sub(q, center);
            let rx = dot(d, ex_t);
            let ry = dot(d, ey_t);
            let rz = dot(d, ax_t);
            md = md.min((rx.hypot(ry) - r_maj).hypot(rz) - r_min);
        }
        md
    };
    let mut det0_sign = 0.0_f64;
    let mut det1_sign = 0.0_f64;
    let ht = TOL_REL_5 * (t_max - t_min);
    let hh = TOL_REL_5;
    for it in 0..=36 {
        let t = t_min + (t_max - t_min) * (it as f64) / 36.0;
        for ith in 0..36 {
            let th = std::f64::consts::TAU * (ith as f64) / 36.0;
            for (br_idx, b_off) in [(0, 0.0_f64), (1, std::f64::consts::PI)] {
                let (pw, nw, ab) = eval_pt(t, th, b_off, None);
                if ab < TOL_REL_4 * r_maj {
                    return Err(refuse(
                        RefusalKind::NotBuilt {
                            link: "M2-step4B".into(),
                        },
                        "torus dual_rot umbilic requires trimmed path",
                    ));
                }
                if it > 0 && it < 36 {
                    let pt_p = eval_pt(t + ht, th, b_off, None).0;
                    let pt_m = eval_pt(t - ht, th, b_off, None).0;
                    let ph_p = eval_pt(t, th + hh, b_off, None).0;
                    let ph_m = eval_pt(t, th - hh, b_off, None).0;
                    let det = dot(
                        cross(
                            scale(sub(pt_p, pt_m), 0.5 / ht),
                            scale(sub(ph_p, ph_m), 0.5 / hh),
                        ),
                        nw,
                    );
                    let s_ref = if br_idx == 0 {
                        &mut det0_sign
                    } else {
                        &mut det1_sign
                    };
                    if *s_ref == 0.0 {
                        *s_ref = det.signum();
                    } else if det * (*s_ref) <= 0.0 {
                        return Err(refuse(
                            RefusalKind::NotBuilt {
                                link: "M2-step4B".into(),
                            },
                            "torus dual_rot envelope folds require trimmed path",
                        ));
                    }
                    if sdf_at(add(pw, scale(nw, 2.0e-4 * r_min))) <= 0.0 {
                        return Err(refuse(
                            RefusalKind::NotBuilt {
                                link: "M2-step4B".into(),
                            },
                            "torus dual_rot overlap requires trimmed path",
                        ));
                    }
                }
            }
        }
    }

    let n_t = (((t_max - t_min) / 0.15).ceil() as usize).clamp(8, 32);
    let n_th = 48usize;
    let n_s = 12usize;
    let mut k = AuthoredK::default();
    let mut worst_eta = 0.0_f64;

    let mut v_br0 = vec![vec![0usize; n_th + 1]; n_t + 1];
    let mut v_br1 = vec![vec![0usize; n_th + 1]; n_t + 1];
    for it in 0..=n_t {
        let t = t_min + (t_max - t_min) * (it as f64) / (n_t as f64);
        for ith in 0..n_th {
            let th = std::f64::consts::TAU * (ith as f64) / (n_th as f64);
            v_br0[it][ith] = k.vertex(eval_pt(t, th, 0.0, None).0);
            v_br1[it][ith] = k.vertex(eval_pt(t, th, std::f64::consts::PI, None).0);
        }
        v_br0[it][n_th] = v_br0[it][0];
        v_br1[it][n_th] = v_br1[it][0];
    }

    let check_orient = |p00: P3, p10: P3, p01: P3, nw: P3| -> bool {
        dot(cross(sub(p10, p00), sub(p01, p00)), nw) > 0.0
    };
    let (p0m, n0m, _) = eval_pt(0.5 * (t_min + t_max), 0.5, 0.0, None);
    let br0_orient = check_orient(
        p0m,
        eval_pt(0.5 * (t_min + t_max) + ht, 0.5, 0.0, None).0,
        eval_pt(0.5 * (t_min + t_max), 0.5 + hh, 0.0, None).0,
        n0m,
    );
    let (p1m, n1m, _) = eval_pt(0.5 * (t_min + t_max), 0.5, std::f64::consts::PI, None);
    let br1_orient = check_orient(
        p1m,
        eval_pt(0.5 * (t_min + t_max) + ht, 0.5, std::f64::consts::PI, None).0,
        eval_pt(0.5 * (t_min + t_max), 0.5 + hh, std::f64::consts::PI, None).0,
        n1m,
    );

    for it in 0..n_t {
        let ta = t_min + (t_max - t_min) * (it as f64) / (n_t as f64);
        let tb = t_min + (t_max - t_min) * ((it + 1) as f64) / (n_t as f64);
        for ith in 0..n_th {
            let ha = std::f64::consts::TAU * (ith as f64) / (n_th as f64);
            let hb = std::f64::consts::TAU * ((ith + 1) as f64) / (n_th as f64);
            emit_cheb5_quad_face(
                &mut k,
                &[
                    v_br0[it][ith],
                    v_br0[it + 1][ith],
                    v_br0[it + 1][ith + 1],
                    v_br0[it][ith + 1],
                ],
                |u, v| eval_pt(ta + u * (tb - ta), ha + v * (hb - ha), 0.0, None).0,
                br0_orient,
                1,
                1,
                &mut worst_eta,
                "torus dual_rot br0",
            )?;
            emit_cheb5_quad_face(
                &mut k,
                &[
                    v_br1[it][ith],
                    v_br1[it + 1][ith],
                    v_br1[it + 1][ith + 1],
                    v_br1[it][ith + 1],
                ],
                |u, v| {
                    eval_pt(
                        ta + u * (tb - ta),
                        ha + v * (hb - ha),
                        std::f64::consts::PI,
                        None,
                    )
                    .0
                },
                br1_orient,
                1,
                1,
                &mut worst_eta,
                "torus dual_rot br1",
            )?;
        }
    }

    // End caps K(t_min) (`Phi <= 0`: b = b0 - pi*s) and K(t_max) (`Phi >= 0`: b = b0 + pi*s).
    for &(tc, sgn, start_grid, end_grid) in &[
        (t_min, -std::f64::consts::PI, &v_br0[0], &v_br1[0]),
        (t_max, std::f64::consts::PI, &v_br0[n_t], &v_br1[n_t]),
    ] {
        let eval_cap = |s: f64, th: f64| -> (P3, P3) {
            let (cols, p0) =
                dual_rot_pose(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, tc);
            let (v0, w) = dual_rot_v_loc(ax_a_orig, ax_a_u, rate_a, ax_b_orig, ax_b_u, rate_b, tc);
            let er = add(scale(ex_t, th.cos()), scale(ey_t, th.sin()));
            let p_c = add(center, scale(er, r_maj));
            let vc = add(v0, cross(w, p_c));
            let b0 = (-dot(vc, er)).atan2(dot(vc, ax_t));
            let b = b0 + sgn * s;
            let n_loc = add(scale(er, b.cos()), scale(ax_t, b.sin()));
            let p_loc = add(p_c, scale(n_loc, r_min));
            (
                add(p0, mat3_mul_vec(&cols, p_loc)),
                mat3_mul_vec(&cols, n_loc),
            )
        };
        let (cm_p, cm_n) = eval_cap(0.5, 0.5);
        let cap_orient = check_orient(cm_p, eval_cap(0.51, 0.5).0, eval_cap(0.5, 0.5 + hh).0, cm_n);
        let mut g_cap = vec![vec![0usize; n_th + 1]; n_s + 1];
        for i_s in 0..=n_s {
            if i_s == 0 {
                g_cap[0] = start_grid.clone();
            } else if i_s == n_s {
                g_cap[n_s] = end_grid.clone();
            } else {
                let s = (i_s as f64) / (n_s as f64);
                for ith in 0..n_th {
                    let th = std::f64::consts::TAU * (ith as f64) / (n_th as f64);
                    g_cap[i_s][ith] = k.vertex(eval_cap(s, th).0);
                }
                g_cap[i_s][n_th] = g_cap[i_s][0];
            }
        }
        for i_s in 0..n_s {
            let sa = (i_s as f64) / (n_s as f64);
            let sb = ((i_s + 1) as f64) / (n_s as f64);
            for ith in 0..n_th {
                let ha = std::f64::consts::TAU * (ith as f64) / (n_th as f64);
                let hb = std::f64::consts::TAU * ((ith + 1) as f64) / (n_th as f64);
                emit_cheb5_quad_face(
                    &mut k,
                    &[
                        g_cap[i_s][ith],
                        g_cap[i_s + 1][ith],
                        g_cap[i_s + 1][ith + 1],
                        g_cap[i_s][ith + 1],
                    ],
                    |u, v| eval_cap(sa + u * (sb - sa), ha + v * (hb - ha)).0,
                    cap_orient,
                    1,
                    1,
                    &mut worst_eta,
                    "torus dual_rot cap",
                )?;
            }
        }
    }

    let leaf = finalize_authored_k(k)?;
    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.torus_dual_rot",
        worst_eta,
        r_min,
    );
    Ok(SolidSweepOutput {
        leaves: vec![leaf],
        grade,
        residuals,
    })
}

struct FittedQuadPatch {
    v_idx: [usize; 4],
    ku: Vec<f64>,
    kv: Vec<f64>,
    pts: Vec<P3>,
    wts: Vec<f64>,
    luv: Vec<[f64; 2]>,
}

fn push_fitted_quad<F: Fn(f64, f64) -> P3>(
    patches: &mut Vec<FittedQuadPatch>,
    verts: &[usize; 4],
    eval_uv: F,
    orient_pos: bool,
    nu: usize,
    nv: usize,
    worst_eta: &mut f64,
) {
    let (ku, kv, pts, wts, eta) = fit_cheb5_multispan_surface(eval_uv, nu, nv);
    *worst_eta = (*worst_eta).max(eta);
    let (v_idx, luv) = if orient_pos {
        (*verts, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
    } else {
        (
            [verts[0], verts[3], verts[2], verts[1]],
            vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
        )
    };
    patches.push(FittedQuadPatch {
        v_idx,
        ku,
        kv,
        pts,
        wts,
        luv,
    });
}

#[allow(clippy::too_many_arguments)]
fn build_worm_wheel_c0(
    ex: P3,
    ey: P3,
    ez: P3,
    wy: f64,
    x_min: f64,
    x_max: f64,
    r_at_x0: f64,
    half_radial_height: f64,
    k_lead: f64,
    half_axial_width: f64,
    pressure_tan: f64,
    ratio_inv: f64,
    r_hi: f64,
    z_lo: f64,
    z_hi: f64,
) -> Result<(Vec<P3>, Vec<FittedQuadPatch>, f64), Cause> {
    let r_tip = r_at_x0 + half_radial_height;
    let r_root = (r_at_x0 - half_radial_height).max(TOL_REL_3);
    let rho_out = (r_hi + 0.25).min(wy - r_root - 0.10);
    if rho_out <= wy - r_tip + 0.2 {
        return Err(refuse(
            RefusalKind::FrameSingular,
            "worm-wheel blank radius outside mesh",
        ));
    }
    let z_lim = (z_lo.abs().max(z_hi.abs()) + 0.25).min(0.9 * r_tip);

    let rho_min_at = |z: f64| -> f64 { wy - (r_tip * r_tip - z * z).max(0.0).sqrt() };
    let blim_at = |rho: f64, z: f64| -> f64 {
        let dz = (r_tip * r_tip - z * z).max(0.0).sqrt();
        let b_tip = (((wy - dz) / rho).clamp(-1.0, 1.0)).acos();
        let b_xmax = ((x_max.min(-x_min)).abs() / rho).clamp(0.0, 1.0).asin();
        b_tip.min(b_xmax)
    };
    let a_fn = |rho: f64, z: f64, beta: f64, sgn: f64| -> f64 {
        let xw = rho * beta.sin();
        let yw = rho * beta.cos();
        let rloc = ((wy - yw).powi(2) + z * z).sqrt();
        let wm = half_axial_width - (rloc - r_at_x0) * pressure_tan;
        let th0 = std::f64::consts::PI - z.atan2(wy - yw);
        beta + (sgn * wm - k_lead * xw + th0) * ratio_inv
    };
    let da_dbeta = |rho: f64, z: f64, beta: f64, sgn: f64| -> f64 {
        let xw = rho * beta.sin();
        let yw = rho * beta.cos();
        let dy = wy - yw;
        let rloc2 = (dy * dy + z * z).max(TOL_ZERO_24);
        let rloc = rloc2.sqrt();
        1.0 + ratio_inv * (-sgn * pressure_tan * dy * xw / rloc - k_lead * yw + z * xw / rloc2)
    };
    let rho_knee_at = |z: f64, is_right: bool| -> f64 {
        let r_lo = rho_min_at(z) + TOL_REL_7 * wy;
        let r_hi_k = rho_out;
        let sgn = if is_right { 1.0 } else { -1.0 };
        let eval_d = |rho: f64| -> f64 {
            let b = if is_right {
                blim_at(rho, z)
            } else {
                -blim_at(rho, z)
            };
            da_dbeta(rho, z, b, sgn)
        };
        let fa = eval_d(r_lo);
        let fb = eval_d(r_hi_k);
        if fa * fb > 0.0 {
            return if (is_right && fa < 0.0) || (!is_right && fa > 0.0) {
                r_hi_k
            } else {
                0.5 * (r_lo + r_hi_k)
            };
        }
        let (mut a, mut b, mut f_a) = (r_lo, r_hi_k, fa);
        for _ in 0..44 {
            let m = 0.5 * (a + b);
            let fm = eval_d(m);
            if f_a * fm <= 0.0 {
                b = m;
            } else {
                a = m;
                f_a = fm;
            }
        }
        0.5 * (a + b)
    };
    let alpha_ext_at = |rho: f64, z: f64, is_right: bool| -> f64 {
        let blim = blim_at(rho, z);
        if blim < TOL_REL_12 {
            return a_fn(rho, z, 0.0, if is_right { 1.0 } else { -1.0 });
        }
        let sgn = if is_right { 1.0 } else { -1.0 };
        let rk = rho_knee_at(z, is_right);
        if rho <= rk + TOL_REL_10 {
            return a_fn(rho, z, sgn * blim, sgn);
        }
        let mut a = -blim;
        let mut b = blim;
        let fa = da_dbeta(rho, z, a, sgn);
        let fb = da_dbeta(rho, z, b, sgn);
        if fa * fb <= 0.0 {
            let mut f_a = fa;
            for _ in 0..44 {
                let m = 0.5 * (a + b);
                let fm = da_dbeta(rho, z, m, sgn);
                if f_a * fm <= 0.0 {
                    b = m;
                } else {
                    a = m;
                    f_a = fm;
                }
            }
            a_fn(rho, z, 0.5 * (a + b), sgn)
        } else {
            let va = a_fn(rho, z, a, sgn);
            let vb = a_fn(rho, z, b, sgn);
            if is_right { va.max(vb) } else { va.min(vb) }
        }
    };

    let cyl_pt = |rho: f64, alpha: f64, z: f64| -> P3 {
        let (sa, ca) = alpha.sin_cos();
        add(add(scale(ex, rho * sa), scale(ey, rho * ca)), scale(ez, z))
    };

    let rmin_bot = rho_min_at(-z_lim);
    let rmin_top = rho_min_at(z_lim);
    let rk_lb = rho_knee_at(-z_lim, false);
    let rk_rb = rho_knee_at(-z_lim, true);
    let rk_lt = rho_knee_at(z_lim, false);
    let rk_rt = rho_knee_at(z_lim, true);

    let v_pts = [
        cyl_pt(rmin_bot, alpha_ext_at(rmin_bot, -z_lim, false), -z_lim),
        cyl_pt(rmin_bot, alpha_ext_at(rmin_bot, -z_lim, true), -z_lim),
        cyl_pt(rk_lb, alpha_ext_at(rk_lb, -z_lim, false), -z_lim),
        cyl_pt(rk_rb, alpha_ext_at(rk_rb, -z_lim, true), -z_lim),
        cyl_pt(rho_out, alpha_ext_at(rho_out, -z_lim, false), -z_lim),
        cyl_pt(rho_out, alpha_ext_at(rho_out, -z_lim, true), -z_lim),
        cyl_pt(rmin_top, alpha_ext_at(rmin_top, z_lim, false), z_lim),
        cyl_pt(rmin_top, alpha_ext_at(rmin_top, z_lim, true), z_lim),
        cyl_pt(rk_lt, alpha_ext_at(rk_lt, z_lim, false), z_lim),
        cyl_pt(rk_rt, alpha_ext_at(rk_rt, z_lim, true), z_lim),
        cyl_pt(rho_out, alpha_ext_at(rho_out, z_lim, false), z_lim),
        cyl_pt(rho_out, alpha_ext_at(rho_out, z_lim, true), z_lim),
    ];

    let vs: Vec<usize> = (0..v_pts.len()).collect();
    let mut patches = Vec::with_capacity(10);
    let mut worst_eta = 0.0_f64;
    let check_orient = |f: &dyn Fn(f64, f64) -> P3, out_dir: P3| -> bool {
        let pu = sub(f(0.51, 0.5), f(0.49, 0.5));
        let pv = sub(f(0.5, 0.51), f(0.5, 0.49));
        dot(cross(pu, pv), out_dir) >= 0.0
    };

    let eval_floor = |u: f64, v: f64| -> P3 {
        let z = -z_lim + 2.0 * z_lim * v;
        let rm = rho_min_at(z);
        let a0 = alpha_ext_at(rm, z, false);
        let a1 = alpha_ext_at(rm, z, true);
        cyl_pt(rm, a0 + u * (a1 - a0), z)
    };
    let pos_fl = check_orient(&eval_floor, scale(ey, -1.0));
    push_fitted_quad(
        &mut patches,
        &[vs[0], vs[1], vs[7], vs[6]],
        eval_floor,
        pos_fl,
        4,
        6,
        &mut worst_eta,
    );

    let eval_outer = |u: f64, v: f64| -> P3 {
        let z = -z_lim + 2.0 * z_lim * v;
        let a0 = alpha_ext_at(rho_out, z, false);
        let a1 = alpha_ext_at(rho_out, z, true);
        cyl_pt(rho_out, a0 + u * (a1 - a0), z)
    };
    let pos_out = check_orient(&eval_outer, ey);
    push_fitted_quad(
        &mut patches,
        &[vs[4], vs[5], vs[11], vs[10]],
        eval_outer,
        pos_out,
        4,
        6,
        &mut worst_eta,
    );

    for (is_right, v_quad) in [
        (false, [vs[0], vs[2], vs[8], vs[6]]),
        (true, [vs[1], vs[3], vs[9], vs[7]]),
    ] {
        let eval_tip = |u: f64, v: f64| -> P3 {
            let z = -z_lim + 2.0 * z_lim * v;
            let rm = rho_min_at(z);
            let rk = rho_knee_at(z, is_right);
            let rho = rm + (rk - rm) * (u * u);
            let a = alpha_ext_at(rho, z, is_right);
            cyl_pt(rho, a, z)
        };
        let sgn_x = if is_right { 1.0 } else { -1.0 };
        let pos_t = check_orient(&eval_tip, scale(ex, sgn_x));
        push_fitted_quad(&mut patches, &v_quad, eval_tip, pos_t, 6, 6, &mut worst_eta);
    }

    for (is_right, v_quad) in [
        (false, [vs[2], vs[4], vs[10], vs[8]]),
        (true, [vs[3], vs[5], vs[11], vs[9]]),
    ] {
        let eval_inv = |u: f64, v: f64| -> P3 {
            let z = -z_lim + 2.0 * z_lim * v;
            let rk = rho_knee_at(z, is_right);
            let rho = rk + (rho_out - rk) * u;
            let a = alpha_ext_at(rho, z, is_right);
            cyl_pt(rho, a, z)
        };
        let sgn_x = if is_right { 1.0 } else { -1.0 };
        let pos_e = check_orient(&eval_inv, scale(ex, sgn_x));
        push_fitted_quad(&mut patches, &v_quad, eval_inv, pos_e, 6, 6, &mut worst_eta);
    }

    for (z, out_z, q1, q2) in [
        (
            -z_lim,
            scale(ez, -1.0),
            [vs[0], vs[2], vs[3], vs[1]],
            [vs[2], vs[4], vs[5], vs[3]],
        ),
        (
            z_lim,
            ez,
            [vs[6], vs[8], vs[9], vs[7]],
            [vs[8], vs[10], vs[11], vs[9]],
        ),
    ] {
        let rm = rho_min_at(z);
        let rkl = rho_knee_at(z, false);
        let rkr = rho_knee_at(z, true);
        let a_kl = alpha_ext_at(rkl, z, false);
        let a_kr = alpha_ext_at(rkr, z, true);
        let eval_cap1 = |u: f64, v: f64| -> P3 {
            let rho_l = rm + (rkl - rm) * (u * u);
            let rho_r = rm + (rkr - rm) * (u * u);
            let rho = rho_l + v * (rho_r - rho_l);
            let a_min = alpha_ext_at(rho_l, z, false);
            let a_max = alpha_ext_at(rho_r, z, true);
            cyl_pt(rho, a_min + v * (a_max - a_min), z)
        };
        let p1 = check_orient(&eval_cap1, out_z);
        push_fitted_quad(&mut patches, &q1, eval_cap1, p1, 6, 4, &mut worst_eta);

        let eval_cap2 = |u: f64, v: f64| -> P3 {
            let rho_l = rkl + (rho_out - rkl) * u;
            let rho_r = rkr + (rho_out - rkr) * u;
            let rho = rho_l + v * (rho_r - rho_l);
            let a_min = if u < TOL_REL_12 {
                a_kl
            } else {
                alpha_ext_at(rho_l, z, false)
            };
            let a_max = if u < TOL_REL_12 {
                a_kr
            } else {
                alpha_ext_at(rho_r, z, true)
            };
            cyl_pt(rho, a_min + v * (a_max - a_min), z)
        };
        let p2 = check_orient(&eval_cap2, out_z);
        push_fitted_quad(&mut patches, &q2, eval_cap2, p2, 6, 4, &mut worst_eta);
    }

    Ok((v_pts.to_vec(), patches, worst_eta))
}

#[allow(clippy::too_many_arguments)]
fn build_face_gear_c0(
    ex: P3,
    ey: P3,
    ez: P3,
    wy: f64,
    wz: f64,
    x_min: f64,
    x_max: f64,
    r_at_x0: f64,
    dr_dx: f64,
    half_radial_height: f64,
    k_lead: f64,
    half_axial_width: f64,
    pressure_tan: f64,
    ratio_inv: f64,
    r_lo: f64,
    r_hi: f64,
    z_hi: f64,
) -> Result<(Vec<P3>, Vec<FittedQuadPatch>, f64), Cause> {
    let rho_in = (r_lo - 0.5).max(1.0);
    let rho_out = r_hi + 0.5;
    let z_top = z_hi + 0.2;
    let wz_sgn = if wz >= 0.0 { 1.0 } else { -1.0 };

    let beta_range = |rho: f64| -> (f64, f64) {
        let blo = if x_min >= 0.0 {
            (x_min / rho).clamp(-0.999, 0.999).asin()
        } else {
            -(((-x_min) / rho).clamp(0.0, 0.999).asin())
        };
        let bhi = (x_max / rho).clamp(-0.999, 0.999).asin();
        (blo, bhi)
    };
    let z_floor_beta_star = |rho: f64| -> (f64, f64) {
        let (blo, bhi) = beta_range(rho);
        let rad2_at = |b: f64| -> f64 {
            let xw = rho * b.sin();
            let yw = rho * b.cos();
            let r_tip = r_at_x0 + dr_dx * xw + half_radial_height;
            r_tip * r_tip - (yw - wy).powi(2)
        };
        let n_scan = 96;
        let mut best_i = 0usize;
        let mut best_v = -1.0e30_f64;
        for i in 0..=n_scan {
            let b = blo + (bhi - blo) * (i as f64) / (n_scan as f64);
            let v = rad2_at(b);
            if v > best_v {
                best_v = v;
                best_i = i;
            }
        }
        let mut a = blo + (bhi - blo) * (best_i.saturating_sub(1) as f64) / (n_scan as f64);
        let mut b = blo + (bhi - blo) * ((best_i + 1).min(n_scan) as f64) / (n_scan as f64);
        let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
        let mut c1 = b - gr * (b - a);
        let mut d1 = a + gr * (b - a);
        let mut fc = rad2_at(c1);
        let mut fd = rad2_at(d1);
        for _ in 0..32 {
            if fc > fd {
                b = d1;
                d1 = c1;
                fd = fc;
                c1 = b - gr * (b - a);
                fc = rad2_at(c1);
            } else {
                a = c1;
                c1 = d1;
                fc = fd;
                d1 = a + gr * (b - a);
                fd = rad2_at(d1);
            }
        }
        let b_star = 0.5 * (a + b);
        let rad = rad2_at(b_star).max(0.0).sqrt();
        (wz - wz_sgn * rad, b_star)
    };

    let a_fn = |rho: f64, z: f64, beta: f64, sgn: f64| -> f64 {
        let xw = rho * beta.sin();
        let yw = rho * beta.cos();
        let r_nom = r_at_x0 + dr_dx * xw;
        let rloc = ((yw - wy).powi(2) + (z - wz).powi(2)).sqrt();
        let wm = half_axial_width - (rloc - r_nom) * pressure_tan;
        let th0 = (z - wz).atan2(yw - wy);
        beta + (sgn * wm - k_lead * xw + th0) * ratio_inv
    };

    let alpha_bounds = |rho: f64, z: f64| -> Result<(f64, f64), Cause> {
        let (zf, b_star) = z_floor_beta_star(rho);
        if z <= zf + TOL_REL_10 {
            let a0 = a_fn(rho, zf, b_star, -1.0);
            let a1 = a_fn(rho, zf, b_star, 1.0);
            return Ok((a0, a1));
        }
        let (blo, bhi) = beta_range(rho);
        let gap_at = |b: f64| -> f64 {
            let xw = rho * b.sin();
            let yw = rho * b.cos();
            let r_nom = r_at_x0 + dr_dx * xw;
            let rloc = ((yw - wy).powi(2) + (z - wz).powi(2)).sqrt();
            (rloc - r_nom).abs() - half_radial_height
        };
        // Find valid interval [b_a, b_b] containing b_star (or scan where gap <= 0)
        let n_scan = 256;
        let mut first_v = None;
        let mut last_v = None;
        for i in 0..=n_scan {
            let b = blo + (bhi - blo) * (i as f64) / (n_scan as f64);
            if gap_at(b) <= 0.0 {
                if first_v.is_none() {
                    first_v = Some(i);
                }
                last_v = Some(i);
            }
        }
        let refine_root = |mut a: f64, mut b: f64| -> f64 {
            let mut fa = gap_at(a);
            for _ in 0..36 {
                let m = 0.5 * (a + b);
                let fm = gap_at(m);
                if fa * fm <= 0.0 {
                    b = m;
                } else {
                    a = m;
                    fa = fm;
                }
            }
            0.5 * (a + b)
        };
        let (b_a, b_b) = if let (Some(i0), Some(i1)) = (first_v, last_v) {
            let b_a = if i0 == 0 {
                blo
            } else {
                let b0 = blo + (bhi - blo) * ((i0 - 1) as f64) / (n_scan as f64);
                let b1 = blo + (bhi - blo) * (i0 as f64) / (n_scan as f64);
                refine_root(b0, b1)
            };
            let b_b = if i1 == n_scan {
                bhi
            } else {
                let b0 = blo + (bhi - blo) * (i1 as f64) / (n_scan as f64);
                let b1 = blo + (bhi - blo) * ((i1 + 1) as f64) / (n_scan as f64);
                refine_root(b0, b1)
            };
            (b_a, b_b)
        } else if gap_at(b_star) <= 0.0 {
            let b_a = if gap_at(blo) <= 0.0 {
                blo
            } else {
                refine_root(blo, b_star)
            };
            let b_b = if gap_at(bhi) <= 0.0 {
                bhi
            } else {
                refine_root(b_star, bhi)
            };
            (b_a, b_b)
        } else {
            return Err(refuse(
                RefusalKind::FrameSingular,
                "face gear tooth outside thread span",
            ));
        };

        let opt_over = |sgn: f64, find_max: bool| -> f64 {
            let ns = 64;
            let mut best_i = 0;
            let mut best_v = if find_max { -1.0e30 } else { 1.0e30 };
            for i in 0..=ns {
                let b = b_a + (b_b - b_a) * (i as f64) / (ns as f64);
                let v = a_fn(rho, z, b, sgn);
                if (find_max && v > best_v) || (!find_max && v < best_v) {
                    best_v = v;
                    best_i = i;
                }
            }
            if best_i == 0 {
                return a_fn(rho, z, b_a, sgn);
            }
            if best_i == ns {
                return a_fn(rho, z, b_b, sgn);
            }
            let mut a = b_a + (b_b - b_a) * ((best_i - 1) as f64) / (ns as f64);
            let mut b = b_a + (b_b - b_a) * ((best_i + 1) as f64) / (ns as f64);
            let gr = 0.5 * (5.0_f64.sqrt() - 1.0);
            let mut c1 = b - gr * (b - a);
            let mut d1 = a + gr * (b - a);
            let mut fc = a_fn(rho, z, c1, sgn);
            let mut fd = a_fn(rho, z, d1, sgn);
            for _ in 0..32 {
                let take_left = if find_max { fc > fd } else { fc < fd };
                if take_left {
                    b = d1;
                    d1 = c1;
                    fd = fc;
                    c1 = b - gr * (b - a);
                    fc = a_fn(rho, z, c1, sgn);
                } else {
                    a = c1;
                    c1 = d1;
                    fc = fd;
                    d1 = a + gr * (b - a);
                    fd = a_fn(rho, z, d1, sgn);
                }
            }
            a_fn(rho, z, 0.5 * (a + b), sgn)
        };
        Ok((opt_over(-1.0, false), opt_over(1.0, true)))
    };

    let cyl_pt = |rho: f64, alpha: f64, z: f64| -> P3 {
        let (sa, ca) = alpha.sin_cos();
        add(add(scale(ex, rho * sa), scale(ey, rho * ca)), scale(ez, z))
    };
    let eval_vol = |u_r: f64, u_a: f64, u_v: f64| -> Result<P3, Cause> {
        let rho = rho_in + (rho_out - rho_in) * u_r;
        let zf = z_floor_beta_star(rho).0;
        let z = zf + (z_top - zf) * (u_v * u_v);
        let (a0, a1) = alpha_bounds(rho, z)?;
        Ok(cyl_pt(rho, a0 + u_a * (a1 - a0), z))
    };

    let corners = [
        eval_vol(0.0, 0.0, 0.0)?,
        eval_vol(1.0, 0.0, 0.0)?,
        eval_vol(1.0, 1.0, 0.0)?,
        eval_vol(0.0, 1.0, 0.0)?,
        eval_vol(0.0, 0.0, 1.0)?,
        eval_vol(1.0, 0.0, 1.0)?,
        eval_vol(1.0, 1.0, 1.0)?,
        eval_vol(0.0, 1.0, 1.0)?,
    ];
    let vs: Vec<usize> = (0..8).collect();
    let mut patches = Vec::with_capacity(6);
    let mut worst_eta = 0.0_f64;

    let check_orient = |f: &dyn Fn(f64, f64) -> P3, out_dir: P3| -> bool {
        let pu = sub(f(0.51, 0.5), f(0.49, 0.5));
        let pv = sub(f(0.5, 0.51), f(0.5, 0.49));
        dot(cross(pu, pv), out_dir) >= 0.0
    };

    let (a_m0, a_m1) = alpha_bounds(0.5 * (rho_in + rho_out), z_top)?;
    let a_mid = 0.5 * (a_m0 + a_m1);
    let e_rad = add(scale(ex, a_mid.sin()), scale(ey, a_mid.cos()));
    let e_az = add(scale(ex, a_mid.cos()), scale(ey, -a_mid.sin()));

    let f_floor = |u: f64, v: f64| -> P3 { eval_vol(u, v, 0.0).unwrap_or([0.0; 3]) };
    let o_fl = check_orient(&f_floor, scale(ez, -1.0));
    push_fitted_quad(
        &mut patches,
        &[vs[0], vs[1], vs[2], vs[3]],
        f_floor,
        o_fl,
        6,
        4,
        &mut worst_eta,
    );

    let f_top = |u: f64, v: f64| -> P3 { eval_vol(u, v, 1.0).unwrap_or([0.0; 3]) };
    let o_top = check_orient(&f_top, ez);
    push_fitted_quad(
        &mut patches,
        &[vs[4], vs[5], vs[6], vs[7]],
        f_top,
        o_top,
        6,
        4,
        &mut worst_eta,
    );

    let f_inner = |u: f64, v: f64| -> P3 { eval_vol(0.0, u, v).unwrap_or([0.0; 3]) };
    let o_in = check_orient(&f_inner, scale(e_rad, -1.0));
    push_fitted_quad(
        &mut patches,
        &[vs[0], vs[3], vs[7], vs[4]],
        f_inner,
        o_in,
        4,
        8,
        &mut worst_eta,
    );

    let f_outer = |u: f64, v: f64| -> P3 { eval_vol(1.0, u, v).unwrap_or([0.0; 3]) };
    let o_out = check_orient(&f_outer, e_rad);
    push_fitted_quad(
        &mut patches,
        &[vs[1], vs[2], vs[6], vs[5]],
        f_outer,
        o_out,
        4,
        8,
        &mut worst_eta,
    );

    let f_left = |u: f64, v: f64| -> P3 { eval_vol(u, 0.0, v).unwrap_or([0.0; 3]) };
    let o_l = check_orient(&f_left, scale(e_az, -1.0));
    push_fitted_quad(
        &mut patches,
        &[vs[0], vs[1], vs[5], vs[4]],
        f_left,
        o_l,
        8,
        10,
        &mut worst_eta,
    );

    let f_right = |u: f64, v: f64| -> P3 { eval_vol(u, 1.0, v).unwrap_or([0.0; 3]) };
    let o_r = check_orient(&f_right, e_az);
    push_fitted_quad(
        &mut patches,
        &[vs[3], vs[2], vs[6], vs[7]],
        f_right,
        o_r,
        8,
        10,
        &mut worst_eta,
    );

    Ok((corners.to_vec(), patches, worst_eta))
}

pub(crate) fn is_full_turn_worm_hob(sweep: &SolidSweepSpec) -> bool {
    if let SolidSweepSpec::Motion {
        tool: SweepToolSpec::WormThread { .. },
        motion:
            SweepMotionSpec::DualRotation {
                rate_a,
                rate_b,
                t_min,
                t_max,
                ..
            },
    } = sweep
    {
        if rate_a.abs() <= TOL_REL_12 || rate_b.abs() <= TOL_REL_12 {
            return false;
        }
        let ratio_n = (rate_a / rate_b).abs().round();
        let t_span = (t_max - t_min).abs() * rate_a.abs();
        return ratio_n >= 4.0
            && (ratio_n * rate_b.abs() - rate_a.abs()).abs() <= TOL_REL_6 * rate_a.abs()
            && t_span >= (ratio_n - 0.5) * std::f64::consts::TAU;
    }
    false
}

pub(crate) fn build_worm_hob_cutters_for_bounds(
    sweep: &SolidSweepSpec,
    r_lo: f64,
    r_hi: f64,
    z_lo: f64,
    z_hi: f64,
) -> Result<SolidSweepOutput, Cause> {
    let SolidSweepSpec::Motion {
        tool:
            SweepToolSpec::WormThread {
                axis_origin,
                axis_dir,
                ref_dir: _,
                x_min,
                x_max,
                r_at_x0,
                dr_dx,
                half_radial_height,
                lead,
                half_axial_width,
                pressure_tan,
            },
        motion:
            SweepMotionSpec::DualRotation {
                axis_a_origin,
                axis_a_dir,
                rate_a,
                axis_b_origin,
                axis_b_dir,
                rate_b,
                t_min: _,
                t_max: _,
            },
    } = sweep
    else {
        return Err(refuse(RefusalKind::FrameSingular, "not a worm hob sweep"));
    };
    let ex = unit(*axis_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "worm axis"))?;
    let ax_a_u =
        unit(*axis_a_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "worm dual rot a"))?;
    let ez =
        unit(*axis_b_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "worm dual rot b"))?;
    if dot(ex, ez).abs() > TOL_REL_6 || dot(ax_a_u, ex).abs() < 0.999 {
        return Err(refuse(
            RefusalKind::FrameSingular,
            "worm hob axes must be orthogonal",
        ));
    }
    let rel = sub(*axis_origin, *axis_b_origin);
    let _rel_a = sub(*axis_a_origin, *axis_origin);
    let ey_raw = sub(rel, scale(ez, dot(rel, ez)));
    let wy = norm(ey_raw);
    let ey = unit(ey_raw).ok_or_else(|| refuse(RefusalKind::FrameSingular, "worm offset"))?;
    let wz = dot(rel, ez);
    let ratio_n = (rate_a / rate_b).abs().round() as usize;
    let ratio_inv = -(*rate_b / *rate_a) * dot(cross(ex, ey), ez);
    let k_lead = std::f64::consts::TAU / *lead;

    let (verts0, patches0, worst_eta) = if wz.abs() <= TOL_REL_6 && dr_dx.abs() <= TOL_REL_6 {
        build_worm_wheel_c0(
            ex,
            ey,
            ez,
            wy,
            *x_min,
            *x_max,
            *r_at_x0,
            *half_radial_height,
            k_lead,
            *half_axial_width,
            *pressure_tan,
            ratio_inv,
            r_hi,
            z_lo,
            z_hi,
        )?
    } else {
        build_face_gear_c0(
            ex,
            ey,
            ez,
            wy,
            wz,
            *x_min,
            *x_max,
            *r_at_x0,
            *dr_dx,
            *half_radial_height,
            k_lead,
            *half_axial_width,
            *pressure_tan,
            ratio_inv,
            r_lo,
            r_hi,
            z_hi,
        )?
    };

    let mut leaves = Vec::with_capacity(ratio_n);
    for j in 0..ratio_n {
        let ang = std::f64::consts::TAU * (j as f64) / (ratio_n as f64);
        let mut kj = AuthoredK::default();
        let vs: Vec<usize> = verts0
            .iter()
            .map(|&p| kj.vertex(rotate_point(p, *axis_b_origin, ez, ang)))
            .collect();
        for patch in &patches0 {
            let v_loop = [
                vs[patch.v_idx[0]],
                vs[patch.v_idx[1]],
                vs[patch.v_idx[2]],
                vs[patch.v_idx[3]],
            ];
            let rot_pts: Vec<P3> = patch
                .pts
                .iter()
                .map(|&p| rotate_point(p, *axis_b_origin, ez, ang))
                .collect();
            let net = RationalNet::from_parts(
                5,
                5,
                patch.ku.clone(),
                patch.kv.clone(),
                rot_pts,
                patch.wts.clone(),
                patch.luv.clone(),
            )
            .ok_or_else(|| refuse(RefusalKind::Conditioning, "worm_hob_patch"))?;
            kj.face_with_net(&v_loop, &[EdgeGeom::Spline; 4], Some(net));
        }
        leaves.push(finalize_authored_k(kj)?);
    }

    let mut grade = ConstructionGrade::CERTIFIED;
    let mut residuals = Vec::new();
    record_fitted_grade(
        &mut grade,
        &mut residuals,
        "solid_sweep.worm_hob_cutter",
        worst_eta,
        *r_at_x0,
    );
    Ok(SolidSweepOutput {
        leaves,
        grade,
        residuals,
    })
}

pub(super) fn build_motion_sweep(
    tool: &SweepToolSpec,
    motion: &SweepMotionSpec,
) -> Result<SolidSweepOutput, Cause> {
    // Handle Step 3 curve canals, helical coils, and planar 2D swept polygons uniformly first.
    match (tool, motion) {
        (
            SweepToolSpec::Sphere { center, radius },
            SweepMotionSpec::AlongPlanarBezier {
                ctrl,
                up,
                orient_with_tangent: _,
            },
        ) => {
            if ctrl.len() != 4 {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "bezier canal requires 4 cubic control points",
                ));
            }
            let plane_n = unit(*up)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier canal plane normal"))?;
            let shift = sub(*center, ctrl[0]);
            let p_ctrl: [P3; 4] = [ctrl[0], ctrl[1], ctrl[2], ctrl[3]];
            // Verify curvature kappa * radius < 1 along curve.
            let mut max_kap_r = 0.0_f64;
            for q in 0..=100 {
                let u = (q as f64) / 100.0;
                let dp = d_cubic_bezier_3d(&p_ctrl, u);
                let ddp = dd_cubic_bezier_3d(&p_ctrl, u);
                let sp = norm(dp);
                if sp <= TOL_REL_12 {
                    return Err(refuse(RefusalKind::FrameSingular, "zero bezier speed"));
                }
                let kap = norm(cross(dp, ddp)) / (sp * sp * sp);
                max_kap_r = max_kap_r.max(kap * *radius);
            }
            if max_kap_r >= 1.0 - TOL_REL_6 {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "ball canal folds where curvature exceeds 1/radius",
                ));
            }
            return build_ball_curve_canal(
                |u| add(eval_cubic_bezier_3d(&p_ctrl, u), shift),
                |u| d_cubic_bezier_3d(&p_ctrl, u),
                plane_n,
                *radius,
                24,
                "solid_sweep.ball_bezier_canal",
            );
        }
        (
            SweepToolSpec::Sphere { center, radius },
            SweepMotionSpec::Trochoidal {
                origin,
                axis,
                turn_rad,
                delta,
            },
        ) => {
            let ax =
                unit(*axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "trochoid axis"))?;
            if dot(*delta, ax).abs() > TOL_REL_8 * norm(*delta).max(1.0) {
                return Err(refuse(
                    RefusalKind::NotBuilt {
                        link: "M2-general".into(),
                    },
                    "non-planar trochoid requires 3d Frenet bishop canal",
                ));
            }
            let r_arm = sub(*center, *origin);
            let c_at = |u: f64| -> P3 {
                add(
                    *origin,
                    add(rotate_dir(r_arm, ax, *turn_rad * u), scale(*delta, u)),
                )
            };
            let dc_at = |u: f64| -> P3 {
                let r_rot = rotate_dir(r_arm, ax, *turn_rad * u);
                add(scale(cross(ax, r_rot), *turn_rad), *delta)
            };
            return build_ball_curve_canal(
                c_at,
                dc_at,
                ax,
                *radius,
                ((turn_rad.abs() / std::f64::consts::FRAC_PI_6).ceil() as usize).max(20),
                "solid_sweep.ball_trochoidal_canal",
            );
        }
        (
            SweepToolSpec::HelicalCoil {
                origin,
                axis,
                start_vec,
                helix_radius,
                tube_radius,
                pitch,
                turn_rad,
                spherical_caps,
            },
            SweepMotionSpec::Translation { delta },
        ) => {
            return build_helical_coil_translation(
                *origin,
                *axis,
                *start_vec,
                *helix_radius,
                *tube_radius,
                *pitch,
                *turn_rad,
                *spherical_caps,
                *delta,
            );
        }
        (
            SweepToolSpec::Box {
                center,
                half_extents,
                x_dir,
                y_dir,
                z_dir,
            },
            SweepMotionSpec::DualRotation {
                axis_a_origin,
                axis_a_dir,
                rate_a,
                axis_b_origin,
                axis_b_dir,
                rate_b,
                t_min,
                t_max,
            },
        ) => {
            let ax_a = unit(*axis_a_dir)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "dual rot A"))?;
            let ax_b = unit(*axis_b_dir)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "dual rot B"))?;
            if norm(cross(ax_a, ax_b)) <= TOL_REL_8 {
                let ez = ax_a;
                let sgn_b = if dot(ax_a, ax_b) >= 0.0 { 1.0 } else { -1.0 };
                let (ex, ey) = orthonormal_basis(ez)
                    .ok_or_else(|| refuse(RefusalKind::FrameSingular, "dual rot basis"))?;
                let ux =
                    unit(*x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box x_dir"))?;
                let uy =
                    unit(*y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box y_dir"))?;
                let uz =
                    unit(*z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box z_dir"))?;
                let dirs = [ux, uy, uz];
                let z_idx = (0..3)
                    .find(|&i| norm(cross(dirs[i], ez)) <= TOL_REL_8)
                    .ok_or_else(|| {
                        refuse(
                            RefusalKind::NotBuilt {
                                link: "M2-general".into(),
                            },
                            "tilted box in planar dual rotation",
                        )
                    })?;
                let i1 = (z_idx + 1) % 3;
                let i2 = (z_idx + 2) % 3;
                let h1 = half_extents[i1];
                let h2 = half_extents[i2];
                let hz = half_extents[z_idx];
                let zc = dot(sub(*center, *axis_a_origin), ez);
                let to_2d = |p: P3| -> [f64; 2] {
                    let d = sub(p, *axis_a_origin);
                    [dot(d, ex), dot(d, ey)]
                };
                let c2 = to_2d(*center);
                let d1 = [dot(dirs[i1], ex), dot(dirs[i1], ey)];
                let d2 = [dot(dirs[i2], ex), dot(dirs[i2], ey)];
                let poly = [
                    [
                        c2[0] - h1 * d1[0] - h2 * d2[0],
                        c2[1] - h1 * d1[1] - h2 * d2[1],
                    ],
                    [
                        c2[0] + h1 * d1[0] - h2 * d2[0],
                        c2[1] + h1 * d1[1] - h2 * d2[1],
                    ],
                    [
                        c2[0] + h1 * d1[0] + h2 * d2[0],
                        c2[1] + h1 * d1[1] + h2 * d2[1],
                    ],
                    [
                        c2[0] - h1 * d1[0] + h2 * d2[0],
                        c2[1] - h1 * d1[1] + h2 * d2[1],
                    ],
                ];
                let cb_2d = to_2d(*axis_b_origin);
                return build_planar_2d_sweep_extrusion(
                    *axis_a_origin,
                    ex,
                    ey,
                    ez,
                    zc - hz,
                    zc + hz,
                    &poly,
                    Planar2dMotion::DualRot {
                        ca: [0.0, 0.0],
                        rate_a: *rate_a,
                        cb: cb_2d,
                        rate_b: sgn_b * *rate_b,
                        t_min: *t_min,
                        t_max: *t_max,
                    },
                );
            } else {
                let poly = poly_from_box(*center, *half_extents, *x_dir, *y_dir, *z_dir)?;
                return build_poly_dual_rot(
                    &poly,
                    *axis_a_origin,
                    *axis_a_dir,
                    *rate_a,
                    *axis_b_origin,
                    *axis_b_dir,
                    *rate_b,
                    *t_min,
                    *t_max,
                );
            }
        }
        (
            SweepToolSpec::PlanarPolygonPrism {
                origin,
                x_dir,
                y_dir,
                z_dir,
                polygon,
                z_min,
                z_max,
            },
            SweepMotionSpec::DualRotation {
                axis_a_origin,
                axis_a_dir,
                rate_a,
                axis_b_origin,
                axis_b_dir,
                rate_b,
                t_min,
                t_max,
            },
        ) => {
            let ax_a = unit(*axis_a_dir)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly dual rot A"))?;
            let ax_b = unit(*axis_b_dir)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly dual rot B"))?;
            let ex = unit(*x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly x"))?;
            let ey = unit(*y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly y"))?;
            let ez = unit(*z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly z"))?;
            if norm(cross(ax_a, ez)) > TOL_REL_8 || norm(cross(ax_b, ez)) > TOL_REL_8 {
                return Err(refuse(
                    RefusalKind::NotBuilt {
                        link: "M2-general".into(),
                    },
                    "non-parallel dual rotation of polygon prism",
                ));
            }
            let sgn_a = if dot(ax_a, ez) >= 0.0 { 1.0 } else { -1.0 };
            let sgn_b = if dot(ax_b, ez) >= 0.0 { 1.0 } else { -1.0 };
            let to_2d = |p: P3| -> [f64; 2] {
                let d = sub(p, *origin);
                [dot(d, ex), dot(d, ey)]
            };
            return build_planar_2d_sweep_extrusion(
                *origin,
                ex,
                ey,
                ez,
                *z_min,
                *z_max,
                polygon,
                Planar2dMotion::DualRot {
                    ca: to_2d(*axis_a_origin),
                    rate_a: sgn_a * *rate_a,
                    cb: to_2d(*axis_b_origin),
                    rate_b: sgn_b * *rate_b,
                    t_min: *t_min,
                    t_max: *t_max,
                },
            );
        }
        (
            SweepToolSpec::PlanarPolygonPrism {
                origin,
                x_dir,
                y_dir,
                z_dir,
                polygon,
                z_min,
                z_max,
            },
            SweepMotionSpec::RackRoll {
                axis_origin,
                axis_dir,
                slide_dir,
                pitch_radius,
                angle_min,
                angle_max,
            },
        ) => {
            let ax = unit(*axis_dir)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "rack roll axis"))?;
            let sd = unit(*slide_dir)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "rack slide dir"))?;
            let ex = unit(*x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "rack x"))?;
            let ey = unit(*y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "rack y"))?;
            let ez = unit(*z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "rack z"))?;
            if norm(cross(ax, ez)) > TOL_REL_8 || dot(sd, ez).abs() > TOL_REL_8 {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "rack roll requires slide perpendicular to rotation/extrusion axis",
                ));
            }
            let sgn_a = if dot(ax, ez) >= 0.0 { 1.0 } else { -1.0 };
            let rh_sgn = if dot(cross(ex, ey), ez) >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let ey_rh = scale(ey, rh_sgn);
            let poly_rh: Vec<[f64; 2]> =
                polygon.iter().map(|&[px, py]| [px, rh_sgn * py]).collect();
            let to_2d = |p: P3| -> [f64; 2] {
                let d = sub(p, *origin);
                [dot(d, ex), dot(d, ey_rh)]
            };
            let s2d = [dot(sd, ex), dot(sd, ey_rh)];
            return build_planar_2d_sweep_extrusion(
                *origin,
                ex,
                ey_rh,
                ez,
                *z_min,
                *z_max,
                &poly_rh,
                Planar2dMotion::RackRoll {
                    c_axis: to_2d(*axis_origin),
                    slide_u: [s2d[0] * sgn_a, s2d[1] * sgn_a],
                    pitch_r: *pitch_radius,
                    t_min: (*angle_min).min(*angle_max),
                    t_max: (*angle_min).max(*angle_max),
                },
            );
        }
        (
            SweepToolSpec::Revolved {
                origin,
                axis,
                profile,
            },
            SweepMotionSpec::AlongPlanarBezier {
                ctrl,
                up,
                orient_with_tangent,
            },
        ) => {
            let segs = parse_revolved_meridian(profile)?;
            if *orient_with_tangent {
                return build_bezier_carried_revolved(&segs, *origin, *axis, ctrl, *up);
            } else {
                return build_upright_bull_nose_bezier_sweep(&segs, *origin, *axis, ctrl, *up);
            }
        }
        (
            SweepToolSpec::Box {
                center,
                half_extents,
                x_dir,
                y_dir,
                z_dir,
            },
            SweepMotionSpec::AlongPlanarBezier {
                ctrl,
                up,
                orient_with_tangent: true,
            },
        ) => {
            let ex = unit(*x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box x"))?;
            let ey = unit(*y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box y"))?;
            let ez = unit(*z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "box z"))?;
            let up_u = unit(*up).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier up"))?;
            if norm(cross(ez, up_u)) > TOL_REL_8 {
                return Err(refuse(
                    RefusalKind::NotBuilt {
                        link: "M2-step4".into(),
                    },
                    "tilted box along planar bezier requires 3D polyhedral sweep",
                ));
            }
            let rect = [
                sub(
                    *center,
                    add(scale(ex, half_extents[0]), scale(ey, half_extents[1])),
                ),
                add(
                    sub(*center, scale(ey, half_extents[1])),
                    scale(ex, half_extents[0]),
                ),
                add(
                    *center,
                    add(scale(ex, half_extents[0]), scale(ey, half_extents[1])),
                ),
                sub(
                    add(*center, scale(ey, half_extents[1])),
                    scale(ex, half_extents[0]),
                ),
            ];
            let z_center = dot(sub(*center, ctrl[0]), up_u);
            let hz = half_extents[2] * dot(ez, up_u).abs();
            return build_bezier_planar_2d_sweep(&rect, z_center - hz, z_center + hz, ctrl, up_u);
        }
        (
            SweepToolSpec::PlanarPolygonPrism {
                origin,
                x_dir,
                y_dir,
                z_dir,
                polygon,
                z_min,
                z_max,
            },
            SweepMotionSpec::AlongPlanarBezier {
                ctrl,
                up,
                orient_with_tangent: true,
            },
        ) => {
            let ex = unit(*x_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly x"))?;
            let ey = unit(*y_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly y"))?;
            let ez = unit(*z_dir).ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly z"))?;
            let up_u = unit(*up).ok_or_else(|| refuse(RefusalKind::FrameSingular, "bezier up"))?;
            if norm(cross(ez, up_u)) > TOL_REL_8 {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "planar polygon bezier requires z_dir parallel to up",
                ));
            }
            let z_o = dot(sub(*origin, ctrl[0]), up_u);
            let sgn_z = dot(ez, up_u);
            let za = z_o + sgn_z * z_min;
            let zb = z_o + sgn_z * z_max;
            let pts: Vec<P3> = polygon
                .iter()
                .map(|&[px, py]| add(*origin, add(scale(ex, px), scale(ey, py))))
                .collect();
            return build_bezier_planar_2d_sweep(&pts, za.min(zb), za.max(zb), ctrl, up_u);
        }
        (
            SweepToolSpec::Box {
                center,
                half_extents,
                x_dir,
                y_dir,
                z_dir,
            },
            SweepMotionSpec::GrowingLeadHelical {
                origin,
                axis,
                lead_a,
                lead_b,
                turn_rad,
            },
        ) => {
            let axis_u =
                unit(*axis).ok_or_else(|| refuse(RefusalKind::FrameSingular, "var helix axis"))?;
            if let Some(out) = try_build_axial_box_var_helical(
                *center,
                *half_extents,
                *x_dir,
                *y_dir,
                *z_dir,
                *origin,
                axis_u,
                *lead_a,
                *lead_b,
                *turn_rad,
            )? {
                return Ok(out);
            }
            return Err(refuse(
                RefusalKind::NotBuilt {
                    link: "M2-step4".into(),
                },
                "non-axial growing lead helical box sweep",
            ));
        }
        (
            tool_any,
            SweepMotionSpec::HelicalThenTranslation {
                origin,
                axis,
                lead,
                turn_rad,
                withdraw_delta,
            },
        ) => {
            return build_helical_then_translation(
                tool_any,
                *origin,
                *axis,
                *lead,
                *turn_rad,
                *withdraw_delta,
            );
        }
        (
            SweepToolSpec::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            },
            SweepMotionSpec::DualRotation {
                axis_a_origin,
                axis_a_dir,
                rate_a,
                axis_b_origin,
                axis_b_dir,
                rate_b,
                t_min,
                t_max,
            },
        ) => {
            return build_torus_dual_rot_smooth(
                *center,
                *axis,
                *major_radius,
                *minor_radius,
                *axis_a_origin,
                *axis_a_dir,
                *rate_a,
                *axis_b_origin,
                *axis_b_dir,
                *rate_b,
                *t_min,
                *t_max,
            )
            .or_else(|_| {
                build_torus_dual_rot_trimmed(
                    *center,
                    *axis,
                    *major_radius,
                    *minor_radius,
                    *axis_a_origin,
                    *axis_a_dir,
                    *rate_a,
                    *axis_b_origin,
                    *axis_b_dir,
                    *rate_b,
                    *t_min,
                    *t_max,
                )
            });
        }
        (
            SweepToolSpec::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            },
            SweepMotionSpec::AlongPlanarBezier {
                ctrl,
                up,
                orient_with_tangent,
            },
        ) => {
            return build_torus_planar_bezier(
                *center,
                *axis,
                *major_radius,
                *minor_radius,
                ctrl,
                *up,
                *orient_with_tangent,
            );
        }
        (
            SweepToolSpec::Polyhedron { vertices, faces },
            SweepMotionSpec::DualRotation {
                axis_a_origin,
                axis_a_dir,
                rate_a,
                axis_b_origin,
                axis_b_dir,
                rate_b,
                t_min,
                t_max,
            },
        ) => {
            let poly = poly_from_raw(vertices.clone(), faces.clone())?;
            return build_poly_dual_rot(
                &poly,
                *axis_a_origin,
                *axis_a_dir,
                *rate_a,
                *axis_b_origin,
                *axis_b_dir,
                *rate_b,
                *t_min,
                *t_max,
            );
        }
        (
            SweepToolSpec::Sphere { .. }
            | SweepToolSpec::Ellipsoid { .. }
            | SweepToolSpec::Box { .. }
            | SweepToolSpec::RoundedBox { .. }
            | SweepToolSpec::Polyhedron { .. }
            | SweepToolSpec::Cylinder { .. }
            | SweepToolSpec::Cone { .. }
            | SweepToolSpec::Torus { .. }
            | SweepToolSpec::Revolved { .. }
            | SweepToolSpec::SplinePrism { .. }
            | SweepToolSpec::BallStem { .. }
            | SweepToolSpec::HelicalCoil { .. }
            | SweepToolSpec::WormThread { .. }
            | SweepToolSpec::PlanarPolygonPrism { .. },
            _,
        ) => {}
    }

    let step45_pending = || {
        refuse(
            RefusalKind::NotBuilt {
                link: "M2-step4-5".into(),
            },
            "general motion / conjugate gear sweep pending Steps 4-5",
        )
    };

    match (tool, motion) {
        (SweepToolSpec::Sphere { center, radius }, SweepMotionSpec::Translation { delta }) => {
            if !(*radius > 0.0 && radius.is_finite()) || norm(*delta) <= 0.0 {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid sphere translation sweep",
                ));
            }
            let leaf = build_capsule_authored(*center, add(*center, *delta), *radius)?;
            Ok(SolidSweepOutput {
                leaves: vec![leaf],
                grade: ConstructionGrade::CERTIFIED,
                residuals: Vec::new(),
            })
        }
        (
            SweepToolSpec::Sphere { center, radius },
            SweepMotionSpec::Rotation {
                origin,
                axis,
                angle_rad,
            },
        ) => {
            let axis_u = unit(*axis)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "sphere rotation axis"))?;
            build_sphere_rotation(*center, *radius, *origin, axis_u, *angle_rad)
        }
        (
            SweepToolSpec::Sphere { center, radius },
            SweepMotionSpec::Helical {
                origin,
                axis,
                lead,
                turn_rad,
            },
        ) => {
            let axis_u = unit(*axis)
                .ok_or_else(|| refuse(RefusalKind::FrameSingular, "sphere helical axis"))?;
            build_sphere_helical(*center, *radius, *origin, axis_u, *lead, *turn_rad)
        }
        (
            SweepToolSpec::Ellipsoid {
                center,
                radii,
                x_dir,
                y_dir,
                z_dir,
            },
            SweepMotionSpec::Translation { delta },
        ) => build_ellipsoid_translation(*center, *radii, *x_dir, *y_dir, *z_dir, *delta),
        (
            SweepToolSpec::Ellipsoid {
                center,
                radii,
                x_dir,
                y_dir,
                z_dir,
            },
            SweepMotionSpec::Rotation { .. } | SweepMotionSpec::Helical { .. },
        ) => {
            let r_scale = radii[0].max(radii[1]).max(radii[2]).max(f64::MIN_POSITIVE);
            let eq01 = (radii[0] - radii[1]).abs() <= TOL_REL_12 * r_scale;
            let eq12 = (radii[1] - radii[2]).abs() <= TOL_REL_12 * r_scale;
            let eq02 = (radii[0] - radii[2]).abs() <= TOL_REL_12 * r_scale;
            if eq01 && eq12 {
                build_motion_sweep(
                    &SweepToolSpec::Sphere {
                        center: *center,
                        radius: radii[0],
                    },
                    motion,
                )
            } else if let Some((sym_axis, rx, rz)) = if eq01 {
                Some((*z_dir, 0.5 * (radii[0] + radii[1]), radii[2]))
            } else if eq12 {
                Some((*x_dir, 0.5 * (radii[1] + radii[2]), radii[0]))
            } else if eq02 {
                Some((*y_dir, 0.5 * (radii[0] + radii[2]), radii[1]))
            } else {
                None
            } {
                let segs = [MeridianSeg::Ellipse {
                    cr: 0.0,
                    cz: 0.0,
                    rx,
                    rz,
                    a0: -std::f64::consts::FRAC_PI_2,
                    a1: std::f64::consts::FRAC_PI_2,
                }];
                match motion {
                    SweepMotionSpec::Rotation {
                        origin,
                        axis,
                        angle_rad,
                    } => build_revolved_rot_or_screw(
                        *center, sym_axis, &segs, *origin, *axis, 0.0, *angle_rad, false,
                    ),
                    SweepMotionSpec::Helical {
                        origin,
                        axis,
                        lead,
                        turn_rad,
                    } => build_revolved_rot_or_screw(
                        *center, sym_axis, &segs, *origin, *axis, *lead, *turn_rad, true,
                    ),
                    SweepMotionSpec::Translation { .. } => unreachable!(),
                    SweepMotionSpec::AlongPlanarBezier { .. }
                    | SweepMotionSpec::Trochoidal { .. }
                    | SweepMotionSpec::GrowingLeadHelical { .. }
                    | SweepMotionSpec::HelicalThenTranslation { .. }
                    | SweepMotionSpec::DualRotation { .. }
                    | SweepMotionSpec::RackRoll { .. } => Err(step45_pending()),
                }
            } else {
                Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "triaxial ellipsoid rotation/helix requires Milestone 2 general grazing",
                ))
            }
        }
        (
            SweepToolSpec::Box {
                center,
                half_extents,
                x_dir,
                y_dir,
                z_dir,
            },
            _,
        ) => {
            let poly = poly_from_box(*center, *half_extents, *x_dir, *y_dir, *z_dir)?;
            match motion {
                SweepMotionSpec::Translation { delta } => {
                    build_polyhedral_translation(&poly, *delta)
                }
                SweepMotionSpec::Rotation {
                    origin,
                    axis,
                    angle_rad,
                } => {
                    let axis_u = unit(*axis)
                        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "box rot axis"))?;
                    if let Some(out) = try_build_axial_box_rotation(
                        *center,
                        *half_extents,
                        *x_dir,
                        *y_dir,
                        *z_dir,
                        *origin,
                        axis_u,
                        *angle_rad,
                    )? {
                        Ok(out)
                    } else {
                        build_polyhedral_rot_or_screw(
                            &poly, *origin, axis_u, 0.0, *angle_rad, false,
                        )
                    }
                }
                SweepMotionSpec::Helical {
                    origin,
                    axis,
                    lead,
                    turn_rad,
                } => {
                    let axis_u = unit(*axis)
                        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "box helix axis"))?;
                    if let Some(out) = try_build_axial_box_helical(
                        *center,
                        *half_extents,
                        *x_dir,
                        *y_dir,
                        *z_dir,
                        *origin,
                        axis_u,
                        *lead,
                        *turn_rad,
                    )? {
                        Ok(out)
                    } else {
                        build_polyhedral_rot_or_screw(
                            &poly, *origin, axis_u, *lead, *turn_rad, true,
                        )
                    }
                }
                SweepMotionSpec::AlongPlanarBezier { .. }
                | SweepMotionSpec::Trochoidal { .. }
                | SweepMotionSpec::GrowingLeadHelical { .. }
                | SweepMotionSpec::HelicalThenTranslation { .. }
                | SweepMotionSpec::DualRotation { .. }
                | SweepMotionSpec::RackRoll { .. } => Err(step45_pending()),
            }
        }
        (
            SweepToolSpec::RoundedBox {
                center,
                half_extents,
                radius,
                x_dir,
                y_dir,
                z_dir,
            },
            SweepMotionSpec::Translation { delta },
        ) => build_rounded_box_translation(
            *center,
            *half_extents,
            *radius,
            *x_dir,
            *y_dir,
            *z_dir,
            *delta,
        ),
        (SweepToolSpec::RoundedBox { .. }, _) => Err(refuse(
            RefusalKind::ProfileCollapse,
            "rounded box rotation/helix not in Milestone 1",
        )),
        (SweepToolSpec::Polyhedron { vertices, faces }, _) => {
            let poly = poly_from_raw(vertices.clone(), faces.clone())?;
            match motion {
                SweepMotionSpec::Translation { delta } => {
                    build_polyhedral_translation(&poly, *delta)
                }
                SweepMotionSpec::Rotation {
                    origin,
                    axis,
                    angle_rad,
                } => {
                    let axis_u = unit(*axis)
                        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly rot axis"))?;
                    build_polyhedral_rot_or_screw(&poly, *origin, axis_u, 0.0, *angle_rad, false)
                }
                SweepMotionSpec::Helical {
                    origin,
                    axis,
                    lead,
                    turn_rad,
                } => {
                    let axis_u = unit(*axis)
                        .ok_or_else(|| refuse(RefusalKind::FrameSingular, "poly helix axis"))?;
                    build_polyhedral_rot_or_screw(&poly, *origin, axis_u, *lead, *turn_rad, true)
                }
                SweepMotionSpec::AlongPlanarBezier { .. }
                | SweepMotionSpec::Trochoidal { .. }
                | SweepMotionSpec::GrowingLeadHelical { .. }
                | SweepMotionSpec::HelicalThenTranslation { .. }
                | SweepMotionSpec::DualRotation { .. }
                | SweepMotionSpec::RackRoll { .. } => Err(step45_pending()),
            }
        }
        (
            SweepToolSpec::Cylinder {
                origin: c_orig,
                axis: c_ax,
                radius,
                height,
            },
            SweepMotionSpec::Translation { delta },
        ) => build_cylinder_translation(*c_orig, *c_ax, *radius, *height, *delta),
        (
            SweepToolSpec::Cylinder {
                origin: c_orig,
                axis: c_ax,
                radius,
                height,
            },
            SweepMotionSpec::Rotation {
                origin,
                axis,
                angle_rad,
            },
        ) => build_cylinder_rot_or_screw(
            *c_orig, *c_ax, *radius, *height, *origin, *axis, 0.0, *angle_rad, false,
        ),
        (
            SweepToolSpec::Cylinder {
                origin: c_orig,
                axis: c_ax,
                radius,
                height,
            },
            SweepMotionSpec::Helical {
                origin,
                axis,
                lead,
                turn_rad,
            },
        ) => build_cylinder_rot_or_screw(
            *c_orig, *c_ax, *radius, *height, *origin, *axis, *lead, *turn_rad, true,
        ),
        (
            SweepToolSpec::Cone {
                origin: c_orig,
                axis: c_ax,
                r0,
                r1,
                height,
            },
            _,
        ) => {
            if !(*r0 >= 0.0
                && *r1 >= 0.0
                && (*r0 > 0.0 || *r1 > 0.0)
                && height.is_finite()
                && *height != 0.0)
            {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid cone tool dimensions",
                ));
            }
            let mut edges = Vec::new();
            if *r0 > 0.0 {
                edges.push(LatheEdge::Line {
                    a: [0.0, 0.0],
                    b: [*r0, 0.0],
                });
            }
            edges.push(LatheEdge::Line {
                a: [*r0, 0.0],
                b: [*r1, *height],
            });
            if *r1 > 0.0 {
                edges.push(LatheEdge::Line {
                    a: [*r1, *height],
                    b: [0.0, *height],
                });
            }
            edges.push(LatheEdge::Line {
                a: [0.0, *height],
                b: [0.0, 0.0],
            });
            let segs = parse_revolved_meridian(&edges)?;
            match motion {
                SweepMotionSpec::Translation { delta } => {
                    build_revolved_translation(*c_orig, *c_ax, &segs, *delta)
                }
                SweepMotionSpec::Rotation {
                    origin,
                    axis,
                    angle_rad,
                } => build_revolved_rot_or_screw(
                    *c_orig, *c_ax, &segs, *origin, *axis, 0.0, *angle_rad, false,
                ),
                SweepMotionSpec::Helical {
                    origin,
                    axis,
                    lead,
                    turn_rad,
                } => build_revolved_rot_or_screw(
                    *c_orig, *c_ax, &segs, *origin, *axis, *lead, *turn_rad, true,
                ),
                SweepMotionSpec::AlongPlanarBezier { .. }
                | SweepMotionSpec::Trochoidal { .. }
                | SweepMotionSpec::GrowingLeadHelical { .. }
                | SweepMotionSpec::HelicalThenTranslation { .. }
                | SweepMotionSpec::DualRotation { .. }
                | SweepMotionSpec::RackRoll { .. } => Err(step45_pending()),
            }
        }
        (
            SweepToolSpec::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            },
            SweepMotionSpec::Translation { delta },
        ) => build_torus_translation(*center, *axis, *major_radius, *minor_radius, *delta),
        (
            SweepToolSpec::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            },
            SweepMotionSpec::Rotation {
                origin,
                axis: m_ax,
                angle_rad,
            },
        ) => {
            let segs = vec![MeridianSeg::Arc {
                cr: *major_radius,
                cz: 0.0,
                radius: *minor_radius,
                a0: 0.0,
                a1: std::f64::consts::TAU,
            }];
            build_revolved_rot_or_screw(
                *center, *axis, &segs, *origin, *m_ax, 0.0, *angle_rad, false,
            )
        }
        (
            SweepToolSpec::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            },
            SweepMotionSpec::Helical {
                origin,
                axis: m_ax,
                lead,
                turn_rad,
            },
        ) => {
            let segs = vec![MeridianSeg::Arc {
                cr: *major_radius,
                cz: 0.0,
                radius: *minor_radius,
                a0: 0.0,
                a1: std::f64::consts::TAU,
            }];
            build_revolved_rot_or_screw(
                *center, *axis, &segs, *origin, *m_ax, *lead, *turn_rad, true,
            )
        }
        (SweepToolSpec::HelicalCoil { .. }, _)
        | (SweepToolSpec::WormThread { .. }, _)
        | (SweepToolSpec::PlanarPolygonPrism { .. }, _)
        | (_, SweepMotionSpec::AlongPlanarBezier { .. })
        | (_, SweepMotionSpec::Trochoidal { .. })
        | (_, SweepMotionSpec::GrowingLeadHelical { .. })
        | (_, SweepMotionSpec::HelicalThenTranslation { .. })
        | (_, SweepMotionSpec::DualRotation { .. })
        | (_, SweepMotionSpec::RackRoll { .. }) => Err(refuse(
            RefusalKind::NotBuilt {
                link: "M2-step4-5".into(),
            },
            "general motion / conjugate gear sweep pending Steps 4-5",
        )),
        (
            SweepToolSpec::Revolved {
                origin: r_orig,
                axis: r_ax,
                profile,
            },
            _,
        ) => {
            let segs = parse_revolved_meridian(profile)?;
            match motion {
                SweepMotionSpec::Translation { delta } => {
                    build_revolved_translation(*r_orig, *r_ax, &segs, *delta)
                }
                SweepMotionSpec::Rotation {
                    origin,
                    axis,
                    angle_rad,
                } => build_revolved_rot_or_screw(
                    *r_orig, *r_ax, &segs, *origin, *axis, 0.0, *angle_rad, false,
                ),
                SweepMotionSpec::Helical {
                    origin,
                    axis,
                    lead,
                    turn_rad,
                } => build_revolved_rot_or_screw(
                    *r_orig, *r_ax, &segs, *origin, *axis, *lead, *turn_rad, true,
                ),
                SweepMotionSpec::AlongPlanarBezier { .. }
                | SweepMotionSpec::Trochoidal { .. }
                | SweepMotionSpec::GrowingLeadHelical { .. }
                | SweepMotionSpec::HelicalThenTranslation { .. }
                | SweepMotionSpec::DualRotation { .. }
                | SweepMotionSpec::RackRoll { .. } => Err(step45_pending()),
            }
        }
        (
            SweepToolSpec::SplinePrism {
                spline,
                origin: sp_o,
                x_dir,
                y_dir,
                z_dir,
                y_min,
                y_max,
            },
            _,
        ) => build_spline_prism_sweep(
            spline, *sp_o, *x_dir, *y_dir, *z_dir, *y_min, *y_max, motion,
        ),
        (
            SweepToolSpec::BallStem {
                ball_center,
                ball_radius,
                stem_axis,
                stem_radius,
                stem_length,
            },
            _,
        ) => {
            if !(*ball_radius > 0.0
                && *stem_radius > 0.0
                && *stem_length > 0.0
                && ball_radius.is_finite()
                && stem_radius.is_finite()
                && stem_length.is_finite())
            {
                return Err(refuse(
                    RefusalKind::ProfileCollapse,
                    "invalid ball_stem dimensions",
                ));
            }
            if *stem_radius <= *ball_radius
                && *stem_length
                    <= (*ball_radius * *ball_radius - *stem_radius * *stem_radius).sqrt()
            {
                return build_motion_sweep(
                    &SweepToolSpec::Sphere {
                        center: *ball_center,
                        radius: *ball_radius,
                    },
                    motion,
                );
            }
            let ball_stem_segs = || -> Vec<MeridianSeg> {
                if *stem_radius <= *ball_radius {
                    let z_int = (*ball_radius * *ball_radius - *stem_radius * *stem_radius).sqrt();
                    let a_int = (z_int / *ball_radius).clamp(-1.0, 1.0).asin();
                    vec![
                        MeridianSeg::Arc {
                            cr: 0.0,
                            cz: 0.0,
                            radius: *ball_radius,
                            a0: -std::f64::consts::FRAC_PI_2,
                            a1: a_int,
                        },
                        MeridianSeg::Line {
                            r0: *stem_radius,
                            z0: z_int,
                            r1: *stem_radius,
                            z1: *stem_length,
                        },
                        MeridianSeg::Line {
                            r0: *stem_radius,
                            z0: *stem_length,
                            r1: 0.0,
                            z1: *stem_length,
                        },
                    ]
                } else {
                    vec![
                        MeridianSeg::Arc {
                            cr: 0.0,
                            cz: 0.0,
                            radius: *ball_radius,
                            a0: -std::f64::consts::FRAC_PI_2,
                            a1: 0.0,
                        },
                        MeridianSeg::Line {
                            r0: *ball_radius,
                            z0: 0.0,
                            r1: *stem_radius,
                            z1: 0.0,
                        },
                        MeridianSeg::Line {
                            r0: *stem_radius,
                            z0: 0.0,
                            r1: *stem_radius,
                            z1: *stem_length,
                        },
                        MeridianSeg::Line {
                            r0: *stem_radius,
                            z0: *stem_length,
                            r1: 0.0,
                            z1: *stem_length,
                        },
                    ]
                }
            };
            match motion {
                SweepMotionSpec::Rotation {
                    origin,
                    axis,
                    angle_rad,
                } => build_revolved_rot_or_screw(
                    *ball_center,
                    *stem_axis,
                    &ball_stem_segs(),
                    *origin,
                    *axis,
                    0.0,
                    *angle_rad,
                    false,
                ),
                SweepMotionSpec::Helical {
                    origin,
                    axis,
                    lead,
                    turn_rad,
                } => build_revolved_rot_or_screw(
                    *ball_center,
                    *stem_axis,
                    &ball_stem_segs(),
                    *origin,
                    *axis,
                    *lead,
                    *turn_rad,
                    true,
                ),
                SweepMotionSpec::Translation { .. } => {
                    let ball_out = build_motion_sweep(
                        &SweepToolSpec::Sphere {
                            center: *ball_center,
                            radius: *ball_radius,
                        },
                        motion,
                    )?;
                    let stem_out = build_motion_sweep(
                        &SweepToolSpec::Cylinder {
                            origin: *ball_center,
                            axis: *stem_axis,
                            radius: *stem_radius,
                            height: *stem_length,
                        },
                        motion,
                    )?;
                    let mut leaves = ball_out.leaves;
                    leaves.extend(stem_out.leaves);
                    let mut grade = ball_out.grade;
                    grade.join_grade(&stem_out.grade);
                    let mut residuals = ball_out.residuals;
                    residuals.extend(stem_out.residuals);
                    Ok(SolidSweepOutput {
                        leaves,
                        grade,
                        residuals,
                    })
                }
                SweepMotionSpec::AlongPlanarBezier { .. }
                | SweepMotionSpec::Trochoidal { .. }
                | SweepMotionSpec::GrowingLeadHelical { .. }
                | SweepMotionSpec::HelicalThenTranslation { .. }
                | SweepMotionSpec::DualRotation { .. }
                | SweepMotionSpec::RackRoll { .. } => Err(step45_pending()),
            }
        }
    }
}

/// Public realization entry for [`SolidSweepSpec`].
pub(crate) fn build_solid_sweep_with_grade(
    sweep: &SolidSweepSpec,
) -> Result<SolidSweepOutput, Cause> {
    match sweep {
        SolidSweepSpec::Motion { tool, motion } => build_motion_sweep(tool, motion),
        SolidSweepSpec::Cnc3Axis { cutter, moves } => {
            super::cnc_sweep::build_cnc_3axis_with_grade(cutter, moves)
        }
        SolidSweepSpec::Cnc5Axis { passes } => super::cnc_sweep::build_cnc_5axis_with_grade(passes),
    }
}
