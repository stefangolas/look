#![deny(clippy::unwrap_used)]

//! Rolling-ball fillets along closed edges between curved analytic faces.
//!
//! The ball of radius `r` touching both supports has its centre on both
//! offset surfaces at signed distance `d` (`-r` inside the material for a
//! convex edge, `+r` outside for a concave one). Every supported carrier
//! (plane, cylinder, sphere, cone, torus) has an exact signed distance field
//! whose offset is again analytic, so one Newton state per station solves
//!
//! ```text
//! f_a(c) = d,   f_b(c) = d,   t . (c - v) = 0
//! ```
//!
//! for the centre `c` in the normal plane of the edge station `v`, and the
//! two spring points follow from the same state, `s_i = c - d grad f_i(c)`.
//! Centre, springs and station identity are authored together; the spring
//! curves are never retraced separately.
//!
//! The blend surface is the canal of constant radius around the centre
//! polyline. Each station's cross-section is the exact rational quadratic
//! arc from `s_a` to `s_b`; the arcs are interpolated along the spine in
//! homogeneous coordinates by a cubic B-spline, so every station isoline is
//! exact and the between-station deviation is measured against independently
//! solved midpoint stations and recorded as the blend's grade.
//!
//! Regularity: for a constant-radius canal over a spine of curvature `k` with
//! principal normal `N`, `|X_s x X_theta| = r |1 - r k (N . e(theta))|`, so
//! the blend is regular over its sector iff `r k (N . e) < 1` on every arc
//! direction `e` the sector uses. A station failing the sector criterion
//! refuses the whole rewrite.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use truck_base::tolerance::ToleranceCtx;
use truck_epistemics::realize::Cause;
use truck_epistemics::P2Grade;

use super::blend_rewrite::{blend_refusal, blend_tol_ctx, BlendKind};
use super::contact_witness::{
    ContactRestriction, ContactWitness, Sidedness, TangentRelation, WitnessProvenance,
};
use super::nary::RationalNet;
use super::result_table::{
    add, cross, dot, hash_authored_face, norm, normalize, scale, sub, EdgeConvexity, EdgeHandle,
    FaceCarrier, FacePatchSpec, ResultTable,
};

/// Number of chords per blend cross-section arc in the face loops.
const ARC_CHORDS: usize = 8;
/// Largest number of stations one blend patch interpolates.
const STATIONS_PER_PATCH: usize = 12;
/// Smallest admitted value of the sector regularity factor `1 - r k (N.e)`.
const REGULARITY_FLOOR: f64 = 1.0e-3;
/// Spine sections the canal net interpolates per edge segment: the two
/// segment ends plus `SUBSTATIONS - 1` solved interior sections.
const SUBSTATIONS: usize = 3;
/// Most spine sections one blend patch interpolates (keeps each patch's
/// knot count within what the face quadrature resolves).
const SECTIONS_PER_PATCH: usize = 36;
/// Finest interior refinement tried before the measured deviation is
/// recorded as it stands.
const MAX_SUBSTATIONS: usize = 24;
/// Canal deviation the refinement aims for, relative to the model scale.
const CANAL_TARGET: f64 = 1.0e-7;

/// One patch of a rational support: its net, the sign that turns
/// `S_u x S_v` outward, and a coarse sample grid that seeds inversion.
#[derive(Clone, Debug)]
pub(crate) struct NetPatch {
    net: RationalNet,
    sign: f64,
    samples: Vec<([f64; 2], [f64; 3])>,
}

/// Samples per chart direction when seeding closest-point inversion.
const NET_SEED_GRID: usize = 12;

impl NetPatch {
    fn new(net: &RationalNet) -> Option<Self> {
        let area = signed_area(net.loop_uv());
        if area == 0.0 || !area.is_finite() {
            return None;
        }
        let mut samples = Vec::with_capacity((NET_SEED_GRID + 1) * (NET_SEED_GRID + 1));
        for i in 0..=NET_SEED_GRID {
            for j in 0..=NET_SEED_GRID {
                let uv = [
                    i as f64 / NET_SEED_GRID as f64,
                    j as f64 / NET_SEED_GRID as f64,
                ];
                samples.push((uv, net.eval_uv(uv)?));
            }
        }
        Some(Self {
            net: net.clone(),
            sign: area.signum(),
            samples,
        })
    }

    /// Closest point of `x` on this patch's chart: `(distance, foot, outward
    /// unit normal at the foot)`.
    fn closest(&self, x: [f64; 3]) -> Option<(f64, [f64; 3], [f64; 3])> {
        let seed = self
            .samples
            .iter()
            .min_by(|a, b| norm(sub(a.1, x)).total_cmp(&norm(sub(b.1, x))))?
            .0;
        let mut uv = seed;
        for _ in 0..60 {
            let (s, su, sv) = self.net.eval_jet_uv(uv)?;
            let r = sub(x, s);
            let (a11, a12, a22) = (dot(su, su), dot(su, sv), dot(sv, sv));
            let (b1, b2) = (dot(su, r), dot(sv, r));
            let det = a11 * a22 - a12 * a12;
            if !(det.abs() > 1.0e-300) {
                return None;
            }
            let du = (a22 * b1 - a12 * b2) / det;
            let dv = (a11 * b2 - a12 * b1) / det;
            let next = [(uv[0] + du).clamp(0.0, 1.0), (uv[1] + dv).clamp(0.0, 1.0)];
            let moved = (next[0] - uv[0]).abs().max((next[1] - uv[1]).abs());
            uv = next;
            if moved < 1.0e-15 {
                break;
            }
        }
        let (s, su, sv) = self.net.eval_jet_uv(uv)?;
        let n = scale(normalize(cross(su, sv))?, self.sign);
        Some((norm(sub(x, s)), s, n))
    }
}

/// Exact signed distance field of a support, positive on the face's outward
/// side: closed form for analytic carriers, closest-point inversion over the
/// patch nets for a rational support.
#[derive(Clone, Debug)]
pub(crate) enum Field {
    /// A rational support group, one entry per patch.
    Nets(Vec<NetPatch>),
    Plane {
        origin: [f64; 3],
        normal: [f64; 3],
    },
    Cylinder {
        origin: [f64; 3],
        axis: [f64; 3],
        radius: f64,
        sign: f64,
    },
    Sphere {
        center: [f64; 3],
        radius: f64,
        sign: f64,
    },
    Cone {
        apex: [f64; 3],
        /// Unit axis pointing into the nappe the face lies on.
        axis: [f64; 3],
        half_angle: f64,
        sign: f64,
    },
    Torus {
        center: [f64; 3],
        axis: [f64; 3],
        major: f64,
        minor: f64,
        sign: f64,
    },
}

impl Field {
    /// The field of `carrier`, oriented so its gradient at `probe` agrees
    /// with the carrier's outward normal there.
    pub(crate) fn from_carrier(carrier: &FaceCarrier, probe: [f64; 3]) -> Option<Self> {
        let raw = match carrier {
            FaceCarrier::Rational { net } => return Some(Self::Nets(vec![NetPatch::new(net)?])),
            FaceCarrier::Plane { origin, normal, .. } => Self::Plane {
                origin: *origin,
                normal: normalize(*normal)?,
            },
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            } => Self::Cylinder {
                origin: *origin,
                axis: normalize(*axis)?,
                radius: *radius,
                sign: 1.0,
            },
            FaceCarrier::Sphere { center, radius, .. } => Self::Sphere {
                center: *center,
                radius: *radius,
                sign: 1.0,
            },
            FaceCarrier::Cone {
                apex,
                axis,
                half_angle,
                ..
            } => {
                let a = normalize(*axis)?;
                let a = if dot(sub(probe, *apex), a) >= 0.0 {
                    a
                } else {
                    scale(a, -1.0)
                };
                Self::Cone {
                    apex: *apex,
                    axis: a,
                    half_angle: *half_angle,
                    sign: 1.0,
                }
            }
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                ..
            } => Self::Torus {
                center: *center,
                axis: normalize(*axis)?,
                major: *major_radius,
                minor: *minor_radius,
                sign: 1.0,
            },
            FaceCarrier::Faceted => return None,
        };
        let outward = carrier.outward_normal_at(probe)?;
        let (_, g) = raw.value_grad(probe)?;
        Some(if dot(g, outward) >= 0.0 {
            raw
        } else {
            raw.flipped()
        })
    }

    /// The field of a support group whose patches all carry rational nets.
    pub(crate) fn from_nets(nets: &[&RationalNet]) -> Option<Self> {
        let patches: Vec<NetPatch> = nets
            .iter()
            .map(|n| NetPatch::new(n))
            .collect::<Option<_>>()?;
        (!patches.is_empty()).then_some(Self::Nets(patches))
    }

    fn flipped(self) -> Self {
        match self {
            Self::Nets(mut patches) => {
                for p in &mut patches {
                    p.sign = -p.sign;
                }
                Self::Nets(patches)
            }
            Self::Plane { origin, normal } => Self::Plane {
                origin,
                normal: scale(normal, -1.0),
            },
            Self::Cylinder {
                origin,
                axis,
                radius,
                sign,
            } => Self::Cylinder {
                origin,
                axis,
                radius,
                sign: -sign,
            },
            Self::Sphere {
                center,
                radius,
                sign,
            } => Self::Sphere {
                center,
                radius,
                sign: -sign,
            },
            Self::Cone {
                apex,
                axis,
                half_angle,
                sign,
            } => Self::Cone {
                apex,
                axis,
                half_angle,
                sign: -sign,
            },
            Self::Torus {
                center,
                axis,
                major,
                minor,
                sign,
            } => Self::Torus {
                center,
                axis,
                major,
                minor,
                sign: -sign,
            },
        }
    }

    /// Signed distance and its unit gradient at `x`. `None` on the field's
    /// singular set (an axis, a centre, the cone apex region off its nappe).
    pub(crate) fn value_grad(&self, x: [f64; 3]) -> Option<(f64, [f64; 3])> {
        if let Self::Nets(patches) = self {
            let (_, foot, n) = patches
                .iter()
                .filter_map(|p| p.closest(x))
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            return Some((dot(n, sub(x, foot)), n));
        }
        match *self {
            Self::Nets(_) => None,
            Self::Plane { origin, normal } => Some((dot(normal, sub(x, origin)), normal)),
            Self::Cylinder {
                origin,
                axis,
                radius,
                sign,
            } => {
                let q = sub(x, origin);
                let rad = sub(q, scale(axis, dot(q, axis)));
                let rho = norm(rad);
                let e = normalize(rad)?;
                Some((sign * (rho - radius), scale(e, sign)))
            }
            Self::Sphere {
                center,
                radius,
                sign,
            } => {
                let q = sub(x, center);
                let e = normalize(q)?;
                Some((sign * (norm(q) - radius), scale(e, sign)))
            }
            Self::Cone {
                apex,
                axis,
                half_angle,
                sign,
            } => {
                let q = sub(x, apex);
                let h = dot(q, axis);
                let rad = sub(q, scale(axis, h));
                let rho = norm(rad);
                let e = normalize(rad)?;
                let (s, c) = half_angle.sin_cos();
                // The foot must land on the nappe the face uses.
                if rho * s + h * c <= 0.0 {
                    return None;
                }
                let g = sub(scale(e, c), scale(axis, s));
                Some((sign * (rho * c - h * s), scale(g, sign)))
            }
            Self::Torus {
                center,
                axis,
                major,
                minor,
                sign,
            } => {
                let q = sub(x, center);
                let h = dot(q, axis);
                let rad = sub(q, scale(axis, h));
                let rho = norm(rad);
                let e = normalize(rad)?;
                let w = add(scale(e, rho - major), scale(axis, h));
                let g = normalize(w)?;
                Some((sign * (norm(w) - minor), scale(g, sign)))
            }
        }
    }
}

/// One authored station: ball centre and both spring points.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Station {
    pub center: [f64; 3],
    pub spring_a: [f64; 3],
    pub spring_b: [f64; 3],
    /// Largest residual of the three station equations at the solution.
    pub residual: f64,
}

/// Minimum dihedral clearance from `pi` in radians for distance-angle chamfers.
const DIHEDRAL_CLEARANCE_RAD: f64 = 1.0e-4; // H-3: dimensionless angle clearance in radians

/// The cross-section a curved blend sweeps along its edge.
#[derive(Clone, Copy, Debug)]
pub(crate) enum BlendSection {
    /// A rolling ball of radius `r`; `d` is the signed offset of its centre
    /// from both supports (`-r` on a convex edge, `r` on a concave one).
    Round { r: f64, d: f64 },
    /// A chamfer: the straight segment between the two points of the
    /// supports at chord distances `dist_a` (on `fa`) and `dist_b` (on `fb`)
    /// from the edge point in the section plane. `side` is the sign of the
    /// in-face direction against the other support's outward normal (`-1` on a
    /// convex edge, `+1` concave).
    Flat { dist_a: f64, dist_b: f64, side: f64 },
    /// A distance-angle chamfer: chord distance `dist` along the reference
    /// support and bevel angle `angle_rad` measured from the reference support
    /// (solving the wedge Law of Sines at each local station).
    FlatAngle {
        dist: f64,
        angle_rad: f64,
        ref_is_a: bool,
        side: f64,
    },
}

impl BlendSection {
    /// The ball offset of a round section.
    fn round(self) -> Option<f64> {
        match self {
            Self::Round { d, .. } => Some(d),
            Self::Flat { .. } | Self::FlatAngle { .. } => None,
        }
    }

    /// The station in the plane through `v` normal to `tangent`.
    fn solve(
        self,
        fa: &Field,
        fb: &Field,
        v: [f64; 3],
        tangent: [f64; 3],
        scale_ref: f64,
        ctx: &ToleranceCtx,
    ) -> Option<Station> {
        match self {
            Self::Round { d, .. } => solve_station(fa, fb, v, tangent, d, scale_ref),
            Self::Flat {
                dist_a,
                dist_b,
                side,
            } => solve_chamfer_station(
                fa, fb, v, tangent, dist_a, dist_b, None, side, scale_ref, ctx,
            ),
            Self::FlatAngle {
                dist,
                angle_rad,
                ref_is_a,
                side,
            } => solve_chamfer_station(
                fa,
                fb,
                v,
                tangent,
                dist,
                dist,
                Some((angle_rad, ref_is_a)),
                side,
                scale_ref,
                ctx,
            ),
        }
    }

    /// The section as a rational quadratic in homogeneous form.
    fn arc(self, st: &Station) -> Option<[[f64; 4]; 3]> {
        match self {
            Self::Round { r, .. } => station_arc(st, r),
            Self::Flat { .. } | Self::FlatAngle { .. } => {
                let h = |p: [f64; 3]| [p[0], p[1], p[2], 1.0];
                let mid = scale(add(st.spring_a, st.spring_b), 0.5);
                Some([h(st.spring_a), h(mid), h(st.spring_b)])
            }
        }
    }

    /// The section point `j` of `chords` (interior points only are used)
    /// with its quadratic parameter.
    fn section_point(self, st: &Station, j: usize, chords: usize) -> Option<([f64; 3], f64)> {
        match self {
            Self::Round { r, .. } => {
                let (e0, e1, theta) = arc_frame(st, r)?;
                let phi = theta * j as f64 / chords as f64;
                let p = add(
                    st.center,
                    scale(add(scale(e0, phi.cos()), scale(e1, phi.sin())), r),
                );
                Some((p, arc_param(phi, theta)))
            }
            Self::Flat { .. } | Self::FlatAngle { .. } => {
                let t = j as f64 / chords as f64;
                let p = add(st.spring_a, scale(sub(st.spring_b, st.spring_a), t));
                Some((p, t))
            }
        }
    }

    /// How far a sample `x` of the blend surface at section parameter `u`
    /// lies from the true blend: the canal for a ball, the supports along
    /// the two rails for a chamfer (its interior is ruled by construction).
    fn deviation(
        self,
        fa: &Field,
        fb: &Field,
        x: [f64; 3],
        u: f64,
        near: &Station,
        scale_ref: f64,
    ) -> Option<f64> {
        match self {
            Self::Round { d, .. } => canal_distance(fa, fb, x, near, d, scale_ref),
            Self::Flat { .. } | Self::FlatAngle { .. } => {
                if u <= 0.0 {
                    Some(fa.value_grad(x)?.0.abs())
                } else if u >= 1.0 {
                    Some(fb.value_grad(x)?.0.abs())
                } else {
                    Some(0.0)
                }
            }
        }
    }
}

/// One chamfer station: the edge point `e` where both supports meet in the
/// plane through `v` normal to `tangent` (`v` may lie on a chord, off the
/// edge), then on each support the point of that plane at chord distance
/// `dist_a` / `dist_b` (or solved from `angle_mode`) from `e`, on the side
/// that leaves the edge into that face. Its centre is the midpoint of the two.
#[allow(clippy::too_many_arguments)]
fn solve_chamfer_station(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    dist_a: f64,
    dist_b: f64,
    angle_mode: Option<(f64, bool)>,
    side: f64,
    scale_ref: f64,
    ctx: &ToleranceCtx,
) -> Option<Station> {
    let tol = 1.0e-14 * scale_ref.max(1.0); // H-3: Newton residual scaled by scale_ref
    let step_tol = 1.0e-16 * scale_ref.max(1.0); // H-3: Newton step floor scaled by scale_ref
    let accept_tol = 1.0e-9 * scale_ref.max(1.0); // H-3: station acceptance scaled by scale_ref
    let mut e = v;
    for _ in 0..40 {
        let (va, ga) = fa.value_grad(e)?;
        let (vb, gb) = fb.value_grad(e)?;
        let res = [va, vb, dot(tangent, sub(e, v))];
        if res.iter().fold(0.0_f64, |m, r| m.max(r.abs())) <= tol {
            break;
        }
        let step = solve3([ga, gb, tangent], res)?;
        e = sub(e, step);
        if norm(step) <= step_tol {
            break;
        }
    }
    let (va, ga) = fa.value_grad(e)?;
    let (vb, gb) = fb.value_grad(e)?;
    if va.abs().max(vb.abs()) > accept_tol {
        return None;
    }
    let v = e;
    let in_face_dir = |own: [f64; 3], other: [f64; 3]| -> Option<[f64; 3]> {
        let mut dir = normalize(cross(tangent, own))?;
        if dot(dir, other) * side < 0.0 {
            dir = scale(dir, -1.0);
        }
        Some(dir)
    };
    let (da, db) = if let Some((angle_rad, ref_is_a)) = angle_mode {
        let dir_a = in_face_dir(ga, gb)?;
        let dir_b = in_face_dir(gb, ga)?;
        let beta = dot(dir_a, dir_b).clamp(-1.0, 1.0).acos();
        if !(angle_rad > ctx.sin_margin()
            && beta + angle_rad < std::f64::consts::PI - DIHEDRAL_CLEARANCE_RAD)
        {
            return None;
        }
        let d_ref = if ref_is_a { dist_a } else { dist_b };
        let d_other = d_ref * angle_rad.sin() / (beta + angle_rad).sin();
        if !(d_other.is_finite() && d_other > ctx.length_margin()) {
            return None;
        }
        if ref_is_a {
            (d_ref, d_other)
        } else {
            (d_other, d_ref)
        }
    } else {
        (dist_a, dist_b)
    };
    let spring =
        |f: &Field, own: [f64; 3], other: [f64; 3], dist: f64| -> Option<([f64; 3], f64)> {
            let dir = in_face_dir(own, other)?;
            let mut x = add(v, scale(dir, dist));
            let mut residual = f64::INFINITY;
            for _ in 0..40 {
                let (fv, g) = f.value_grad(x)?;
                let rel = sub(x, v);
                let res = [
                    fv,
                    dot(tangent, rel),
                    (dot(rel, rel) - dist * dist) / (2.0 * dist),
                ];
                residual = res.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
                if residual <= tol {
                    break;
                }
                let step = solve3([g, tangent, scale(rel, 1.0 / dist)], res)?;
                x = sub(x, step);
                if norm(step) <= step_tol {
                    break;
                }
            }
            (residual.is_finite() && residual <= accept_tol).then_some((x, residual))
        };
    let (spring_a, ra) = spring(fa, ga, gb, da)?;
    let (spring_b, rb) = spring(fb, gb, ga, db)?;
    Some(Station {
        center: scale(add(spring_a, spring_b), 0.5),
        spring_a,
        spring_b,
        residual: ra.max(rb),
    })
}

fn solve3(r: [[f64; 3]; 3], rhs: [f64; 3]) -> Option<[f64; 3]> {
    let det = dot(r[0], cross(r[1], r[2]));
    if !(det.is_finite() && det.abs() > 1.0e-14) {
        return None;
    }
    // Cramer's rule on rows: x = (rhs0 (r1 x r2) + rhs1 (r2 x r0) + rhs2 (r0 x r1)) / det.
    let x = add(
        add(
            scale(cross(r[1], r[2]), rhs[0]),
            scale(cross(r[2], r[0]), rhs[1]),
        ),
        scale(cross(r[0], r[1]), rhs[2]),
    );
    Some(scale(x, 1.0 / det))
}

/// Solves one station of the joint centre/spring system.
pub(crate) fn solve_station(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    d: f64,
    scale_ref: f64,
) -> Option<Station> {
    let (_, ga) = fa.value_grad(v)?;
    let (_, gb) = fb.value_grad(v)?;
    // Planar seed: exact when both supports are planes.
    let mut c = add(v, solve3([ga, gb, tangent], [d, d, 0.0])?);
    let tol = 1.0e-14 * scale_ref.max(1.0);
    let mut residual = f64::INFINITY;
    for _ in 0..40 {
        let (va, ga) = fa.value_grad(c)?;
        let (vb, gb) = fb.value_grad(c)?;
        let res = [va - d, vb - d, dot(tangent, sub(c, v))];
        residual = res.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
        if residual <= tol {
            break;
        }
        let step = solve3([ga, gb, tangent], res)?;
        c = sub(c, step);
        if norm(step) <= 1.0e-16 * scale_ref.max(1.0) {
            let (va, _) = fa.value_grad(c)?;
            let (vb, _) = fb.value_grad(c)?;
            residual = (va - d).abs().max((vb - d).abs());
            break;
        }
    }
    if !residual.is_finite() || residual > 1.0e-9 * scale_ref.max(1.0) {
        return None;
    }
    let (_, ga) = fa.value_grad(c)?;
    let (_, gb) = fb.value_grad(c)?;
    Some(Station {
        center: c,
        spring_a: sub(c, scale(ga, d)),
        spring_b: sub(c, scale(gb, d)),
        residual,
    })
}

/// The station's arc frame: unit `e0` toward `spring_a`, unit `e1`
/// completing the arc plane toward `spring_b`, and the arc angle.
fn arc_frame(st: &Station, r: f64) -> Option<([f64; 3], [f64; 3], f64)> {
    let e0 = scale(sub(st.spring_a, st.center), 1.0 / r);
    let eb = scale(sub(st.spring_b, st.center), 1.0 / r);
    let e1 = normalize(sub(eb, scale(e0, dot(eb, e0))))?;
    let theta = dot(eb, e1).atan2(dot(eb, e0));
    (theta > 1.0e-6 && theta < std::f64::consts::PI - 1.0e-6).then_some((e0, e1, theta))
}

/// The rational quadratic arc of one station in homogeneous form
/// `[(x, w); 3]`.
fn station_arc(st: &Station, r: f64) -> Option<[[f64; 4]; 3]> {
    let (e0, e1, theta) = arc_frame(st, r)?;
    let half = 0.5 * theta;
    let w = half.cos();
    let mid = add(scale(e0, half.cos()), scale(e1, half.sin()));
    let corner = add(st.center, scale(mid, r / w));
    let h = |p: [f64; 3], w: f64| [p[0] * w, p[1] * w, p[2] * w, w];
    Some([h(st.spring_a, 1.0), h(corner, w), h(st.spring_b, 1.0)])
}

/// Rational quadratic parameter of the arc point at angle `phi` of `theta`.
fn arc_param(phi: f64, theta: f64) -> f64 {
    super::blend_rewrite::rational_quad_arc_param(phi, theta)
}

/// Cox-de Boor basis of all `count` functions of degree `p` at `t`.
fn basis(knots: &[f64], p: usize, count: usize, t: f64) -> Vec<f64> {
    let mut n = vec![0.0; knots.len() - 1];
    let last = knots[knots.len() - 1];
    for (i, slot) in n.iter_mut().enumerate() {
        let inside = if t >= last {
            knots[i] < last && knots[i + 1] >= last
        } else {
            knots[i] <= t && t < knots[i + 1]
        };
        *slot = if inside { 1.0 } else { 0.0 };
    }
    for k in 1..=p {
        for i in 0..knots.len() - 1 - k {
            let left = if knots[i + k] > knots[i] {
                (t - knots[i]) / (knots[i + k] - knots[i]) * n[i]
            } else {
                0.0
            };
            let right = if knots[i + k + 1] > knots[i + 1] {
                (knots[i + k + 1] - t) / (knots[i + k + 1] - knots[i + 1]) * n[i + 1]
            } else {
                0.0
            };
            n[i] = left + right;
        }
    }
    n.truncate(count);
    n
}

/// Gaussian elimination with partial pivoting; solves `a x = b` for several
/// right-hand sides at once.
fn solve_dense(mut a: Vec<Vec<f64>>, mut b: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    let n = a.len();
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[piv][col].abs() < 1.0e-12 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            if f == 0.0 {
                continue;
            }
            for k in col..n {
                a[row][k] -= f * a[col][k];
            }
            for k in 0..b[row].len() {
                b[row][k] -= f * b[col][k];
            }
        }
    }
    let m = b.first().map_or(0, Vec::len);
    let mut x = vec![vec![0.0; m]; n];
    for row in (0..n).rev() {
        for k in 0..m {
            let mut s = b[row][k];
            for j in row + 1..n {
                s -= a[row][j] * x[j][k];
            }
            x[row][k] = s / a[row][row];
        }
    }
    Some(x)
}

/// Interpolates station arcs along the spine. Returns the net (without a
/// loop) and the station parameters.
fn canal_net(arcs: &[[[f64; 4]; 3]], centers: &[[f64; 3]]) -> Option<(RationalNet, Vec<f64>)> {
    let m = arcs.len();
    if m < 2 {
        return None;
    }
    let p = (m - 1).min(3);
    let mut params = vec![0.0; m];
    for k in 1..m {
        params[k] = params[k - 1] + norm(sub(centers[k], centers[k - 1]));
    }
    let total = params[m - 1];
    if total <= 0.0 {
        return None;
    }
    for v in &mut params {
        *v /= total;
    }
    params[m - 1] = 1.0;
    let mut knots = vec![0.0; p + 1];
    for j in 1..m - p {
        knots.push(params[j..j + p].iter().sum::<f64>() / p as f64);
    }
    knots.extend(std::iter::repeat_n(1.0, p + 1));
    let a: Vec<Vec<f64>> = params.iter().map(|&t| basis(&knots, p, m, t)).collect();
    let b: Vec<Vec<f64>> = arcs
        .iter()
        .map(|arc| arc.iter().flat_map(|h| h.iter().copied()).collect())
        .collect();
    let ctrl = solve_dense(a, b)?;
    let mut points = Vec::with_capacity(3 * m);
    let mut weights = Vec::with_capacity(3 * m);
    for row in &ctrl {
        for i in 0..3 {
            let w = row[4 * i + 3];
            if !(w > 1.0e-9) {
                return None;
            }
            points.push([row[4 * i] / w, row[4 * i + 1] / w, row[4 * i + 2] / w]);
            weights.push(w);
        }
    }
    let net = RationalNet::from_parts(
        2,
        p,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        knots,
        points,
        weights,
        vec![[0.0, 0.0]],
    )?;
    Some((net, params))
}

fn with_loop(net: &RationalNet, loop_uv: Vec<[f64; 2]>) -> Option<RationalNet> {
    if net.pole().is_some() {
        return None;
    }
    let (du, dv) = net.degrees();
    RationalNet::from_parts(
        du,
        dv,
        net.knots_u().to_vec(),
        net.knots_v().to_vec(),
        net.points().to_vec(),
        net.weights().to_vec(),
        loop_uv,
    )
}

/// Closest parameter of `p` on `net`, by Gauss-Newton from `seed`, when `p`
/// lies on the net to 1e-7 of its size.
pub(crate) fn invert_on_net(net: &RationalNet, p: [f64; 3], seed: [f64; 2]) -> Option<[f64; 2]> {
    let (uv, off) = closest_on_net(net, p, seed)?;
    (off <= 1.0e-7 * norm(p).max(1.0)).then_some(uv)
}

/// The parameter of the point of `net` nearest `p` (Gauss-Newton from
/// `seed`, clamped to the unit square) and its distance from `p`.
fn closest_on_net(net: &RationalNet, p: [f64; 3], seed: [f64; 2]) -> Option<([f64; 2], f64)> {
    let mut uv = seed;
    for _ in 0..50 {
        let (s, su, sv) = net.eval_jet_uv(uv)?;
        let r = sub(p, s);
        let (a11, a12, a22) = (dot(su, su), dot(su, sv), dot(sv, sv));
        let (b1, b2) = (dot(su, r), dot(sv, r));
        let det = a11 * a22 - a12 * a12;
        if det.abs() < 1.0e-300 {
            return None;
        }
        let du = (a22 * b1 - a12 * b2) / det;
        let dv = (a11 * b2 - a12 * b1) / det;
        uv = [(uv[0] + du).clamp(0.0, 1.0), (uv[1] + dv).clamp(0.0, 1.0)];
        if du.abs().max(dv.abs()) < 1.0e-15 {
            break;
        }
    }
    let s = net.eval_uv(uv)?;
    Some((uv, norm(sub(s, p))))
}

/// How far (chart units) a point may lie from a chart polygon's side and
/// still be on it.
const ROOT_ON_CHART_SIDE: f64 = 1.0e-9;

/// One inserted vertex of a shared canal-support edge: its point, its canal
/// parameter along the spine and its chart parameter on the support.
#[derive(Clone, Copy, Debug)]
struct EdgeSample {
    point: [f64; 3],
    v: f64,
    support_uv: [f64; 2],
}

/// Chart fractions at which two sides of one edge are compared.
const AGREEMENT_PROBES: [f64; 5] = [0.125, 0.25, 0.5, 0.75, 0.875];

/// Deepest bisection of one shared edge interval.
const AGREEMENT_DEPTH: usize = 12;

/// The vertices to insert strictly between the ends of one edge shared by
/// the canal boundary `u` (canal parameters `v0`, `v1`) and a curved support
/// (chart parameters `s0`, `s1`), so that both faces' straight chart sides
/// trace one curve: every probe of the two sides at the same fraction lies
/// within the identity band, the measure the incidence table checks. Returns the samples and the worst
/// remaining gap (nonzero only where the depth ran out).
fn agree_shared_edge(
    canal: &RationalNet,
    u: f64,
    (v0, v1): (f64, f64),
    support: &RationalNet,
    (s0, s1): ([f64; 2], [f64; 2]),
) -> Option<(Vec<EdgeSample>, f64)> {
    fn lerp2(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
        [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
    }
    fn gap(
        canal: &RationalNet,
        u: f64,
        (v0, v1): (f64, f64),
        support: &RationalNet,
        (s0, s1): ([f64; 2], [f64; 2]),
    ) -> Option<f64> {
        let mut worst = 0.0_f64;
        for t in AGREEMENT_PROBES {
            let a = canal.eval_uv([u, v0 + t * (v1 - v0)])?;
            let b = support.eval_uv(lerp2(s0, s1, t))?;
            worst = worst.max(norm(sub(a, b)));
        }
        Some(worst)
    }
    #[allow(clippy::too_many_arguments)]
    fn split(
        canal: &RationalNet,
        u: f64,
        v: (f64, f64),
        support: &RationalNet,
        s: ([f64; 2], [f64; 2]),
        depth: usize,
        out: &mut Vec<EdgeSample>,
        worst: &mut f64,
    ) -> Option<()> {
        let g = gap(canal, u, v, support, s)?;
        let (a, b) = (canal.eval_uv([u, v.0])?, canal.eval_uv([u, v.1])?);
        if g <= super::incidence::band_between(a, b) {
            return Some(());
        }
        if depth == 0 {
            *worst = worst.max(g);
            return Some(());
        }
        let vm = 0.5 * (v.0 + v.1);
        let point = canal.eval_uv([u, vm])?;
        // The vertex is the canal's point; it must lie on the support
        // within the identity band.
        let (sm, off) = closest_on_net(support, point, lerp2(s.0, s.1, 0.5))?;
        if off > super::incidence::band_at(point) {
            return None;
        }
        split(
            canal,
            u,
            (v.0, vm),
            support,
            (s.0, sm),
            depth - 1,
            out,
            worst,
        )?;
        out.push(EdgeSample {
            point,
            v: vm,
            support_uv: sm,
        });
        split(
            canal,
            u,
            (vm, v.1),
            support,
            (sm, s.1),
            depth - 1,
            out,
            worst,
        )
    }
    let mut out = Vec::new();
    let mut worst = 0.0_f64;
    split(
        canal,
        u,
        (v0, v1),
        support,
        (s0, s1),
        AGREEMENT_DEPTH,
        &mut out,
        &mut worst,
    )?;
    Some((out, worst))
}

/// Inserts each shared edge's samples between its two end vertices in a
/// loop, in the loop's direction, with their chart parameters when the loop
/// carries a chart. `inserts` is keyed by the edge's ends in increasing
/// canal parameter.
fn splice_shared_edges(
    loop_v: &[usize],
    loop_uv: Option<&[[f64; 2]]>,
    inserts: &BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>>,
) -> (Vec<usize>, Option<Vec<[f64; 2]>>) {
    let m = loop_v.len();
    let mut out_v = Vec::with_capacity(m);
    let mut out_uv = loop_uv.map(|_| Vec::with_capacity(m));
    for i in 0..m {
        let (x, y) = (loop_v[i], loop_v[(i + 1) % m]);
        out_v.push(x);
        if let (Some(uv), Some(out)) = (loop_uv, out_uv.as_mut()) {
            out.push(uv[i]);
        }
        let run: Vec<(usize, EdgeSample)> = match (inserts.get(&(x, y)), inserts.get(&(y, x))) {
            (Some(s), _) => s.clone(),
            (None, Some(s)) => s.iter().rev().copied().collect(),
            (None, None) => continue,
        };
        for (id, sample) in run {
            out_v.push(id);
            if let Some(out) = out_uv.as_mut() {
                out.push(sample.support_uv);
            }
        }
    }
    (out_v, out_uv)
}

/// The chart parameters of the ends of edge `(x, y)` on the curved support
/// that bounds it, with that support's net.
fn support_chart(
    supports: &[FacePatchSpec],
    x: usize,
    y: usize,
) -> Option<([f64; 2], [f64; 2], &RationalNet)> {
    supports.iter().find_map(|spec| {
        let net = net_of(&spec.carrier)?;
        let uv = net.loop_uv();
        let m = spec.outer.len();
        if uv.len() != m {
            return None;
        }
        (0..m).find_map(|i| {
            let j = (i + 1) % m;
            if spec.outer[i] == x && spec.outer[j] == y {
                Some((uv[i], uv[j], net))
            } else if spec.outer[i] == y && spec.outer[j] == x {
                Some((uv[j], uv[i], net))
            } else {
                None
            }
        })
    })
}

fn net_of(carrier: &FaceCarrier) -> Option<&RationalNet> {
    match carrier {
        FaceCarrier::Cylinder { net, .. }
        | FaceCarrier::Cone { net, .. }
        | FaceCarrier::Sphere { net, .. }
        | FaceCarrier::Torus { net, .. } => net.as_ref(),
        FaceCarrier::Rational { net } => Some(net),
        FaceCarrier::Plane { .. } | FaceCarrier::Faceted => None,
    }
}

fn with_net(carrier: &FaceCarrier, new: RationalNet) -> FaceCarrier {
    let mut c = carrier.clone();
    match &mut c {
        FaceCarrier::Cylinder { net, .. }
        | FaceCarrier::Cone { net, .. }
        | FaceCarrier::Sphere { net, .. }
        | FaceCarrier::Torus { net, .. } => *net = Some(new),
        FaceCarrier::Rational { net } => *net = new,
        FaceCarrier::Plane { .. } | FaceCarrier::Faceted => {}
    }
    c
}

/// Whether `p` lies inside the chart polygon `poly` (crossing parity) or on
/// its boundary to rounding.
fn inside_loop_uv(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let n = poly.len();
    let on_side = (0..n).any(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx * dx + dy * dy;
        let t = if len2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (ex, ey) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
        (ex * ex + ey * ey).sqrt() <= ROOT_ON_CHART_SIDE
    });
    if on_side {
        return true;
    }
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn signed_area(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        * 0.5
}

fn segments_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let o = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let (d1, d2, d3, d4) = (o(c, d, a), o(c, d, b), o(a, b, c), o(a, b, d));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

fn self_intersects(poly: &[[f64; 2]]) -> bool {
    let n = poly.len();
    for i in 0..n {
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if segments_cross(poly[i], poly[(i + 1) % n], poly[j], poly[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

/// The exact tangent of the transversal intersection at `v`, the cross
/// product of the two support normals, oriented along `along`.
fn edge_tangent(fa: &Field, fb: &Field, v: [f64; 3], along: [f64; 3]) -> Option<[f64; 3]> {
    let (_, ga) = fa.value_grad(v)?;
    let (_, gb) = fb.value_grad(v)?;
    let t = normalize(cross(ga, gb))?;
    Some(if dot(t, along) >= 0.0 {
        t
    } else {
        scale(t, -1.0)
    })
}

/// Distance of `x` from the true canal: the ball centre whose normal plane
/// passes through `x` is solved (seeded from the nearby station `near`), and
/// the result is `| |x - c| - r |`.
fn canal_distance(
    fa: &Field,
    fb: &Field,
    x: [f64; 3],
    near: &Station,
    d: f64,
    scale_ref: f64,
) -> Option<f64> {
    let mut c = near.center;
    for _ in 0..3 {
        let (_, ga) = fa.value_grad(c)?;
        let (_, gb) = fb.value_grad(c)?;
        let t = normalize(cross(ga, gb))?;
        // Newton on f_a = d, f_b = d, t . (c - x) = 0, seeded at `c`.
        let mut cc = c;
        for _ in 0..40 {
            let (va, ga) = fa.value_grad(cc)?;
            let (vb, gb) = fb.value_grad(cc)?;
            let res = [va - d, vb - d, dot(t, sub(cc, x))];
            let step = solve3([ga, gb, t], res)?;
            cc = sub(cc, step);
            if norm(step) <= 1.0e-15 * scale_ref.max(1.0) {
                break;
            }
        }
        c = cc;
    }
    Some((norm(sub(x, c)) - d.abs()).abs())
}

/// What a curved blend measured while it was authored.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CurvedBlendReport {
    /// Stations solved on the edge.
    pub stations: usize,
    /// Largest station-equation residual.
    pub station_residual: f64,
    /// Largest distance of the blend surface from the true canal, measured
    /// at independently solved midpoint stations.
    pub canal_deviation: f64,
    /// Smallest sector regularity factor `1 - r k (N.e)` over the spine.
    pub regularity_min: f64,
    /// Spine sections interpolated per edge segment.
    pub substations: usize,
    /// Edge stations whose ball centre is proved unique in its box
    /// (Krawczyk); the rest, and every rational support, stay float-decided.
    pub stations_certified: usize,
    /// Largest half-width of a certified centre enclosure.
    pub center_enclosure: f64,
    /// Largest half-width of a certified spring enclosure.
    pub spring_enclosure: f64,
    /// Vertices inserted on canal-support edges so both faces bound each
    /// edge by one curve.
    pub shared_edge_vertices: usize,
    /// Worst gap left between the two faces' sides of a canal-support edge;
    /// zero when every edge met the identity band.
    pub edge_agreement: f64,
}

/// Rewrites one edge between two analytic faces with a rolling-ball fillet.
/// The edge may meet any pair of planes, cylinders, spheres, cones and tori.
/// A closed edge needs nothing else; an open edge must end on planar faces
/// perpendicular to it there, which take the end section arc exactly.
pub fn rewrite_curved_edge(
    table: &ResultTable,
    handle: EdgeHandle,
    kind: BlendKind,
) -> Result<(ResultTable, CurvedBlendReport), Cause> {
    let ctx = blend_tol_ctx(table)?;
    kind.validate(&ctx)?;
    let r = kind.size();
    let idx = table.resolve_edge(handle)?;
    let edge = &table.all_edges()[idx];
    let closed = edge.periodic && edge.chain.first() == edge.chain.last();
    if (closed && edge.chain.len() < 5) || (!closed && edge.chain.len() < 2) {
        return Err(blend_refusal("curved blend edge chain is too short"));
    }
    let convex = match edge.convexity {
        EdgeConvexity::Convex => true,
        EdgeConvexity::Concave => false,
        EdgeConvexity::Smooth | EdgeConvexity::Unknown => {
            return Err(blend_refusal("edge must be strictly convex or concave"))
        }
    };
    let faces = table.faces();
    let verts = table.vertices();
    let scale_ref = verts
        .iter()
        .flat_map(|v| v.point.iter())
        .fold(1.0_f64, |acc, c| acc.max(c.abs()));

    let a_faces: BTreeSet<usize> = edge.segment_faces.iter().map(|&(l, _)| l).collect();
    let b_faces: BTreeSet<usize> = edge.segment_faces.iter().map(|&(_, rr)| rr).collect();
    let one_group = |set: &BTreeSet<usize>| {
        set.iter()
            .map(|&f| faces[f].group_id)
            .collect::<BTreeSet<_>>()
            .len()
            == 1
    };
    if !one_group(&a_faces) || !one_group(&b_faces) || !a_faces.is_disjoint(&b_faces) {
        return Err(blend_refusal("edge does not separate two face groups"));
    }

    let ring: Vec<usize> = if closed {
        edge.chain[..edge.chain.len() - 1].to_vec()
    } else {
        edge.chain.clone()
    };
    let n = ring.len();
    // Segments of the run, and the station after `k` along it.
    let segs = if closed { n } else { n - 1 };
    let next = |k: usize| (k + 1) % n;
    let probe = verts[ring[0]].point;
    let (Some(&a0), Some(&b0)) = (a_faces.first(), b_faces.first()) else {
        return Err(blend_refusal("edge has no support faces"));
    };
    let (group_a, group_b) = (faces[a0].group_id, faces[b0].group_id);
    let side = if convex { -1.0 } else { 1.0 };
    let section = match &kind {
        BlendKind::Fillet { radius } => BlendSection::Round {
            r: *radius,
            d: if convex { -*radius } else { *radius },
        },
        BlendKind::Chamfer { distance } => BlendSection::Flat {
            dist_a: *distance,
            dist_b: *distance,
            side,
        },
        BlendKind::ChamferTwoDistance {
            distance1,
            distance2,
            ..
        } => {
            let is_plane_a = matches!(faces[a0].carrier, FaceCarrier::Plane { .. });
            let is_plane_b = matches!(faces[b0].carrier, FaceCarrier::Plane { .. });
            let area_a: f64 = faces
                .iter()
                .filter(|f| f.group_id == group_a)
                .map(|f| f.area)
                .sum();
            let area_b: f64 = faces
                .iter()
                .filter(|f| f.group_id == group_b)
                .map(|f| f.area)
                .sum();
            let ref_is_a = kind.resolve_chamfer_ref_is_a(
                group_a.0, group_b.0, is_plane_a, is_plane_b, area_a, area_b, &ctx,
            )?;
            let (dist_a, dist_b) = if ref_is_a {
                (*distance1, *distance2)
            } else {
                (*distance2, *distance1)
            };
            BlendSection::Flat {
                dist_a,
                dist_b,
                side,
            }
        }
        BlendKind::ChamferDistanceAngle {
            distance,
            angle_deg,
            ..
        } => {
            let is_plane_a = matches!(faces[a0].carrier, FaceCarrier::Plane { .. });
            let is_plane_b = matches!(faces[b0].carrier, FaceCarrier::Plane { .. });
            let area_a: f64 = faces
                .iter()
                .filter(|f| f.group_id == group_a)
                .map(|f| f.area)
                .sum();
            let area_b: f64 = faces
                .iter()
                .filter(|f| f.group_id == group_b)
                .map(|f| f.area)
                .sum();
            let ref_is_a = kind.resolve_chamfer_ref_is_a(
                group_a.0, group_b.0, is_plane_a, is_plane_b, area_a, area_b, &ctx,
            )?;
            BlendSection::FlatAngle {
                dist: *distance,
                angle_rad: angle_deg.to_radians(),
                ref_is_a,
                side,
            }
        }
    };
    let group_field = |set: &BTreeSet<usize>, first: usize| -> Option<Field> {
        if matches!(faces[first].carrier, FaceCarrier::Rational { .. }) {
            let nets: Vec<&RationalNet> = set
                .iter()
                .filter_map(|&fi| match &faces[fi].carrier {
                    FaceCarrier::Rational { net } => Some(net),
                    _ => None,
                })
                .collect();
            (nets.len() == set.len()).then_some(())?;
            Field::from_nets(&nets)
        } else {
            Field::from_carrier(&faces[first].carrier, probe)
        }
    };
    let fa = group_field(&a_faces, a0)
        .ok_or_else(|| blend_refusal("left support is not an analytic carrier"))?;
    let fb = group_field(&b_faces, b0)
        .ok_or_else(|| blend_refusal("right support is not an analytic carrier"))?;

    // Stations at every chain vertex, and independent midpoint stations.
    let pt = |k: usize| verts[ring[k % n]].point;
    // An open run ends on planar faces normal to it; their normals are the
    // exact section planes of the end stations.
    let mut end_faces: Vec<(usize, Vec<usize>)> = Vec::new();
    if !closed {
        for e in [0, n - 1] {
            let v = ring[e];
            let touching: BTreeSet<usize> = faces
                .iter()
                .enumerate()
                .filter(|(fi, f)| {
                    !a_faces.contains(fi)
                        && !b_faces.contains(fi)
                        && f.outer
                            .iter()
                            .chain(f.holes.iter().flatten())
                            .any(|&x| x == v)
                })
                .map(|(fi, _)| fi)
                .collect();
            if touching.is_empty() || !one_group(&touching) {
                return Err(blend_refusal("open edge end does not meet one end face"));
            }
            end_faces.push((e, touching.into_iter().collect()));
        }
    }
    let end_normal = |k: usize| -> Option<[f64; 3]> {
        let (_, fs) = end_faces.iter().find(|(e, _)| *e == k)?;
        match &faces[fs[0]].carrier {
            FaceCarrier::Plane { normal, .. } => Some(*normal),
            _ => None,
        }
    };
    let mut stations = Vec::with_capacity(n);
    let mut tangents = Vec::with_capacity(n);
    for k in 0..n {
        let along = match (closed, k) {
            (true, _) => sub(pt(k + 1), pt(k + n - 1)),
            (false, 0) => sub(pt(1), pt(0)),
            (false, k) if k == n - 1 => sub(pt(k), pt(k - 1)),
            (false, k) => sub(pt(k + 1), pt(k - 1)),
        };
        let mut t = edge_tangent(&fa, &fb, pt(k), along)
            .ok_or_else(|| blend_refusal("degenerate edge station"))?;
        if !closed && (k == 0 || k == n - 1) {
            let en = end_normal(k)
                .ok_or_else(|| blend_refusal("open edge must end on a planar face"))?;
            if dot(en, t).abs() < 1.0 - 1.0e-9 {
                return Err(blend_refusal("open edge end face is oblique to the edge"));
            }
            t = if dot(en, t) > 0.0 {
                en
            } else {
                scale(en, -1.0)
            };
        }
        tangents.push(t);
        stations.push(
            section
                .solve(&fa, &fb, pt(k), t, scale_ref, &ctx)
                .ok_or_else(|| blend_refusal("no blend section at an edge station"))?,
        );
    }
    // Interior chord points are off both supports; the station plane through
    // each still cuts the spine once, between the two segment stations.
    let inner_stations = |sub_n: usize| -> Result<Vec<Vec<Station>>, Cause> {
        let mut mids = Vec::with_capacity(segs);
        for k in 0..segs {
            // The section plane turns from one end's normal plane to the
            // other's; a plane normal to the chord would cut the spine behind
            // the end station near each end.
            let (t0, t1) = (tangents[k], tangents[next(k)]);
            let mut inner = Vec::with_capacity(sub_n - 1);
            let mut prev = stations[k].center;
            for j in 1..sub_n {
                let f = j as f64 / sub_n as f64;
                let at = add(pt(k), scale(sub(pt(k + 1), pt(k)), f));
                let t = normalize(add(scale(t0, 1.0 - f), scale(t1, f)))
                    .ok_or_else(|| blend_refusal("edge turns back within a segment"))?;
                let st = section
                    .solve(&fa, &fb, at, t, scale_ref, &ctx)
                    .ok_or_else(|| blend_refusal("no blend section between stations"))?;
                if dot(sub(st.center, prev), t) <= 0.0 {
                    return Err(blend_refusal("spine sections out of order"));
                }
                prev = st.center;
                inner.push(st);
            }
            if dot(sub(stations[next(k)].center, prev), t1) <= 0.0 {
                return Err(blend_refusal("spine sections out of order"));
            }
            mids.push(inner);
        }
        Ok(mids)
    };
    let mut report = CurvedBlendReport {
        stations: n,
        station_residual: stations.iter().fold(0.0_f64, |m, s| m.max(s.residual)),
        canal_deviation: 0.0,
        regularity_min: f64::INFINITY,
        substations: SUBSTATIONS,
        stations_certified: 0,
        center_enclosure: 0.0,
        spring_enclosure: 0.0,
        shared_edge_vertices: 0,
        edge_agreement: 0.0,
    };
    // Certify each edge station: a box a little wider than the float
    // residual must provably hold exactly one centre.
    for (k, st) in stations.iter().enumerate() {
        let radius = (1.0e3 * st.residual).max(1.0e-11 * scale_ref.max(1.0));
        let Some(d) = section.round() else {
            break;
        };
        if let Some(cert) = certify_station(&fa, &fb, pt(k), tangents[k], d, st.center, radius) {
            report.stations_certified += 1;
            report.center_enclosure = report.center_enclosure.max(cert.center_radius);
            report.spring_enclosure = report.spring_enclosure.max(cert.spring_radius);
        }
    }

    // Continuity of the centre run: one branch, no jumps.
    let reach_bound = stations
        .iter()
        .map(|s| norm(sub(s.spring_a, s.center)).max(norm(sub(s.spring_b, s.center))))
        .fold(r, f64::max);
    for k in 0..segs {
        let step = norm(sub(stations[next(k)].center, stations[k].center));
        let edge_step = norm(sub(pt(k + 1), pt(k)));
        if step > 4.0 * edge_step + 2.0 * reach_bound {
            return Err(blend_refusal("rolling-ball centres jump between stations"));
        }
    }

    // Sector regularity from the discrete spine curvature (a chamfer has no
    // focal set).
    for k in 0..n {
        if section.round().is_none() {
            report.regularity_min = 1.0;
            break;
        }
        let (k0, k2) = if closed {
            ((k + n - 1) % n, next(k))
        } else {
            (k.saturating_sub(1), (k + 1).min(n - 1))
        };
        let c0 = stations[k0].center;
        let c1 = stations[k].center;
        let c2 = stations[k2].center;
        let (a, b) = (sub(c1, c0), sub(c2, c1));
        let cr = norm(cross(a, b));
        let denom = norm(a) * norm(b) * norm(add(a, b));
        let kappa = if denom > 0.0 { 2.0 * cr / denom } else { 0.0 };
        let normal = normalize(sub(
            scale(b, 1.0 / norm(b).max(1e-300)),
            scale(a, 1.0 / norm(a).max(1e-300)),
        ))
        .unwrap_or([0.0; 3]);
        let (e0, e1, theta) = arc_frame(&stations[k], r)
            .ok_or_else(|| blend_refusal("blend arc is degenerate or reflex"))?;
        for j in 0..=ARC_CHORDS {
            let phi = theta * j as f64 / ARC_CHORDS as f64;
            let e = add(scale(e0, phi.cos()), scale(e1, phi.sin()));
            let factor = 1.0 - r * kappa * dot(normal, e);
            report.regularity_min = report.regularity_min.min(factor);
        }
    }
    if report.regularity_min < REGULARITY_FLOOR {
        return Err(blend_refusal(
            "fillet radius reaches the spine's focal distance (canal not regular)",
        ));
    }

    let mut pool: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let mut sa = Vec::with_capacity(n);
    let mut sb = Vec::with_capacity(n);
    let mut to_a: HashMap<usize, usize> = HashMap::new();
    let mut to_b: HashMap<usize, usize> = HashMap::new();
    for (k, st) in stations.iter().enumerate() {
        sa.push(pool.len());
        pool.push(st.spring_a);
        sb.push(pool.len());
        pool.push(st.spring_b);
        to_a.insert(ring[k], sa[k]);
        to_b.insert(ring[k], sb[k]);
    }

    // A spring past a seam of its support: the support group's patch beyond
    // the seam carries every spring, and each patch along the edge lies
    // between the edge and that seam (its boundary is the edge, the seam and
    // the end faces). Those patches are consumed whole and the patch beyond
    // takes the spring rail in place of the seam (the closed-chord case of
    // face consumption: every cell of the strip is on the blend side).
    let mut vanished: BTreeSet<usize> = BTreeSet::new();
    let mut beyond: [Option<usize>; 2] = [None, None];
    for (side, set, springs) in [
        (
            0,
            &a_faces,
            stations.iter().map(|s| s.spring_a).collect::<Vec<_>>(),
        ),
        (
            1,
            &b_faces,
            stations.iter().map(|s| s.spring_b).collect::<Vec<_>>(),
        ),
    ] {
        let lies_on = |fi: usize, x: [f64; 3]| -> bool {
            let Some(net) = net_of(&faces[fi].carrier) else {
                return true;
            };
            let lp = net.loop_uv();
            if lp.len() != faces[fi].outer.len() || !faces[fi].holes.is_empty() {
                return true;
            }
            let seed = lp
                .iter()
                .fold([0.0, 0.0], |acc, q| [acc[0] + q[0], acc[1] + q[1]]);
            let seed = [seed[0] / lp.len() as f64, seed[1] / lp.len() as f64];
            invert_on_net(net, x, seed).is_some_and(|uv| inside_loop_uv(lp, uv))
        };
        if springs
            .iter()
            .all(|&x| set.iter().any(|&fi| lies_on(fi, x)))
        {
            continue;
        }
        let group = faces[*set.first().ok_or_else(|| blend_refusal("no support"))?].group_id;
        let candidates: Vec<usize> = (0..faces.len())
            .filter(|fi| !set.contains(fi) && faces[*fi].group_id == group)
            .filter(|&fi| net_of(&faces[fi].carrier).is_some())
            .filter(|&fi| springs.iter().all(|&x| lies_on(fi, x)))
            .collect();
        let [patch] = candidates.as_slice() else {
            return Err(blend_refusal(
                "spring leaves its support patch for more than one neighbour",
            ));
        };
        let patch = *patch;
        let in_patch = |x: usize| {
            std::iter::once(&faces[patch].outer)
                .chain(faces[patch].holes.iter())
                .any(|lp| lp.contains(&x))
        };
        let on_end = |x: usize| {
            end_faces.iter().any(|(_, fs)| {
                fs.iter().any(|&fi| {
                    std::iter::once(&faces[fi].outer)
                        .chain(faces[fi].holes.iter())
                        .any(|lp| lp.contains(&x))
                })
            })
        };
        for &fi in set {
            let strip = std::iter::once(&faces[fi].outer)
                .chain(faces[fi].holes.iter())
                .flatten()
                .all(|&x| ring.contains(&x) || in_patch(x) || on_end(x));
            if !strip || !faces[fi].holes.is_empty() {
                return Err(blend_refusal(
                    "spring crosses a support seam that does not bound a strip",
                ));
            }
            vanished.insert(fi);
        }
        beyond[side] = Some(patch);
    }
    let walk_set = |side: usize, set: &BTreeSet<usize>| -> BTreeSet<usize> {
        let mut out = set.clone();
        out.extend(beyond[side]);
        out
    };

    // Face consumption at open ends: the end face and a support share a run
    // of boundary vertices leaving the edge's end vertex. The spring lands on
    // that run; vertices before it lie in the band the blend consumes and
    // leave both loops.
    let mut consumed: BTreeSet<usize> = BTreeSet::new();
    for (e, fs) in &end_faces {
        let k = *e;
        let v_end = ring[k];
        let Some(&ef) = fs.iter().find(|&&fi| faces[fi].outer.contains(&v_end)) else {
            return Err(blend_refusal(
                "end vertex is not on an end face's outer loop",
            ));
        };
        let lp = &faces[ef].outer;
        let m = lp.len();
        let Some(at) = lp.iter().position(|&x| x == v_end) else {
            return Err(blend_refusal(
                "end vertex is not on an end face's outer loop",
            ));
        };
        let shares = |set: &BTreeSet<usize>, x: usize, y: usize| {
            set.iter().any(|&fi| {
                std::iter::once(&faces[fi].outer)
                    .chain(faces[fi].holes.iter())
                    .any(|o| {
                        let len = o.len();
                        (0..len).any(|i| {
                            let (p0, p1) = (o[i], o[(i + 1) % len]);
                            (p0 == x && p1 == y) || (p0 == y && p1 == x)
                        })
                    })
            })
        };
        for (set, spring) in [
            (walk_set(0, &a_faces), stations[k].spring_a),
            (walk_set(1, &b_faces), stations[k].spring_b),
        ] {
            let set = &set;
            // Direction along the end loop that runs beside this support.
            let step: isize = if shares(set, v_end, lp[(at + 1) % m]) {
                1
            } else if shares(set, v_end, lp[(at + m - 1) % m]) {
                -1
            } else {
                return Err(blend_refusal("end face does not border the support"));
            };
            let idx_at =
                |j: usize| lp[((at as isize + step * j as isize).rem_euclid(m as isize)) as usize];
            let mut run = vec![v_end];
            for j in 1..m {
                let w = idx_at(j);
                if !shares(set, run[run.len() - 1], w) {
                    break;
                }
                run.push(w);
            }
            // The run segment the spring lies on.
            let mut best = (f64::INFINITY, 0usize);
            for i in 0..run.len().saturating_sub(1) {
                let (p0, p1) = (verts[run[i]].point, verts[run[i + 1]].point);
                let seg = sub(p1, p0);
                let len2 = dot(seg, seg);
                if len2 <= 0.0 {
                    continue;
                }
                let t = (dot(sub(spring, p0), seg) / len2).clamp(0.0, 1.0);
                let dist = norm(sub(add(p0, scale(seg, t)), spring));
                if dist < best.0 {
                    best = (dist, i);
                }
            }
            let reach = norm(sub(spring, verts[v_end].point));
            if !best.0.is_finite() || best.0 > 0.5 * reach.max(1.0e-12) {
                // The spring leaves the shared run: it does not land on this
                // end face's boundary beside the support (a growing face).
                continue;
            }
            for &w in &run[1..=best.1] {
                let owners = set
                    .iter()
                    .filter(|&&fi| !vanished.contains(&fi))
                    .filter(|&&fi| {
                        faces[fi].outer.contains(&w)
                            || faces[fi].holes.iter().any(|h| h.contains(&w))
                    })
                    .count();
                if owners > 1 {
                    return Err(blend_refusal(
                        "fillet consumes a support patch corner at an edge end",
                    ));
                }
                consumed.insert(w);
            }
        }
    }

    // Every face touching the edge must be one of its two supports.
    let ring_set: BTreeSet<usize> = ring.iter().copied().collect();
    for (fi, f) in faces.iter().enumerate() {
        let touches = f
            .outer
            .iter()
            .chain(f.holes.iter().flatten())
            .any(|v| ring_set.contains(v));
        let is_end = end_faces.iter().any(|(e, fs)| {
            fs.contains(&fi)
                && f.outer
                    .iter()
                    .chain(f.holes.iter().flatten())
                    .filter(|v| ring_set.contains(v))
                    .all(|&v| v == ring[*e])
        });
        if touches && !a_faces.contains(&fi) && !b_faces.contains(&fi) && !is_end {
            return Err(blend_refusal("a third face meets the blended edge"));
        }
    }

    // Trim the supports: each edge vertex moves to its spring point, and a
    // curved support's loop is re-charted on its own net.
    let mut removed: BTreeSet<usize> = vanished.clone();
    let mut new_faces: Vec<FacePatchSpec> = Vec::new();
    for (side, set, map, springs) in [(0, &a_faces, &to_a, &sa), (1, &b_faces, &to_b, &sb)] {
        if let Some(patch) = beyond[side] {
            // The patch beyond the seam: its run of vertices shared with the
            // consumed strip gives way to the spring rail.
            let f = &faces[patch];
            removed.insert(patch);
            let shared = |x: usize| {
                set.iter().any(|&fi| faces[fi].outer.contains(&x)) || consumed.contains(&x)
            };
            let m = f.outer.len();
            let Some(start) = (0..m).find(|&i| !shared(f.outer[i]) && shared(f.outer[(i + 1) % m]))
            else {
                return Err(blend_refusal("seam patch shares no run with the strip"));
            };
            let rotated: Vec<usize> = (0..m).map(|i| f.outer[(start + 1 + i) % m]).collect();
            let run_len = rotated.iter().take_while(|&&x| shared(x)).count();
            if rotated[run_len..].iter().any(|&x| shared(x)) {
                return Err(blend_refusal("seam patch shares two runs with the strip"));
            }
            // The rail runs from the station at the end face the run starts on.
            let first_end = rotated
                .iter()
                .take(run_len)
                .find_map(|&x| {
                    end_faces.iter().find_map(|(e, fs)| {
                        fs.iter()
                            .any(|&fi| faces[fi].outer.contains(&x))
                            .then_some(*e)
                    })
                })
                .ok_or_else(|| blend_refusal("seam run touches no end face"))?;
            let rail: Vec<usize> = if first_end == 0 {
                springs.clone()
            } else {
                springs.iter().rev().copied().collect()
            };
            let mut outer: Vec<usize> = rail.clone();
            outer.extend(rotated[run_len..].iter().copied());
            let net = net_of(&f.carrier)
                .filter(|net| net.loop_uv().len() == m)
                .ok_or_else(|| blend_refusal("seam patch has no chart"))?;
            let uv_of = |x: usize| -> Option<[f64; 2]> {
                match f.outer.iter().position(|&y| y == x) {
                    Some(i) => Some(net.loop_uv()[i]),
                    None => invert_on_net(net, pool[x], net.loop_uv()[(start + 1) % m]),
                }
            };
            let uv: Vec<[f64; 2]> = outer
                .iter()
                .map(|&x| uv_of(x))
                .collect::<Option<_>>()
                .ok_or_else(|| blend_refusal("spring point leaves its support's chart"))?;
            if signed_area(net.loop_uv()) * signed_area(&uv) <= 0.0 || self_intersects(&uv) {
                return Err(blend_refusal(
                    "fillet consumes past its support face's boundary",
                ));
            }
            let renet = with_loop(net, uv)
                .ok_or_else(|| blend_refusal("support net rejected its new loop"))?;
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: with_net(&f.carrier, renet),
                outer,
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
            continue;
        }
        for &fi in set {
            let f = &faces[fi];
            removed.insert(fi);
            let kept: Vec<usize> = (0..f.outer.len())
                .filter(|&k| !consumed.contains(&f.outer[k]))
                .collect();
            let outer: Vec<usize> = kept
                .iter()
                .map(|&k| map.get(&f.outer[k]).copied().unwrap_or(f.outer[k]))
                .collect();
            let holes: Vec<Vec<usize>> = f
                .holes
                .iter()
                .map(|h| {
                    h.iter()
                        .filter(|v| !consumed.contains(v))
                        .map(|v| map.get(v).copied().unwrap_or(*v))
                        .collect()
                })
                .collect();
            let carrier = match net_of(&f.carrier) {
                Some(net) if net.loop_uv().len() == f.outer.len() && f.holes.is_empty() => {
                    let mut uv = Vec::with_capacity(outer.len());
                    for (&k, &v) in kept.iter().zip(outer.iter()) {
                        if v == f.outer[k] {
                            uv.push(net.loop_uv()[k]);
                        } else {
                            uv.push(invert_on_net(net, pool[v], net.loop_uv()[k]).ok_or_else(
                                || blend_refusal("spring point leaves its support's chart"),
                            )?);
                        }
                    }
                    let before = signed_area(net.loop_uv());
                    let after = signed_area(&uv);
                    if before * after <= 0.0 || self_intersects(&uv) {
                        return Err(blend_refusal(
                            "fillet consumes past its support face's boundary",
                        ));
                    }
                    let renet = with_loop(net, uv)
                        .ok_or_else(|| blend_refusal("support net rejected its new loop"))?;
                    with_net(&f.carrier, renet)
                }
                _ => f.carrier.clone(),
            };
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier,
                outer,
                holes,
                provenance: f.provenance,
            });
        }
    }

    // Author the blend patches.
    let blend_gid = hash_authored_face(table.revision(), b"canal_grp", idx as u64);
    let target = CANAL_TARGET * scale_ref.max(1.0);
    let mut sub_n = SUBSTATIONS;
    let mut end_meridian: HashMap<usize, Vec<usize>> = HashMap::new();
    let support_count = new_faces.len();
    let accepted_inserts: BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>>;
    loop {
        let mut inserts: BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>> = BTreeMap::new();
        let mut agreement = 0.0_f64;
        let per_patch = (SECTIONS_PER_PATCH / sub_n).clamp(1, STATIONS_PER_PATCH);
        let chunks = segs.div_ceil(per_patch).max(4.min(segs)).min(segs);
        // A closed run starts at a primitive seam, which sits on a symmetry
        // plane of the part; patch boundaries are offset half a patch from it
        // so they do not lie in the planes a later cut most often uses.
        // `LOOK_CANAL_ON_SEAMS=1` keeps them on the seams.
        let offset = if closed && !super::diag::on("LOOK_CANAL_ON_SEAMS") {
            segs / (2 * chunks)
        } else {
            0
        };
        let bounds: Vec<usize> = (0..=chunks).map(|c| offset + c * segs / chunks).collect();
        let mut meridians: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut meridian_params: HashMap<usize, Vec<f64>> = HashMap::new();
        for &bk in &bounds {
            let k = bk % n;
            if meridians.contains_key(&k) {
                continue;
            }
            let mut ids = Vec::with_capacity(ARC_CHORDS - 1);
            let mut params = Vec::with_capacity(ARC_CHORDS - 1);
            for j in 1..ARC_CHORDS {
                let (p, param) = section
                    .section_point(&stations[k], j, ARC_CHORDS)
                    .ok_or_else(|| blend_refusal("blend arc is degenerate or reflex"))?;
                ids.push(pool.len());
                pool.push(p);
                params.push(param);
            }
            meridians.insert(k, ids);
            meridian_params.insert(k, params);
        }

        let mids = inner_stations(sub_n)?;
        let mut deviation = 0.0_f64;
        let mut blend_faces = Vec::with_capacity(chunks);
        for ci in 0..chunks {
            let (i0, i1) = (bounds[ci], bounds[ci + 1]);
            let idxs: Vec<usize> = (i0..=i1).map(|k| k % n).collect();
            let mut dense: Vec<&Station> = Vec::new();
            for (j, &k) in idxs.iter().enumerate() {
                dense.push(&stations[k]);
                if j + 1 < idxs.len() {
                    dense.extend(mids[k].iter());
                }
            }
            let arcs: Vec<[[f64; 4]; 3]> = dense
                .iter()
                .map(|st| section.arc(st))
                .collect::<Option<_>>()
                .ok_or_else(|| blend_refusal("blend arc is degenerate or reflex"))?;
            let centers: Vec<[f64; 3]> = dense.iter().map(|st| st.center).collect();
            let (net, params) = canal_net(&arcs, &centers)
                .ok_or_else(|| blend_refusal("canal interpolation failed"))?;

            // Midpoint stations measure the between-station deviation.
            for j in 0..dense.len() - 1 {
                let v_mid = 0.5 * (params[j] + params[j + 1]);
                let mid = dense[j];
                for u in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let x = net
                        .eval_uv([u, v_mid])
                        .ok_or_else(|| blend_refusal("canal net evaluation failed"))?;
                    let dev = section
                        .deviation(&fa, &fb, x, u, mid, scale_ref)
                        .ok_or_else(|| blend_refusal("no blend section behind a sample"))?;
                    deviation = deviation.max(dev);
                }
            }

            // An edge shared with a curved support is bounded on both faces
            // by a straight chart segment; it is subdivided until the two
            // images agree within the identity band.
            for (side_u, springs) in [(0.0, &sa), (1.0, &sb)] {
                for j in 0..idxs.len() - 1 {
                    let (x, y) = (springs[idxs[j]], springs[idxs[j + 1]]);
                    let Some((s0, s1, chart)) = support_chart(&new_faces[..support_count], x, y)
                    else {
                        continue;
                    };
                    // A rail that leaves its support by more than the band
                    // needs finer sections; only the finest pass refuses.
                    let Some((samples, worst)) = agree_shared_edge(
                        &net,
                        side_u,
                        (params[j * sub_n], params[(j + 1) * sub_n]),
                        chart,
                        (s0, s1),
                    ) else {
                        if sub_n >= MAX_SUBSTATIONS {
                            return Err(blend_refusal("shared edge leaves its support's chart"));
                        }
                        deviation = f64::INFINITY;
                        continue;
                    };
                    agreement = agreement.max(worst);
                    if samples.is_empty() {
                        continue;
                    }
                    let ids = samples
                        .into_iter()
                        .map(|sample| {
                            pool.push(sample.point);
                            (pool.len() - 1, sample)
                        })
                        .collect();
                    inserts.insert((x, y), ids);
                }
            }

            let (m0, m1) = (&meridians[&idxs[0]], &meridians[&idxs[idxs.len() - 1]]);
            let (q0, q1) = (
                &meridian_params[&idxs[0]],
                &meridian_params[&idxs[idxs.len() - 1]],
            );
            let mut loop_v = Vec::new();
            let mut loop_uv = Vec::new();
            for j in (0..idxs.len()).rev() {
                loop_v.push(sa[idxs[j]]);
                loop_uv.push([0.0, params[j * sub_n]]);
                if j > 0 {
                    if let Some(run) = inserts.get(&(sa[idxs[j - 1]], sa[idxs[j]])) {
                        for (id, sample) in run.iter().rev() {
                            loop_v.push(*id);
                            loop_uv.push([0.0, sample.v]);
                        }
                    }
                }
            }
            for (j, &v) in m0.iter().enumerate() {
                loop_v.push(v);
                loop_uv.push([q0[j], 0.0]);
            }
            for (j, &k) in idxs.iter().enumerate() {
                loop_v.push(sb[k]);
                loop_uv.push([1.0, params[j * sub_n]]);
                if j + 1 < idxs.len() {
                    if let Some(run) = inserts.get(&(sb[k], sb[idxs[j + 1]])) {
                        for (id, sample) in run {
                            loop_v.push(*id);
                            loop_uv.push([1.0, sample.v]);
                        }
                    }
                }
            }
            for (j, &v) in m1.iter().enumerate().rev() {
                loop_v.push(v);
                loop_uv.push([q1[j], 1.0]);
            }
            let net = with_loop(&net, loop_uv)
                .ok_or_else(|| blend_refusal("canal net rejected its loop"))?;
            blend_faces.push(FacePatchSpec {
                id: hash_authored_face(
                    table.revision(),
                    b"canal",
                    ((idx as u64) << 16) | ci as u64,
                ),
                group_id: blend_gid,
                carrier: FaceCarrier::Rational { net },
                outer: loop_v,
                holes: Vec::new(),
                provenance: None,
            });
        }
        if deviation <= target || sub_n >= MAX_SUBSTATIONS {
            for k in [0, n - 1] {
                if let Some(ids) = meridians.get(&k) {
                    end_meridian.insert(k, ids.clone());
                }
            }
            report.canal_deviation = deviation;
            report.substations = sub_n;
            report.edge_agreement = agreement;
            report.shared_edge_vertices = inserts.values().map(Vec::len).sum();
            accepted_inserts = inserts;
            new_faces.extend(blend_faces);
            break;
        }
        sub_n *= 2;
    }

    // Each support takes the shared edges' inserted vertices, with their
    // chart parameters.
    for spec in new_faces.iter_mut().take(support_count) {
        let chart = net_of(&spec.carrier)
            .filter(|net| net.loop_uv().len() == spec.outer.len())
            .cloned();
        let (outer, uv) = splice_shared_edges(
            &spec.outer,
            chart.as_ref().map(|net| net.loop_uv()),
            &accepted_inserts,
        );
        if outer.len() == spec.outer.len() {
            continue;
        }
        if let (Some(net), Some(uv)) = (chart, uv) {
            let renet = with_loop(&net, uv)
                .ok_or_else(|| blend_refusal("support net rejected its new loop"))?;
            spec.carrier = with_net(&spec.carrier, renet);
        }
        spec.outer = outer;
        spec.holes = spec
            .holes
            .iter()
            .map(|h| splice_shared_edges(h, None, &accepted_inserts).0)
            .collect();
    }

    // An end face takes the end section arc in place of the edge's end
    // vertex, traversed against the blend patch that shares it.
    for (e, fs) in &end_faces {
        let k = *e;
        let lat = end_meridian
            .get(&k)
            .ok_or_else(|| blend_refusal("end section has no meridian"))?;
        let mut arc: Vec<usize> = Vec::with_capacity(lat.len() + 2);
        arc.push(sa[k]);
        arc.extend(lat.iter().copied());
        arc.push(sb[k]);
        if k == 0 {
            arc.reverse();
        }
        let v = ring[k];
        let splice = |lp: &[usize]| -> Vec<usize> {
            lp.iter()
                .filter(|x| !consumed.contains(x))
                .flat_map(|&x| if x == v { arc.clone() } else { vec![x] })
                .collect()
        };
        for &fi in fs {
            let f = &faces[fi];
            if !matches!(f.carrier, FaceCarrier::Plane { .. }) {
                return Err(blend_refusal("open edge must end on a planar face"));
            }
            removed.insert(fi);
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: f.carrier.clone(),
                outer: splice(&f.outer),
                holes: f.holes.iter().map(|h| splice(h)).collect(),
                provenance: f.provenance,
            });
        }
    }

    for face in &new_faces {
        if let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = face.carrier
        {
            super::blend_rewrite::validate_trimmed_planar_face(
                &pool,
                &face.outer,
                &face.holes,
                origin,
                normal,
                u_axis,
                v_axis,
            )?;
        }
    }

    let next = table.replace_faces(pool, &removed, new_faces)?;
    let grade = P2Grade::FloatDecided;
    let residual = report.station_residual.max(report.canal_deviation);
    let witness = |support, springs: Vec<[f64; 3]>| {
        let (lo, hi) = if support <= blend_gid {
            (support, blend_gid)
        } else {
            (blend_gid, support)
        };
        ContactWitness {
            faces: (lo, hi),
            restriction: ContactRestriction::Curve {
                points: springs,
                closed,
            },
            relation: if section.round().is_some() {
                TangentRelation::Tangent
            } else {
                TangentRelation::Transverse
            },
            sidedness: if section.round().is_some() {
                Sidedness::Touching
            } else {
                Sidedness::Unknown
            },
            incidence_grade: grade.clone(),
            relation_grade: grade.clone(),
            residual,
            provenance: WitnessProvenance::BlendSpring,
        }
    };
    let witnesses = vec![
        witness(group_a, stations.iter().map(|s| s.spring_a).collect()),
        witness(group_b, stations.iter().map(|s| s.spring_b).collect()),
    ];
    Ok((next.with_witnesses(witnesses), report))
}

// ---------------------------------------------------------------------------
// Station certification (Krawczyk)
// ---------------------------------------------------------------------------

/// A closed interval with outward-rounded arithmetic.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Iv {
    lo: f64,
    hi: f64,
}

impl Iv {
    const fn point(x: f64) -> Self {
        Self { lo: x, hi: x }
    }
    fn around(x: f64, r: f64) -> Self {
        Self {
            lo: (x - r).next_down(),
            hi: (x + r).next_up(),
        }
    }
    /// A float constant known to within a few ulps (a libm result).
    fn approx(x: f64) -> Self {
        Self {
            lo: x.next_down().next_down(),
            hi: x.next_up().next_up(),
        }
    }
    fn add(self, o: Self) -> Self {
        Self {
            lo: (self.lo + o.lo).next_down(),
            hi: (self.hi + o.hi).next_up(),
        }
    }
    fn sub(self, o: Self) -> Self {
        Self {
            lo: (self.lo - o.hi).next_down(),
            hi: (self.hi - o.lo).next_up(),
        }
    }
    fn mul(self, o: Self) -> Self {
        let c = [
            self.lo * o.lo,
            self.lo * o.hi,
            self.hi * o.lo,
            self.hi * o.hi,
        ];
        Self {
            lo: c.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
            hi: c
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        }
    }
    fn sqr(self) -> Self {
        if self.lo >= 0.0 {
            Self {
                lo: (self.lo * self.lo).next_down(),
                hi: (self.hi * self.hi).next_up(),
            }
        } else if self.hi <= 0.0 {
            Self {
                lo: (self.hi * self.hi).next_down(),
                hi: (self.lo * self.lo).next_up(),
            }
        } else {
            Self {
                lo: 0.0,
                hi: (self.lo * self.lo).max(self.hi * self.hi).next_up(),
            }
        }
    }
    fn sqrt(self) -> Option<Self> {
        (self.lo >= 0.0).then(|| Self {
            lo: self.lo.sqrt().next_down().max(0.0),
            hi: self.hi.sqrt().next_up(),
        })
    }
    fn div(self, o: Self) -> Option<Self> {
        if o.lo <= 0.0 && o.hi >= 0.0 {
            return None;
        }
        let c = [
            self.lo / o.lo,
            self.lo / o.hi,
            self.hi / o.lo,
            self.hi / o.hi,
        ];
        Some(Self {
            lo: c.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
            hi: c
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max)
                .next_up(),
        })
    }
    fn width(self) -> f64 {
        self.hi - self.lo
    }
    fn finite(self) -> bool {
        self.lo.is_finite() && self.hi.is_finite()
    }
}

type Iv3 = [Iv; 3];

fn iv3(p: [f64; 3]) -> Iv3 {
    p.map(Iv::point)
}
fn iv_sub3(a: Iv3, b: Iv3) -> Iv3 {
    [a[0].sub(b[0]), a[1].sub(b[1]), a[2].sub(b[2])]
}
fn iv_add3(a: Iv3, b: Iv3) -> Iv3 {
    [a[0].add(b[0]), a[1].add(b[1]), a[2].add(b[2])]
}
fn iv_dot3(a: Iv3, b: Iv3) -> Iv {
    a[0].mul(b[0]).add(a[1].mul(b[1])).add(a[2].mul(b[2]))
}
fn iv_scale3(a: Iv3, s: Iv) -> Iv3 {
    [a[0].mul(s), a[1].mul(s), a[2].mul(s)]
}
fn iv_norm3(a: Iv3) -> Option<Iv> {
    a[0].sqr().add(a[1].sqr()).add(a[2].sqr()).sqrt()
}

impl Field {
    /// Interval enclosure of the signed distance and its gradient over the
    /// box `x`. `None` for a rational support or a box touching the field's
    /// singular set.
    fn value_grad_iv(&self, x: Iv3) -> Option<(Iv, Iv3)> {
        match *self {
            Self::Nets(_) => None,
            Self::Plane { origin, normal } => {
                let n = iv3(normal);
                Some((iv_dot3(n, iv_sub3(x, iv3(origin))), n))
            }
            Self::Cylinder {
                origin,
                axis,
                radius,
                sign,
            } => {
                let a = iv3(axis);
                let q = iv_sub3(x, iv3(origin));
                let rad = iv_sub3(q, iv_scale3(a, iv_dot3(q, a)));
                let rho = iv_norm3(rad)?;
                let e = [rad[0].div(rho)?, rad[1].div(rho)?, rad[2].div(rho)?];
                let s = Iv::point(sign);
                Some((s.mul(rho.sub(Iv::point(radius))), iv_scale3(e, s)))
            }
            Self::Sphere {
                center,
                radius,
                sign,
            } => {
                let q = iv_sub3(x, iv3(center));
                let rho = iv_norm3(q)?;
                let e = [q[0].div(rho)?, q[1].div(rho)?, q[2].div(rho)?];
                let s = Iv::point(sign);
                Some((s.mul(rho.sub(Iv::point(radius))), iv_scale3(e, s)))
            }
            Self::Cone {
                apex,
                axis,
                half_angle,
                sign,
            } => {
                let a = iv3(axis);
                let q = iv_sub3(x, iv3(apex));
                let h = iv_dot3(q, a);
                let rad = iv_sub3(q, iv_scale3(a, h));
                let rho = iv_norm3(rad)?;
                let e = [rad[0].div(rho)?, rad[1].div(rho)?, rad[2].div(rho)?];
                let (sn, cs) = half_angle.sin_cos();
                let (sn, cs) = (Iv::approx(sn), Iv::approx(cs));
                // The foot must stay on the nappe over the whole box.
                if rho.mul(sn).add(h.mul(cs)).lo <= 0.0 {
                    return None;
                }
                let s = Iv::point(sign);
                let value = s.mul(rho.mul(cs).sub(h.mul(sn)));
                let g = iv_sub3(iv_scale3(e, cs), iv_scale3(a, sn));
                Some((value, iv_scale3(g, s)))
            }
            Self::Torus {
                center,
                axis,
                major,
                minor,
                sign,
            } => {
                let a = iv3(axis);
                let q = iv_sub3(x, iv3(center));
                let h = iv_dot3(q, a);
                let rad = iv_sub3(q, iv_scale3(a, h));
                let rho = iv_norm3(rad)?;
                let e = [rad[0].div(rho)?, rad[1].div(rho)?, rad[2].div(rho)?];
                let w = iv_add3(iv_scale3(e, rho.sub(Iv::point(major))), iv_scale3(a, h));
                let wn = iv_norm3(w)?;
                let g = [w[0].div(wn)?, w[1].div(wn)?, w[2].div(wn)?];
                let s = Iv::point(sign);
                Some((s.mul(wn.sub(Iv::point(minor))), iv_scale3(g, s)))
            }
        }
    }
}

/// A certified station: the box that provably holds the unique centre, and
/// enclosures of both springs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CertifiedStation {
    /// Half-width of the largest centre enclosure axis.
    pub center_radius: f64,
    /// Half-width of the largest spring enclosure axis.
    pub spring_radius: f64,
}

fn inverse3(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let det = dot(m[0], cross(m[1], m[2]));
    if !(det.is_finite() && det.abs() > 1.0e-300) {
        return None;
    }
    let c0 = cross(m[1], m[2]);
    let c1 = cross(m[2], m[0]);
    let c2 = cross(m[0], m[1]);
    // inverse = adj / det, whose columns are the cofactor rows.
    Some([
        [c0[0] / det, c1[0] / det, c2[0] / det],
        [c0[1] / det, c1[1] / det, c2[1] / det],
        [c0[2] / det, c1[2] / det, c2[2] / det],
    ])
}

/// Proves that the station system `f_a(c) = d`, `f_b(c) = d`,
/// `t . (c - v) = 0` has exactly one root in the cube of half-width
/// `radius` about `guess`, by the Krawczyk test
/// `K = c~ - Y F(c~) + (I - Y J(X)) (X - c~)` strictly inside `X`.
pub(crate) fn certify_station(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    t: [f64; 3],
    d: f64,
    guess: [f64; 3],
    radius: f64,
) -> Option<CertifiedStation> {
    let x: Iv3 = [
        Iv::around(guess[0], radius),
        Iv::around(guess[1], radius),
        Iv::around(guess[2], radius),
    ];
    let c = iv3(guess);
    let (fa_c, _) = fa.value_grad_iv(c)?;
    let (fb_c, _) = fb.value_grad_iv(c)?;
    let f_c = [
        fa_c.sub(Iv::point(d)),
        fb_c.sub(Iv::point(d)),
        iv_dot3(iv3(t), iv_sub3(c, iv3(v))),
    ];
    let (_, ga_x) = fa.value_grad_iv(x)?;
    let (_, gb_x) = fb.value_grad_iv(x)?;
    let j_x = [ga_x, gb_x, iv3(t)];
    let (_, ga) = fa.value_grad(guess)?;
    let (_, gb) = fb.value_grad(guess)?;
    let y = inverse3([ga, gb, t])?;
    let dx = iv_sub3(x, c);
    let mut k = [Iv::point(0.0); 3];
    for i in 0..3 {
        // (Y F(c~))_i
        let mut yf = Iv::point(0.0);
        for j in 0..3 {
            yf = yf.add(Iv::point(y[i][j]).mul(f_c[j]));
        }
        // ((I - Y J(X)) (X - c~))_i
        let mut acc = Iv::point(0.0);
        for col in 0..3 {
            let mut yj = Iv::point(0.0);
            for j in 0..3 {
                yj = yj.add(Iv::point(y[i][j]).mul(j_x[j][col]));
            }
            let m = Iv::point(if i == col { 1.0 } else { 0.0 }).sub(yj);
            acc = acc.add(m.mul(dx[col]));
        }
        k[i] = c[i].sub(yf).add(acc);
    }
    if !k.iter().all(|e| e.finite()) {
        return None;
    }
    if !(0..3).all(|i| k[i].lo > x[i].lo && k[i].hi < x[i].hi) {
        return None;
    }
    // Springs s = c - d grad f(c) over the certified box.
    let (_, ga_k) = fa.value_grad_iv(k)?;
    let (_, gb_k) = fb.value_grad_iv(k)?;
    let dd = Iv::point(d);
    let sa = iv_sub3(k, iv_scale3(ga_k, dd));
    let sb = iv_sub3(k, iv_scale3(gb_k, dd));
    let half = |b: Iv3| b.iter().map(|e| 0.5 * e.width()).fold(0.0_f64, f64::max);
    Some(CertifiedStation {
        center_radius: half(k),
        spring_radius: half(sa).max(half(sb)),
    })
}

// ===========================================================================
// C3: Procedural Offset-SSI Fillets, Shared 6×6 Curved Triple Corners
// (`contact3`), Variable-Radius Canals, and Ordered Mixed-Convexity Re-entry
// ===========================================================================

/// C3 procedural fillet & canal layer unifying constant-radius blends, shared
/// three-support curved corners (`contact3`), variable-radius canals, and
/// ordered mixed-convexity re-entry over C0 [`SurfaceDag`], C1 [`ImplicitArc`],
/// and C2 [`constrained_solve`].
pub mod procedural {
    #![deny(clippy::unwrap_used)]
    #![deny(clippy::wildcard_enum_match_arm)]

    use crate::boolean::constrained_solve::{
        solve_three_support_corner_6x6, solve_variable_radius_step_5x4, SolveError,
        ThreeSupportCorner, VariableRadiusState,
    };
    use crate::boolean::implicit_arc::{
        march_procedural_arc, ArcId, ImplicitArc, ImplicitArcError, ProceduralMarchConfig,
    };
    use crate::boolean::proc_geom::{
        AnalyticSurface, ProcGeomRefusal, SurfaceDag, SurfaceDef, SurfaceId,
    };
    use crate::boolean::result_table::{add, cross, dot, norm, normalize, scale, sub};
    use crate::boolean::witness;

    /// Typed refusal reasons for C3 procedural blend construction.
    #[derive(Clone, Debug, PartialEq)]
    pub enum ProceduralBlendError {
        /// Underlying C0 procedural geometry error.
        Surface(ProcGeomRefusal),
        /// Underlying C1 implicit arc error.
        Arc(ImplicitArcError),
        /// Underlying C2 constrained-solver error.
        Solver(SolveError),
        /// Variable-radius envelope condition `|r'(t)| < ||c'(t)||` violated.
        EnvelopeSingularity {
            /// Observed `|λ| = |r'| / ||c'|| >= 1`.
            abs_lambda: f64,
        },
        /// Cross-section contact vectors are collinear or degenerate.
        DegenerateSection,
        /// Invalid blend input parameters.
        InvalidInput(&'static str),
    }

    impl From<ProcGeomRefusal> for ProceduralBlendError {
        fn from(value: ProcGeomRefusal) -> Self {
            Self::Surface(value)
        }
    }

    impl From<ImplicitArcError> for ProceduralBlendError {
        fn from(value: ImplicitArcError) -> Self {
            Self::Arc(value)
        }
    }

    impl From<SolveError> for ProceduralBlendError {
        fn from(value: SolveError) -> Self {
            Self::Solver(value)
        }
    }

    /// One exact rolling-ball cross-section along a constant-radius offset-SSI
    /// spine, with both spring contacts projected from the same 4-D root.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct OffsetBlendStation {
        /// Normalized parameter fraction `s ∈ [0, 1]` along the spine.
        pub fraction: f64,
        /// Converged 4-D parameter root `[u_0, v_0, u_1, v_1]`.
        pub q: [f64; 4],
        /// Rolling-ball center `c = O_0(u_0, v_0) = O_1(u_1, v_1)`.
        pub center: [f64; 3],
        /// Exact contact point on support 0 (`S_0(u_0, v_0)`).
        pub spring_0: [f64; 3],
        /// Exact contact point on support 1 (`S_1(u_1, v_1)`).
        pub spring_1: [f64; 3],
        /// Structural residual `||O_0 - O_1||`.
        pub residual: f64,
    }

    /// Constant-radius rolling-ball blend constructed as ordinary SSI between
    /// two procedural offset surfaces `O_0 = Offset(S_0, σ_0 r)` and
    /// `O_1 = Offset(S_1, σ_1 r)` (§I.3.2).
    #[derive(Clone, Debug, PartialEq)]
    pub struct ConstantRadiusOffsetBlend {
        /// Base support surface IDs `(S_0, S_1)`.
        pub supports: (SurfaceId, SurfaceId),
        /// Interned procedural offset surface IDs `(O_0, O_1)`.
        pub offset_surfaces: (SurfaceId, SurfaceId),
        /// Signed normal offsets `(σ_0 r, σ_1 r)`.
        pub signed_offsets: (f64, f64),
        /// Constant rolling-ball radius `r > 0`.
        pub radius: f64,
        /// Authoritative C1 procedural spine `SSI(O_0, O_1)`.
        pub spine: ImplicitArc,
    }

    impl ConstantRadiusOffsetBlend {
        /// Builds a constant-radius rolling-ball blend directly as `SSI(O_0, O_1)`
        /// inside `dag` from a seed parameter tuple `seed_q = [u_0, v_0, u_1, v_1]`.
        #[allow(clippy::too_many_arguments)]
        pub fn build(
            arc_id: ArcId,
            dag: &mut SurfaceDag,
            supports: (SurfaceId, SurfaceId),
            signs: (f64, f64),
            radius: f64,
            seed_q: [f64; 4],
            direction_sign: f64,
            cfg: &ProceduralMarchConfig,
        ) -> Result<Self, ProceduralBlendError> {
            if !(radius > 0.0 && radius.is_finite()) {
                return Err(ProceduralBlendError::InvalidInput(
                    "fillet radius must be positive",
                ));
            }
            let d0 = signs.0 * radius;
            let d1 = signs.1 * radius;
            // Exact analytic cone offsetting shifts the cone apex along its axis
            // by `-s * d / sin(α)`, which shifts the slant coordinate `v` of the
            // corresponding offset point by `+s * d / tan(α)`. Map base-surface
            // seeds into the specialized offset chart before marching.
            let mut offset_seed = seed_q;
            if let SurfaceDef::Analytic(AnalyticSurface::Cone {
                half_angle,
                outward_radial,
                ..
            }) = dag.get(supports.0)?
            {
                let s = if *outward_radial { 1.0 } else { -1.0 };
                offset_seed[1] += s * d0 / half_angle.tan();
            }
            if let SurfaceDef::Analytic(AnalyticSurface::Cone {
                half_angle,
                outward_radial,
                ..
            }) = dag.get(supports.1)?
            {
                let s = if *outward_radial { 1.0 } else { -1.0 };
                offset_seed[3] += s * d1 / half_angle.tan();
            }
            let o0 = dag.add_offset(supports.0, d0, true)?;
            let o1 = dag.add_offset(supports.1, d1, true)?;
            let spine =
                march_procedural_arc(arc_id, dag, o0, o1, offset_seed, direction_sign, cfg)?;
            witness::event("c3", "offset_ssi_blends_built");
            Ok(Self {
                supports,
                offset_surfaces: (o0, o1),
                signed_offsets: (d0, d1),
                radius,
                spine,
            })
        }

        /// Evaluates the exact rolling-ball center and both structural spring
        /// contacts at fraction `s ∈ [0, 1]` from one converged 4-D root `q(s)`.
        pub fn eval_station(
            &self,
            dag: &SurfaceDag,
            s: f64,
            tol: f64,
        ) -> Result<OffsetBlendStation, ProceduralBlendError> {
            let ev = self.spine.eval_at_fraction(dag, s, tol)?;
            // Project springs along the exact offset-surface normals (`c - d_i n_i`),
            // which is parameterization-invariant even when an analytic offset
            // (such as `Cone::exact_offset`) shifts its ruling parameter.
            let j_o0 = dag.eval_jet1(self.offset_surfaces.0, [ev.q[0], ev.q[1]])?;
            let j_o1 = dag.eval_jet1(self.offset_surfaces.1, [ev.q[2], ev.q[3]])?;
            let spring_0 = sub(ev.point, scale(j_o0.normal, self.signed_offsets.0));
            let spring_1 = sub(ev.point, scale(j_o1.normal, self.signed_offsets.1));
            Ok(OffsetBlendStation {
                fraction: s,
                q: ev.q,
                center: ev.point,
                spring_0,
                spring_1,
                residual: ev.residual,
            })
        }
    }

    /// One exact circular characteristic arc bounding a spherical three-support
    /// corner patch where one pairwise canal terminates at the shared corner center.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct CharacteristicArc {
        /// Pair of support indices `(i, j)` in `0..3` whose canal meets the corner here.
        pub support_pair: (usize, usize),
        /// Center of the characteristic circle (coincides with the rolling-ball center `c`).
        pub circle_center: [f64; 3],
        /// Radius of the characteristic circle (`== corner radius` for constant radius).
        pub circle_radius: f64,
        /// Exact contact point on support `i`.
        pub start_contact: [f64; 3],
        /// Exact contact point on support `j`.
        pub end_contact: [f64; 3],
        /// Unit plane normal of the characteristic circle.
        pub plane_normal: [f64; 3],
        /// Angular span of the minor arc in radians (`∈ (0, π)`).
        pub span_angle: f64,
    }

    impl CharacteristicArc {
        /// Evaluates a point along the exact circular arc at fraction `t ∈ [0, 1]`.
        pub fn eval(&self, t: f64) -> [f64; 3] {
            let r0 = sub(self.start_contact, self.circle_center);
            let u = normalize(r0).unwrap_or([1.0, 0.0, 0.0]);
            let v = cross(self.plane_normal, u);
            let ang = t * self.span_angle;
            let (sa, ca) = ang.sin_cos();
            add(
                self.circle_center,
                scale(add(scale(u, ca), scale(v, sa)), self.circle_radius),
            )
        }
    }

    /// Shared three-support curved corner (`contact3`, §I.3.2):
    /// solves the coupled `6 × 6` system ONCE, derives the exact 3 pairwise
    /// spine corner-incidence seeds `q_ij` (inherited by all 3 spines without
    /// post-hoc vertex reconciliation), and builds all 3 exact characteristic
    /// circular boundary arcs of the spherical corner patch.
    #[derive(Clone, Debug, PartialEq)]
    pub struct CurvedTripleCorner {
        /// The three support surface IDs `[S_0, S_1, S_2]`.
        pub supports: [SurfaceId; 3],
        /// Signed offset directions `[σ_0, σ_1, σ_2]`.
        pub signs: [f64; 3],
        /// Converged `6 × 6` corner solution (`center`, `contacts`, `uvs`, `radius`).
        pub corner: ThreeSupportCorner,
        /// Exact inherited 4-D incidence seeds for the three pairwise spines
        /// `[(S_0, S_1), (S_1, S_2), (S_2, S_0)]`.
        pub inherited_spine_seeds: [[f64; 4]; 3],
        /// Three exact characteristic circular arcs bounding the spherical patch.
        pub boundary_arcs: [CharacteristicArc; 3],
    }

    impl CurvedTripleCorner {
        /// Solves the shared `6 × 6` three-support corner and constructs its
        /// inherited pairwise spine seeds and exact characteristic circles.
        pub fn build(
            dag: &SurfaceDag,
            supports: [SurfaceId; 3],
            signs: [f64; 3],
            radius: f64,
            uv_init: [[f64; 2]; 3],
            tol: f64,
        ) -> Result<Self, ProceduralBlendError> {
            let corner =
                solve_three_support_corner_6x6(dag, supports, signs, radius, uv_init, tol)?;
            let pairs = [(0usize, 1usize), (1, 2), (2, 0)];
            let inherited_spine_seeds = [
                [
                    corner.uvs[0][0],
                    corner.uvs[0][1],
                    corner.uvs[1][0],
                    corner.uvs[1][1],
                ],
                [
                    corner.uvs[1][0],
                    corner.uvs[1][1],
                    corner.uvs[2][0],
                    corner.uvs[2][1],
                ],
                [
                    corner.uvs[2][0],
                    corner.uvs[2][1],
                    corner.uvs[0][0],
                    corner.uvs[0][1],
                ],
            ];
            let mut arcs = [CharacteristicArc {
                support_pair: (0, 1),
                circle_center: corner.center,
                circle_radius: radius,
                start_contact: corner.contacts[0],
                end_contact: corner.contacts[1],
                plane_normal: [0.0, 0.0, 1.0],
                span_angle: 0.0,
            }; 3];

            for (idx, &(i, j)) in pairs.iter().enumerate() {
                let ri = sub(corner.contacts[i], corner.center);
                let rj = sub(corner.contacts[j], corner.center);
                let ui = normalize(ri).ok_or(ProceduralBlendError::DegenerateSection)?;
                let uj = normalize(rj).ok_or(ProceduralBlendError::DegenerateSection)?;
                let axis =
                    normalize(cross(ui, uj)).ok_or(ProceduralBlendError::DegenerateSection)?;
                let span_angle = dot(ui, uj).clamp(-1.0, 1.0).acos();
                arcs[idx] = CharacteristicArc {
                    support_pair: (i, j),
                    circle_center: corner.center,
                    circle_radius: radius,
                    start_contact: corner.contacts[i],
                    end_contact: corner.contacts[j],
                    plane_normal: axis,
                    span_angle,
                };
            }

            witness::event("c3", "contact3_corners_built");
            Ok(Self {
                supports,
                signs,
                corner,
                inherited_spine_seeds,
                boundary_arcs: arcs,
            })
        }
    }

    /// One exact characteristic-circle cross-section of a variable-radius canal
    /// constructed directly from the two support contact vectors without
    /// arc-length parameterization or global RMF transport (§I.3.2):
    /// `X(t, θ) = c(t) - r(t) λ T + r(t) √(1 - λ²) e(t, θ)`.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct VariableCanalSection {
        /// Converged `5 × 4` station state `[u_0, v_0, u_1, v_1, r]`.
        pub state: VariableRadiusState,
        /// Characteristic circle center `c - r λ T`.
        pub circle_center: [f64; 3],
        /// Characteristic circle radius `r √(1 - λ²)`.
        pub circle_radius: f64,
        /// Envelope slope `λ = r'(t) / ||c'(t)||` (`|λ| < 1`).
        pub lambda: f64,
        /// Unit spine tangent `T = c'(t) / ||c'(t)||`.
        pub spine_tangent: [f64; 3],
        /// Unit vector in the characteristic circle plane toward contact 0.
        pub e0: [f64; 3],
        /// Second orthonormal basis vector in the characteristic circle plane (`T × e0` signed toward contact 1).
        pub e1: [f64; 3],
        /// Angular span from contact 0 to contact 1 along the characteristic circle.
        pub span_angle: f64,
    }

    impl VariableCanalSection {
        /// Evaluates a point on this variable-radius canal cross-section at
        /// fraction `v ∈ [0, 1]` (`v = 0` hits `contact_left`, `v = 1` hits `contact_right`!).
        pub fn eval_arc(&self, v: f64) -> [f64; 3] {
            let ang = v * self.span_angle;
            let (sa, ca) = ang.sin_cos();
            let dir = add(scale(self.e0, ca), scale(self.e1, sa));
            add(self.circle_center, scale(dir, self.circle_radius))
        }
    }

    /// Builds an ordered chain of exact variable-radius canal cross-sections
    /// over `(left, right)` in `dag` using C2's `5 × 4` station solver and the
    /// direct contact-vector characteristic circle formula (zero arc-length
    /// quadrature, zero RMF transport).
    #[allow(clippy::too_many_arguments)]
    pub fn build_variable_radius_canal<L>(
        dag: &SurfaceDag,
        left: SurfaceId,
        right: SurfaceId,
        signs: (f64, f64),
        fixed_idx: usize,
        t_values: &[f64],
        initial_state: [f64; 5],
        radius_law: L,
        tol: f64,
    ) -> Result<Vec<VariableCanalSection>, ProceduralBlendError>
    where
        L: Fn([f64; 5]) -> (f64, [f64; 5]),
    {
        if t_values.is_empty() {
            return Err(ProceduralBlendError::InvalidInput("empty station schedule"));
        }
        let mut sections = Vec::with_capacity(t_values.len());
        let mut guess = initial_state;
        for &t in t_values {
            guess[fixed_idx] = t;
            let st = solve_variable_radius_step_5x4(
                dag,
                left,
                right,
                signs.0,
                signs.1,
                fixed_idx,
                guess,
                &radius_law,
                tol,
            )?;
            // Compute c'(t) = d(O_0)/dt = (S_0,u + σ_0 r n_u) u0' + (S_0,v + σ_0 r n_v) v0' + σ_0 r' n_0.
            let j0 = dag.eval_jet2(left, [st.state[0], st.state[1]])?;
            let r = st.state[4];
            let r_prime = st.deriv[4];
            let do0_du = add(j0.du, scale(j0.normal_u, signs.0 * r));
            let do0_dv = add(j0.dv, scale(j0.normal_v, signs.0 * r));
            let c_prime = add(
                add(scale(do0_du, st.deriv[0]), scale(do0_dv, st.deriv[1])),
                scale(j0.normal, signs.0 * r_prime),
            );
            let speed = norm(c_prime);
            if !(speed > 1.0e-12 && speed.is_finite()) {
                return Err(ProceduralBlendError::DegenerateSection);
            }
            let spine_tangent = scale(c_prime, 1.0 / speed);
            let lambda = r_prime / speed;
            if !(lambda.abs() < 1.0 - 1.0e-6) {
                return Err(ProceduralBlendError::EnvelopeSingularity {
                    abs_lambda: lambda.abs(),
                });
            }
            let circle_center = sub(st.center, scale(spine_tangent, r * lambda));
            let circle_radius = r * (1.0 - lambda * lambda).sqrt();
            let v0 = sub(st.contact_left, circle_center);
            let v1 = sub(st.contact_right, circle_center);
            // Project cleanly onto the plane perpendicular to spine_tangent.
            let v0_p = sub(v0, scale(spine_tangent, dot(v0, spine_tangent)));
            let v1_p = sub(v1, scale(spine_tangent, dot(v1, spine_tangent)));
            let e0 = normalize(v0_p).ok_or(ProceduralBlendError::DegenerateSection)?;
            let e1_raw = sub(v1_p, scale(e0, dot(v1_p, e0)));
            let e1 = normalize(e1_raw).ok_or(ProceduralBlendError::DegenerateSection)?;
            let u1 = normalize(v1_p).ok_or(ProceduralBlendError::DegenerateSection)?;
            let span_angle = dot(e1, u1).atan2(dot(e0, u1)).abs();

            sections.push(VariableCanalSection {
                state: st,
                circle_center,
                circle_radius,
                lambda,
                spine_tangent,
                e0,
                e1,
                span_angle,
            });
            guess = st.state;
        }
        witness::event("c3", "variable_canals_built");
        Ok(sections)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::boolean::proc_geom::{AnalyticSurface, CanalDef, CubicCurve3, RadiusLaw};

        #[test]
        fn constant_radius_offset_ssi_fillet_springs_agree_structurally() {
            let mut dag = SurfaceDag::new();
            // Horizontal plane z = 0 (outward +z) meeting vertical cylinder R = 10 (outward radial)
            // -> concave boss-root fillet of radius r = 2 has exact offset SSI circle of radius 12 at z = 2.
            let pl = dag.add_analytic(AnalyticSurface::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
            });
            let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
                radius: 10.0,
                outward_radial: true,
            });
            let cfg = ProceduralMarchConfig {
                step_length: 2.0,
                max_steps: 64,
                newton_tol: 1.0e-12,
                left_domain: None,
                right_domain: None,
            };
            let blend = ConstantRadiusOffsetBlend::build(
                ArcId(30),
                &mut dag,
                (pl, cyl),
                (1.0, 1.0),
                2.0,
                [12.0, 0.0, 0.0, 2.0],
                1.0,
                &cfg,
            )
            .expect("offset SSI blend");
            assert!(blend.spine.is_closed_loop());
            for s in [0.0, 0.25, 0.5, 0.75] {
                let st = blend.eval_station(&dag, s, 1.0e-12).expect("station");
                assert!(st.residual < 1.0e-11);
                assert!((norm(sub(st.center, st.spring_0)) - 2.0).abs() < 1.0e-11);
                assert!((norm(sub(st.center, st.spring_1)) - 2.0).abs() < 1.0e-11);
                assert!(st.spring_0[2].abs() < 1.0e-11, "spring on plane z=0");
                let rho1 = st.spring_1[0].hypot(st.spring_1[1]);
                assert!((rho1 - 10.0).abs() < 1.0e-11, "spring on cylinder R=10");
            }
        }

        #[test]
        fn curved_triple_corner_contact3_inherits_incidence_into_all_three_spines() {
            let mut dag = SurfaceDag::new();
            let pl_z = dag.add_analytic(AnalyticSurface::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, -1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
            });
            let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
                radius: 10.0,
                outward_radial: true,
            });
            let pl_x = dag.add_analytic(AnalyticSurface::Plane {
                origin: [6.0, 0.0, 0.0],
                normal: [1.0, 0.0, 0.0],
                u_axis: [0.0, 1.0, 0.0],
                v_axis: [0.0, 0.0, 1.0],
            });

            let triple = CurvedTripleCorner::build(
                &dag,
                [pl_z, cyl, pl_x],
                [-1.0, -1.0, -1.0],
                2.0,
                [[4.0, 6.5], [1.0, 2.0], [6.5, 2.0]],
                1.0e-13,
            )
            .expect("contact3 corner");

            // Check every characteristic arc lies on the exact radius-2 sphere around center
            // and meets its incident contacts with zero gap!
            for (idx, arc) in triple.boundary_arcs.iter().enumerate() {
                let p0 = arc.eval(0.0);
                let pm = arc.eval(0.5);
                let p1 = arc.eval(1.0);
                assert!(
                    norm(sub(p0, arc.start_contact)) < 1.0e-11,
                    "arc {idx} start"
                );
                assert!(norm(sub(p1, arc.end_contact)) < 1.0e-11, "arc {idx} end");
                assert!(
                    (norm(sub(pm, triple.corner.center)) - 2.0).abs() < 1.0e-11,
                    "arc {idx} mid off sphere"
                );
            }

            // Inherited seed for (pl_z, cyl) starts a pairwise offset-SSI blend at the EXACT corner center!
            let cfg = ProceduralMarchConfig {
                step_length: 0.5,
                max_steps: 4,
                newton_tol: 1.0e-12,
                left_domain: None,
                right_domain: None,
            };
            let spine01 = ConstantRadiusOffsetBlend::build(
                ArcId(31),
                &mut dag,
                (pl_z, cyl),
                (-1.0, -1.0),
                2.0,
                triple.inherited_spine_seeds[0],
                1.0,
                &cfg,
            )
            .expect("inherited spine 0-1");
            let st0 = spine01.eval_station(&dag, 0.0, 1.0e-12).expect("s=0");
            assert!(norm(sub(st0.center, triple.corner.center)) < 1.0e-11);
            assert!(norm(sub(st0.spring_0, triple.corner.contacts[0])) < 1.0e-11);
            assert!(norm(sub(st0.spring_1, triple.corner.contacts[1])) < 1.0e-11);
        }

        #[test]
        fn variable_radius_canal_hits_exact_contacts_and_refuses_envelope_singularity() {
            let mut dag = SurfaceDag::new();
            let pl = dag.add_analytic(AnalyticSurface::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
            });
            let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
                radius: 10.0,
                outward_radial: true,
            });
            // Smooth variable radius r(u) = 1.0 + 0.4 * u along u ∈ [0.0, 1.0].
            let ts = [0.0, 0.25, 0.5, 0.75, 1.0];
            let sections = build_variable_radius_canal(
                &dag,
                pl,
                cyl,
                (1.0, 1.0),
                2,
                &ts,
                [11.0, 0.0, 0.0, 1.0, 1.0],
                |s| (s[4] - (1.0 + 0.4 * s[2]), [0.0, 0.0, -0.4, 0.0, 1.0]),
                1.0e-12,
            )
            .expect("variable canal");
            assert_eq!(sections.len(), 5);
            for sec in &sections {
                // Both ends of the characteristic circle arc MUST hit the exact support contacts!
                let p0 = sec.eval_arc(0.0);
                let p1 = sec.eval_arc(1.0);
                let pm = sec.eval_arc(0.5);
                assert!(
                    norm(sub(p0, sec.state.contact_left)) < 1.0e-10,
                    "left contact mismatch"
                );
                assert!(
                    norm(sub(p1, sec.state.contact_right)) < 1.0e-10,
                    "right contact mismatch"
                );
                // Midpoint lies on the rolling sphere of radius r(t) centered at c(t)!
                assert!((norm(sub(pm, sec.state.center)) - sec.state.state[4]).abs() < 1.0e-10);
            }
        }

        #[test]
        fn ordered_mixed_convex_concave_reentry_on_procedural_canal() {
            let mut dag = SurfaceDag::new();
            // First blend: convex fillet canal along X with R = 2.0 (outward_radial = true).
            let canal1 = dag.add_canal(CanalDef {
                spine: CubicCurve3 {
                    ctrl: [
                        [0.0, 0.0, 0.0],
                        [3.0, 0.0, 0.0],
                        [6.0, 0.0, 0.0],
                        [9.0, 0.0, 0.0],
                    ],
                },
                radius: RadiusLaw::Constant(2.0),
                ref_dir: [0.0, 0.0, 1.0],
                outward_radial: true,
            });
            // Intersecting planar wall at y = 0 (outward +y): apply a SECOND concave blend
            // of radius r2 = 0.5 directly between procedural `canal1` (+0.5) and `wall` (+0.5)!
            let wall = dag.add_analytic(AnalyticSurface::Plane {
                origin: [0.0, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 0.0, 1.0],
            });
            // On canal1 (radius 2 along X, ref_dir = +Z => v=0 is +Z, v=-pi/2 is +Y since e2 = T × e1 = X × Z = -Y):
            // Wait: e2 = (1,0,0) × (0,0,1) = (0,-1,0), so v = -pi/2 gives (0, +2, 0), outward normal (0, +1, 0).
            // Offset canal1 by +0.5 gives cylinder R = 2.5; offset wall by +0.5 gives y = 0.5 ->
            // sin(-v) = 0.5 / 2.5 = 0.2 => v = -asin(0.2), z = 2.5 * cos(v) = sqrt(6.0).
            let v_seed = -(0.2_f64.asin());
            let z_seed = 6.0_f64.sqrt();
            let cfg = ProceduralMarchConfig {
                step_length: 1.0,
                max_steps: 4,
                newton_tol: 1.0e-9,
                left_domain: None,
                right_domain: None,
            };
            let blend2 = ConstantRadiusOffsetBlend::build(
                ArcId(32),
                &mut dag,
                (canal1, wall),
                (1.0, 1.0),
                0.5,
                [0.2, v_seed, 1.8, z_seed],
                1.0,
                &cfg,
            )
            .expect("second ordered blend on procedural canal");
            let st = blend2.eval_station(&dag, 0.5, 1.0e-9).expect("mid");
            assert!(st.residual < 1.0e-8);
            assert!((norm(sub(st.center, st.spring_0)) - 0.5).abs() < 1.0e-7);
            assert!((norm(sub(st.center, st.spring_1)) - 0.5).abs() < 1.0e-7);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_cylinder_station_matches_the_torus_closed_form() {
        // Boss of radius 2 on the plane z = 0 (material below the plane and
        // inside the cylinder above): concave root, ball outside.
        let plane = Field::Plane {
            origin: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
        };
        let cyl = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 2.0,
            sign: 1.0,
        };
        let r = 0.5;
        let st =
            solve_station(&plane, &cyl, [2.0, 0.0, 0.0], [0.0, 1.0, 0.0], r, 1.0).expect("station");
        assert!(norm(sub(st.center, [2.5, 0.0, 0.5])) < 1e-14);
        assert!(norm(sub(st.spring_a, [2.5, 0.0, 0.0])) < 1e-14);
        assert!(norm(sub(st.spring_b, [2.0, 0.0, 0.5])) < 1e-14);
    }

    #[test]
    fn crossing_cylinders_station_lies_on_both_offsets() {
        let a = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            radius: 3.0,
            sign: 1.0,
        };
        let b = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 1.5,
            sign: 1.0,
        };
        let ang: f64 = 0.7;
        let (x, y) = (1.5 * ang.cos(), 1.5 * ang.sin());
        let z = (9.0 - x * x).sqrt();
        let v = [x, y, z];
        // Tangent of the intersection: cross of the two normals.
        let t = normalize(cross(
            a.value_grad(v).expect("a").1,
            b.value_grad(v).expect("b").1,
        ))
        .expect("t");
        let r = 0.4;
        let st = solve_station(&a, &b, v, t, r, 3.0).expect("station");
        assert!((a.value_grad(st.center).expect("a").0 - r).abs() < 1e-12);
        assert!((b.value_grad(st.center).expect("b").0 - r).abs() < 1e-12);
        assert!(a.value_grad(st.spring_a).expect("a").0.abs() < 1e-12);
        assert!(b.value_grad(st.spring_b).expect("b").0.abs() < 1e-12);
        assert!((norm(sub(st.spring_a, st.center)) - r).abs() < 1e-12);
    }

    #[test]
    fn cone_and_torus_fields_are_signed_distances() {
        let alpha: f64 = 0.5;
        let cone = Field::Cone {
            apex: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            half_angle: alpha,
            sign: 1.0,
        };
        // A point on the cone, pushed out along the normal by 0.3.
        let p = [2.0 * alpha.tan(), 0.0, 2.0];
        let (v0, g) = cone.value_grad(p).expect("on cone");
        assert!(v0.abs() < 1e-14);
        let (v1, _) = cone.value_grad(add(p, scale(g, 0.3))).expect("off");
        assert!((v1 - 0.3).abs() < 1e-14);
        let torus = Field::Torus {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            major: 3.0,
            minor: 1.0,
            sign: 1.0,
        };
        let (v, _) = torus.value_grad([4.5, 0.0, 0.0]).expect("torus");
        assert!((v - 0.5).abs() < 1e-14);
    }

    #[test]
    fn homogeneous_interpolation_reproduces_station_arcs() {
        let st = |z: f64, w: f64| Station {
            center: [0.0, 0.0, z],
            spring_a: [w, 0.0, z],
            spring_b: [0.0, w, z],
            residual: 0.0,
        };
        let stations: Vec<Station> = (0..6).map(|k| st(k as f64, 1.0)).collect();
        let arcs: Vec<_> = stations
            .iter()
            .map(|s| station_arc(s, 1.0).expect("arc"))
            .collect();
        let centers: Vec<_> = stations.iter().map(|s| s.center).collect();
        let (net, params) = canal_net(&arcs, &centers).expect("net");
        for (k, &v) in params.iter().enumerate() {
            for j in 0..=10 {
                let x = net.eval_uv([j as f64 / 10.0, v]).expect("eval");
                let rel = sub(x, [0.0, 0.0, k as f64]);
                assert!((norm(rel) - 1.0).abs() < 1e-12, "station {k} off the arc");
            }
        }
        // A cylinder quarter is exact between stations too.
        let x = net.eval_uv([0.3, 0.55]).expect("eval");
        assert!(((x[0] * x[0] + x[1] * x[1]).sqrt() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn refined_sections_converge_on_a_circular_rim() {
        let plane = Field::Plane {
            origin: [0.0, 0.0, 6.0],
            normal: [0.0, 0.0, 1.0],
        };
        let cyl = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 4.0,
            sign: 1.0,
        };
        let n = 32;
        let pt = |k: usize| {
            let a = std::f64::consts::TAU * (k % n) as f64 / n as f64;
            [4.0 * a.cos(), 4.0 * a.sin(), 6.0]
        };
        let d = -1.0;
        for sub_n in [3usize, 6, 12, 24] {
            let mut dense = Vec::new();
            for k in 0..3 {
                let t =
                    edge_tangent(&plane, &cyl, pt(k), sub(pt(k + 1), pt(k + n - 1))).expect("t");
                dense.push(solve_station(&plane, &cyl, pt(k), t, d, 6.0).expect("st"));
                if k < 2 {
                    let t0 = edge_tangent(&plane, &cyl, pt(k), [0.0, 1.0, 0.0]).expect("t0");
                    let t1 = edge_tangent(&plane, &cyl, pt(k + 1), t0).expect("t1");
                    let t0 = if dot(t0, sub(pt(k + 1), pt(k))) > 0.0 {
                        t0
                    } else {
                        scale(t0, -1.0)
                    };
                    let t1 = if dot(t1, t0) > 0.0 {
                        t1
                    } else {
                        scale(t1, -1.0)
                    };
                    for j in 1..sub_n {
                        let f = j as f64 / sub_n as f64;
                        let at = add(pt(k), scale(sub(pt(k + 1), pt(k)), f));
                        let t = normalize(add(scale(t0, 1.0 - f), scale(t1, f))).expect("t");
                        dense.push(solve_station(&plane, &cyl, at, t, d, 6.0).expect("inner"));
                    }
                }
            }
            let mut worst_center = 0.0_f64;
            for st in &dense {
                let rho = (st.center[0].powi(2) + st.center[1].powi(2)).sqrt();
                worst_center = worst_center
                    .max((rho - 3.0).abs())
                    .max((st.center[2] - 5.0).abs());
            }
            let arcs: Vec<_> = dense
                .iter()
                .map(|s| station_arc(s, 1.0).expect("arc"))
                .collect();
            let centers: Vec<_> = dense.iter().map(|s| s.center).collect();
            let (net, params) = canal_net(&arcs, &centers).expect("net");
            let mut worst = 0.0_f64;
            for j in 0..dense.len() - 1 {
                let v = 0.5 * (params[j] + params[j + 1]);
                for u in [0.0, 0.5, 1.0] {
                    let x = net.eval_uv([u, v]).expect("x");
                    // Exact torus distance: tube centre circle radius 3 at z = 5.
                    let rho = (x[0] * x[0] + x[1] * x[1]).sqrt();
                    let dev = (((rho - 3.0).powi(2) + (x[2] - 5.0).powi(2)).sqrt() - 1.0).abs();
                    worst = worst.max(dev);
                }
            }
            assert!(worst_center < 1.0e-12);
            let bound = [3.0e-6, 2.0e-7, 2.0e-8, 2.0e-9][[3usize, 6, 12, 24]
                .iter()
                .position(|&s| s == sub_n)
                .unwrap_or(0)];
            assert!(worst < bound, "sub={sub_n} torus_dev={worst:e}");
        }
    }

    #[test]
    fn krawczyk_certifies_a_true_station_and_rejects_a_wrong_box() {
        let a = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            radius: 3.0,
            sign: 1.0,
        };
        let b = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 1.5,
            sign: 1.0,
        };
        let ang: f64 = 0.7;
        let (x, y) = (1.5 * ang.cos(), 1.5 * ang.sin());
        let v = [x, y, (9.0 - x * x).sqrt()];
        let t = edge_tangent(&a, &b, v, [-y, x, 0.0]).expect("t");
        let st = solve_station(&a, &b, v, t, 0.4, 3.0).expect("station");
        let cert = certify_station(&a, &b, v, t, 0.4, st.center, 1.0e-9).expect("certified");
        assert!(cert.center_radius < 1.0e-9 && cert.spring_radius < 1.0e-8);
        // A box that misses the root cannot certify.
        let off = add(st.center, [1.0e-6, 0.0, 0.0]);
        assert!(certify_station(&a, &b, v, t, 0.4, off, 1.0e-9).is_none());
    }

    /// A support carried only by its rational net solves the same station as
    /// the analytic carrier it represents.
    #[test]
    fn net_field_matches_the_analytic_cylinder() {
        // Exact quarter cylinder r = 2 about z, angle 0..pi/2, z in 0..4.
        let w = 0.5_f64.sqrt();
        let ring = [[2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        let mut points = Vec::new();
        for z in [0.0, 4.0] {
            for c in ring {
                points.push([c[0], c[1], z]);
            }
        }
        let weights = vec![1.0, w, 1.0, 1.0, w, 1.0];
        let net = RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            points,
            weights,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .expect("net");
        let nets = Field::from_nets(&[&net]).expect("nets field");
        let cyl = Field::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: 2.0,
            sign: 1.0,
        };
        let plane = Field::Plane {
            origin: [0.0, 0.0, 1.0],
            normal: [0.0, 0.0, -1.0],
        };
        // Signed distances agree off the surface on both sides.
        for x in [[2.5, 0.7, 2.0], [1.4, 1.2, 3.0]] {
            let (a, ga) = nets.value_grad(x).expect("nets");
            let (b, gb) = cyl.value_grad(x).expect("cyl");
            assert!((a - b).abs() < 1e-12, "{a} vs {b}");
            assert!(norm(sub(ga, gb)) < 1e-12);
        }
        let ang: f64 = 0.6;
        let v = [2.0 * ang.cos(), 2.0 * ang.sin(), 1.0];
        let t = [-ang.sin(), ang.cos(), 0.0];
        for d in [0.3, -0.3] {
            let a = solve_station(&nets, &plane, v, t, d, 4.0).expect("nets station");
            let b = solve_station(&cyl, &plane, v, t, d, 4.0).expect("cyl station");
            assert!(norm(sub(a.center, b.center)) < 1e-12);
            assert!(norm(sub(a.spring_a, b.spring_a)) < 1e-12);
            assert!(norm(sub(a.spring_b, b.spring_b)) < 1e-12);
        }
    }
}
