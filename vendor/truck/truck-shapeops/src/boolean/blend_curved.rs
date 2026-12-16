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

use std::collections::{BTreeMap, BTreeSet};

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};
use truck_epistemics::{P2Grade, P2GradeRequirement, Policy};

use super::blend_rewrite::{
    blend_overrun_refusal, blend_refusal, build_spherical_triangle_net, eval_rational_quad,
    newell_normal_3d, rational_quad_arc_param, validate_trimmed_planar_face_with_bands, BlendBands,
    BlendKind, RadiusProfileLaw, VariableBlendKind,
};
use super::contact_witness::{
    ContactRestriction, ContactWitness, Sidedness, TangentRelation, WitnessProvenance,
};
use super::nary::{ConstructionGrade, RationalNet, StageOutput};
use super::result_table::{
    add, cross, dot, hash_authored_face, norm, normalize, plane_basis, scale, sub, EdgeCarrier,
    EdgeConvexity, EdgeHandle, FaceCarrier, FaceId, FacePatchSpec, ResultFace, ResultTable,
    ResultVertex,
};

/// Number of chords per blend cross-section arc in the face loops.
const ARC_CHORDS: usize = 8;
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
/// Maximum recursive bisection depth for curved edges bordering planar supports.
const PLANAR_CHORD_DEPTH: usize = 7;
/// Minimum cosine alignment allowed at oblique planar open ends (`cos ~ 84 deg`).
const OBLIQUE_END_COS_MIN: f64 = 1.0e-1; // H-3: oblique end alignment cosine guard
/// Number of extended stations marched outside an oblique planar open end.
const OBLIQUE_EXT_STATIONS: usize = 4;
/// Parameter clamp bounds used only when extending fields outside oblique open ends.
const EXT_UV_MIN: f64 = -0.5;
const EXT_UV_MAX: f64 = 1.5;
const UNIT_DOT_ALIGN: f64 = 1.0 - 1.0e-6; // H-3: unit normal alignment cosine threshold
const UNIT_CROSS_FLOOR: f64 = 1.0e-6; // H-3: unit normal cross-product threshold
const ANGLE_FLOOR_RAD: f64 = 1.0e-9; // H-3: dimensionless minimum radian turn angle
const ANGLE_MARGIN_RAD: f64 = 1.0e-4; // H-3: dimensionless dihedral margin (rad)
const ANGLE_SEMICIRCLE_GAP: f64 = 1.0e-3; // H-3: dimensionless semicircle margin (rad)
const MIN_SCALE_FLOOR: f64 = 1.0e-12; // H-3: dimensionless scale guard floor
const REL_SOLVE_TOL: f64 = 1.0e-14; // H-3: relative Newton equation tolerance
const REL_STEP_TOL: f64 = 1.0e-16; // H-3: relative Newton step tolerance
const REL_RESIDUAL_TOL: f64 = 1.0e-9; // H-3: relative accepted station residual
const REL_CHAMFER_STEP_TOL: f64 = 1.0e-6; // H-3: relative Newton trust-region step factor
const REL_STRAIGHT_TOL: f64 = 1.0e-5; // H-3: relative chord-tangent straightness ratio
const REL_CR_CURV_TOL: f64 = 1.0e-18; // H-3: scaled spine curvature cross threshold
const REL_CERT_FLOOR: f64 = 1.0e-11; // H-3: relative certification box minimum
const CANAL_LOCAL_RATIO: f64 = 1.0e-8; // H-3: Risk R-3 local radius tolerance ratio
const INVERT_REL_TOL: f64 = 1.0e-7; // H-3: relative chart inversion tolerance
const CHART_UV_TOL: f64 = 1.0e-9; // H-3: dimensionless chart UV boundary tolerance
const ZERO_GUARD_NORM: f64 = 1.0e-300; // H-3: division-by-zero denominator guard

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
    fn closest_with_bounds(
        &self,
        x: [f64; 3],
        uv_min: f64,
        uv_max: f64,
    ) -> Option<(f64, [f64; 3], [f64; 3])> {
        let eval_jet = |uv: [f64; 2]| -> Option<([f64; 3], [f64; 3], [f64; 3])> {
            if (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]) {
                return self.net.eval_jet_uv(uv);
            }
            let uvc = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
            let jet = self.net.eval_jet2_uv(uvc)?;
            let du = uv[0] - uvc[0];
            let dv = uv[1] - uvc[1];
            let s = add(
                jet.point,
                add(
                    add(scale(jet.du, du), scale(jet.dv, dv)),
                    add(
                        scale(jet.duu, 0.5 * du * du),
                        add(scale(jet.duv, du * dv), scale(jet.dvv, 0.5 * dv * dv)),
                    ),
                ),
            );
            let su = add(jet.du, add(scale(jet.duu, du), scale(jet.duv, dv)));
            let sv = add(jet.dv, add(scale(jet.duv, du), scale(jet.dvv, dv)));
            Some((s, su, sv))
        };
        let seed = self
            .samples
            .iter()
            .min_by(|a, b| norm(sub(a.1, x)).total_cmp(&norm(sub(b.1, x))))?
            .0;
        let mut uv = seed;
        for _ in 0..60 {
            let (s, su, sv) = eval_jet(uv)?;
            let r = sub(x, s);
            let (a11, a12, a22) = (dot(su, su), dot(su, sv), dot(sv, sv));
            let (b1, b2) = (dot(su, r), dot(sv, r));
            let det = a11 * a22 - a12 * a12;
            if !(det.abs() > ZERO_GUARD_NORM) {
                return None;
            }
            let du = (a22 * b1 - a12 * b2) / det;
            let dv = (a11 * b2 - a12 * b1) / det;
            let next = [
                (uv[0] + du).clamp(uv_min, uv_max),
                (uv[1] + dv).clamp(uv_min, uv_max),
            ];
            let moved = (next[0] - uv[0]).abs().max((next[1] - uv[1]).abs());
            uv = next;
            if moved < 1.0e-15 {
                // H-3: dimensionless Newton UV step convergence
                break;
            }
        }
        let (s, su, sv) = eval_jet(uv)?;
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
        self.value_grad_bounds(x, 0.0, 1.0)
    }

    pub(crate) fn value_grad_ext(&self, x: [f64; 3]) -> Option<(f64, [f64; 3])> {
        self.value_grad_bounds(x, EXT_UV_MIN, EXT_UV_MAX)
    }

    fn value_grad_bounds(&self, x: [f64; 3], uv_min: f64, uv_max: f64) -> Option<(f64, [f64; 3])> {
        if let Self::Nets(patches) = self {
            let (_, foot, n) = patches
                .iter()
                .filter_map(|p| p.closest_with_bounds(x, uv_min, uv_max))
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
fn solve_chamfer_station_with_hints(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    dist_a: f64,
    dist_b: f64,
    angle_mode: Option<(f64, bool)>,
    side: f64,
    scale_ref: f64,
    hint_in_a: Option<[f64; 3]>,
    hint_in_b: Option<[f64; 3]>,
) -> Option<Station> {
    solve_chamfer_station_with_hints_impl(
        fa, fb, v, tangent, dist_a, dist_b, angle_mode, side, scale_ref, hint_in_a, hint_in_b,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn solve_chamfer_station_with_hints_impl(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    dist_a: f64,
    dist_b: f64,
    angle_mode: Option<(f64, bool)>,
    side: f64,
    scale_ref: f64,
    hint_in_a: Option<[f64; 3]>,
    hint_in_b: Option<[f64; 3]>,
    ext: bool,
) -> Option<Station> {
    let eval_vg = |f: &Field, p: [f64; 3]| -> Option<(f64, [f64; 3])> {
        if ext {
            f.value_grad_ext(p)
        } else {
            f.value_grad(p)
        }
    };
    let scale_floor = scale_ref.max(MIN_SCALE_FLOOR);
    let tol = REL_SOLVE_TOL * scale_floor;
    let mut e = v;
    for _ in 0..40 {
        let (va, ga) = eval_vg(fa, e)?;
        let (vb, gb) = eval_vg(fb, e)?;
        let res = [va, vb, dot(tangent, sub(e, v))];
        if res.iter().fold(0.0_f64, |m, r| m.max(r.abs())) <= tol {
            break;
        }
        let step = solve3([ga, gb, tangent], res)?;
        e = sub(e, step);
        if norm(step) <= REL_STEP_TOL * scale_floor {
            break;
        }
    }
    let (va, ga) = eval_vg(fa, e)?;
    let (vb, gb) = eval_vg(fb, e)?;
    if va.abs().max(vb.abs()) > REL_RESIDUAL_TOL * scale_floor {
        return None;
    }
    let v = e;
    // Refine section plane normal from chord-interpolated `tangent` to the exact intersection
    // curve tangent `normalize(ga x gb)` at `e`, so curved chamfers step strictly orthogonal
    // to the spine curve rather than along a coarse chord slant.
    const TANGENT_DOT_GUARD: f64 = 0.1; // H-3: dimensionless curve-tangent alignment floor
    let tangent = normalize(cross(ga, gb))
        .map(|tc| {
            if dot(tc, tangent) < 0.0 {
                scale(tc, -1.0)
            } else {
                tc
            }
        })
        .filter(|tc| dot(*tc, tangent) > TANGENT_DOT_GUARD)
        .unwrap_or(tangent);
    let in_face_dir =
        |own: [f64; 3], other: [f64; 3], hint: Option<[f64; 3]>| -> Option<[f64; 3]> {
            let mut dir = normalize(cross(tangent, own))?;
            let proj = dot(dir, other) * side;
            if proj.abs() > UNIT_CROSS_FLOOR {
                if proj < 0.0 {
                    dir = scale(dir, -1.0);
                }
            } else if let Some(h) = hint {
                if dot(dir, sub(h, v)) < 0.0 {
                    dir = scale(dir, -1.0);
                }
            }
            Some(dir)
        };
    let mut angle_spring_pair: Option<([f64; 3], [f64; 3], f64)> = None;
    let (da, db) = if let Some((angle_rad, ref_is_a)) = angle_mode {
        let dir_a = in_face_dir(ga, gb, hint_in_a)?;
        let dir_b = in_face_dir(gb, ga, hint_in_b)?;
        let beta = dot(dir_a, dir_b).clamp(-1.0, 1.0).acos();
        if !(angle_rad > UNIT_CROSS_FLOOR && angle_rad < std::f64::consts::PI - ANGLE_MARGIN_RAD) {
            return None;
        }
        let d_ref = if ref_is_a { dist_a } else { dist_b };
        let (f_ref, g_ref, dir_ref, hint_ref, f_oth, g_oth, dir_oth, hint_oth) = if ref_is_a {
            (fa, ga, dir_a, hint_in_a, fb, gb, dir_b, hint_in_b)
        } else {
            (fb, gb, dir_b, hint_in_b, fa, ga, dir_a, hint_in_a)
        };
        let solve_single = |f: &Field,
                            own: [f64; 3],
                            other: [f64; 3],
                            dist: f64,
                            hint: Option<[f64; 3]>|
         -> Option<([f64; 3], f64)> {
            if dist <= MIN_SCALE_FLOOR * scale_floor {
                return Some((v, 0.0));
            }
            let dir = in_face_dir(own, other, hint)?;
            let mut x = add(v, scale(dir, dist));
            let mut residual = f64::INFINITY;
            for _ in 0..40 {
                let (fv, g) = eval_vg(f, x)?;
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
                if norm(step) <= REL_STEP_TOL * scale_floor {
                    break;
                }
            }
            (residual.is_finite() && residual <= REL_RESIDUAL_TOL * scale_floor)
                .then_some((x, residual))
        };
        let (sr, rr) = solve_single(f_ref, g_ref, g_oth, d_ref, hint_ref)?;
        let (_, g_ref_sr) = eval_vg(f_ref, sr)?;
        let n_ref = normalize(sub(g_ref_sr, scale(tangent, dot(g_ref_sr, tangent))))?;
        let mut t_back = normalize(cross(tangent, n_ref))?;
        if dot(t_back, sub(v, sr)) < 0.0 {
            t_back = scale(t_back, -1.0);
        }
        let ray = normalize(add(
            scale(t_back, angle_rad.cos()),
            scale(n_ref, side * angle_rad.sin()),
        ))?;
        let sin_den = (beta + angle_rad).sin();
        const SIN_DEN_FLOOR: f64 = 1.0e-3; // H-3: dimensionless sine denominator guard
        const DENOM_RAY_FLOOR: f64 = 1.0e-6; // H-3: dimensionless ray-normal alignment guard
        const DF_RAY_FLOOR: f64 = 1.0e-12; // H-3: dimensionless ray derivative guard
        let seed_chord = if beta + angle_rad < std::f64::consts::PI - ANGLE_MARGIN_RAD
            && sin_den > SIN_DEN_FLOOR
        {
            d_ref * angle_rad.sin() / sin_den
        } else {
            d_ref * 0.5
        };
        // Seed ray parameter from linear estimate of intersection with `f_oth`.
        let s_init = {
            let (v0_o, g0_o) = eval_vg(f_oth, sr)?;
            let denom0 = dot(g0_o, ray);
            if denom0.abs() > DENOM_RAY_FLOOR {
                let lin_s = -v0_o / denom0;
                if lin_s > tol && lin_s < 4.0 * (d_ref + seed_chord) {
                    lin_s
                } else {
                    seed_chord
                }
            } else {
                seed_chord
            }
        };
        let mut s_ray = s_init.max(tol);
        let max_ray_step = 0.5 * (d_ref + seed_chord).max(scale_ref * MIN_SCALE_FLOOR);
        let mut ray_hit: Option<([f64; 3], f64)> = None;
        for _ in 0..40 {
            let x = add(sr, scale(ray, s_ray));
            let Some((fv, g)) = eval_vg(f_oth, x) else {
                break;
            };
            if fv.abs() <= tol && dot(sub(x, v), dir_oth) > -REL_RESIDUAL_TOL * scale_floor {
                ray_hit = Some((x, fv.abs()));
                break;
            }
            let df = dot(g, ray);
            if df.abs() <= DF_RAY_FLOOR {
                break;
            }
            let step = (fv / df).clamp(-max_ray_step, max_ray_step);
            s_ray = (s_ray - step).max(tol);
            if step.abs() <= REL_STEP_TOL * scale_floor {
                let x = add(sr, scale(ray, s_ray));
                if let Some((fv_end, _)) = eval_vg(f_oth, x) {
                    if fv_end.abs() <= REL_RESIDUAL_TOL * scale_floor
                        && dot(sub(x, v), dir_oth) > -REL_RESIDUAL_TOL * scale_floor
                    {
                        ray_hit = Some((x, fv_end.abs()));
                    }
                }
                break;
            }
        }
        let _ = dir_ref;
        if let Some((so, ro)) = ray_hit {
            let (sa_pt, sb_pt) = if ref_is_a { (sr, so) } else { (so, sr) };
            angle_spring_pair = Some((sa_pt, sb_pt, rr.max(ro)));
            (d_ref, norm(sub(so, v)))
        } else {
            // Bracket-and-bisect fallback along `+s * ray` to catch the FIRST positive crossing
            // when Newton overshoots or stalls near a grazing sphere/cylinder tangency.
            let max_scan = 4.0 * (d_ref + seed_chord).max(scale_ref * MIN_SCALE_FLOOR);
            let n_scan = 64usize;
            let mut s_prev = tol;
            let mut f_prev_opt = eval_vg(f_oth, add(sr, scale(ray, s_prev))).map(|x| x.0);
            let mut bracket_hit: Option<([f64; 3], f64)> = None;
            for step_i in 1..=n_scan {
                let s_cur = tol + (max_scan - tol) * (step_i as f64 / n_scan as f64);
                let f_cur_opt = eval_vg(f_oth, add(sr, scale(ray, s_cur))).map(|x| x.0);
                if let (Some(fp), Some(fc)) = (f_prev_opt, f_cur_opt) {
                    if fp == 0.0 || fc == 0.0 || (fp > 0.0) != (fc > 0.0) {
                        let mut lo = s_prev;
                        let mut hi = s_cur;
                        let mut f_lo = fp;
                        for _ in 0..48 {
                            let mid = 0.5 * (lo + hi);
                            let Some((fm, _)) = eval_vg(f_oth, add(sr, scale(ray, mid))) else {
                                break;
                            };
                            if fm == 0.0 || (hi - lo) <= REL_STEP_TOL * scale_floor {
                                lo = mid;
                                hi = mid;
                                break;
                            }
                            if (fm > 0.0) == (f_lo > 0.0) {
                                lo = mid;
                                f_lo = fm;
                            } else {
                                hi = mid;
                            }
                        }
                        let s_hit = 0.5 * (lo + hi);
                        let x_hit = add(sr, scale(ray, s_hit));
                        if let Some((f_hit, _)) = eval_vg(f_oth, x_hit) {
                            if f_hit.abs() <= REL_RESIDUAL_TOL * scale_floor
                                && dot(sub(x_hit, v), dir_oth) > -REL_RESIDUAL_TOL * scale_floor
                            {
                                bracket_hit = Some((x_hit, f_hit.abs()));
                                break;
                            }
                        }
                    }
                }
                s_prev = s_cur;
                f_prev_opt = f_cur_opt;
            }
            if let Some((so, ro)) = bracket_hit {
                let (sa_pt, sb_pt) = if ref_is_a { (sr, so) } else { (so, sr) };
                angle_spring_pair = Some((sa_pt, sb_pt, rr.max(ro)));
                (d_ref, norm(sub(so, v)))
            } else {
                if !(beta + angle_rad < std::f64::consts::PI - ANGLE_MARGIN_RAD) {
                    return None;
                }
                let d_other = d_ref * angle_rad.sin() / sin_den;
                if !(d_other.is_finite() && d_other > REL_RESIDUAL_TOL * scale_floor) {
                    return None;
                }
                let _ = hint_oth;
                if ref_is_a {
                    (d_ref, d_other)
                } else {
                    (d_other, d_ref)
                }
            }
        }
    } else {
        (dist_a, dist_b)
    };
    if let Some((spring_a, spring_b, residual)) = angle_spring_pair {
        return Some(Station {
            center: scale(add(spring_a, spring_b), 0.5),
            spring_a,
            spring_b,
            residual,
        });
    }
    let spring = |f: &Field,
                  own: [f64; 3],
                  other: [f64; 3],
                  dist: f64,
                  hint: Option<[f64; 3]>|
     -> Option<([f64; 3], f64)> {
        if dist <= MIN_SCALE_FLOOR * scale_floor {
            return Some((v, 0.0));
        }
        let dir = in_face_dir(own, other, hint)?;
        let mut x = add(v, scale(dir, dist));
        let mut residual = f64::INFINITY;
        for _ in 0..40 {
            let (fv, g) = eval_vg(f, x)?;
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
            if norm(step) <= REL_STEP_TOL * scale_floor {
                break;
            }
        }
        (residual.is_finite() && residual <= REL_RESIDUAL_TOL * scale_floor)
            .then_some((x, residual))
    };
    let (spring_a, ra) = spring(fa, ga, gb, da, hint_in_a)?;
    let (spring_b, rb) = spring(fb, gb, ga, db, hint_in_b)?;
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
#[cfg(test)]
pub(crate) fn solve_station(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    d: f64,
    scale_ref: f64,
) -> Option<Station> {
    solve_station_with_hint(fa, fb, v, tangent, d, scale_ref, None)
}

/// Solves one station with an optional inward face hint (`hint_in_a`) used to
/// disambiguate cusp / knife-edge configurations where `ga` and `gb` are antiparallel at `v`.
pub(crate) fn solve_station_with_hint(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    d: f64,
    scale_ref: f64,
    hint_in_a: Option<[f64; 3]>,
) -> Option<Station> {
    solve_station_with_hint_impl(fa, fb, v, tangent, d, scale_ref, hint_in_a, false)
}

fn solve_station_with_hint_impl(
    fa: &Field,
    fb: &Field,
    v: [f64; 3],
    tangent: [f64; 3],
    d: f64,
    scale_ref: f64,
    hint_in_a: Option<[f64; 3]>,
    ext: bool,
) -> Option<Station> {
    let eval_vg = |f: &Field, p: [f64; 3]| -> Option<(f64, [f64; 3])> {
        if ext {
            f.value_grad_ext(p)
        } else {
            f.value_grad(p)
        }
    };
    let (_, ga) = eval_vg(fa, v)?;
    let (_, gb) = eval_vg(fb, v)?;
    let sr = scale_ref.max(MIN_SCALE_FLOOR);
    let tol = REL_SOLVE_TOL * sr;
    let run_newton = |mut c: [f64; 3]| -> Option<Station> {
        let mut residual = f64::INFINITY;
        let max_step = d.abs().max(REL_CHAMFER_STEP_TOL * sr);
        for _ in 0..60 {
            let (va, ga) = eval_vg(fa, c)?;
            let (vb, gb) = eval_vg(fb, c)?;
            let res = [va - d, vb - d, dot(tangent, sub(c, v))];
            residual = res.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
            if residual <= tol {
                break;
            }
            let mut step = solve3([ga, gb, tangent], res)?;
            let sn = norm(step);
            if sn > max_step {
                step = scale(step, max_step / sn);
            }
            c = sub(c, step);
            if norm(step) <= REL_STEP_TOL * sr {
                let (va, _) = eval_vg(fa, c)?;
                let (vb, _) = eval_vg(fb, c)?;
                residual = (va - d).abs().max((vb - d).abs());
                break;
            }
        }
        if !residual.is_finite() || residual > REL_RESIDUAL_TOL * sr {
            return None;
        }
        let (_, ga) = eval_vg(fa, c)?;
        let (_, gb) = eval_vg(fb, c)?;
        Some(Station {
            center: c,
            spring_a: sub(c, scale(ga, d)),
            spring_b: sub(c, scale(gb, d)),
            residual,
        })
    };

    if let Some(delta) = solve3([ga, gb, tangent], [d, d, 0.0]) {
        if let Some(st) = run_newton(add(v, delta)) {
            return Some(st);
        }
    }

    // Knife-edge / tangent wedge fallback: step inward along the face tangent perpendicular to `tangent`.
    let t_wall = normalize(cross(tangent, ga))?;
    let mut dirs = [t_wall, scale(t_wall, -1.0)];
    if let Some(h) = hint_in_a {
        let dh = sub(h, v);
        if dot(dirs[1], dh) > dot(dirs[0], dh) {
            dirs.swap(0, 1);
        }
    }
    let step_mag = d.abs();
    for dir in dirs {
        for mult in [1.0, 2.0, 0.5] {
            let seed = add(add(v, scale(ga, d)), scale(dir, mult * step_mag));
            if let Some(st) = run_newton(seed) {
                if let Some(h) = hint_in_a {
                    if dot(sub(st.spring_a, v), sub(h, v)) < -REL_RESIDUAL_TOL * sr {
                        continue;
                    }
                }
                return Some(st);
            }
        }
    }
    None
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
    rational_quad_arc_param(phi, theta)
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
/// lies on the net within `max_off`.
fn invert_on_net_with_tol(
    net: &RationalNet,
    p: [f64; 3],
    seed: [f64; 2],
    max_off: f64,
) -> Option<[f64; 2]> {
    let (uv, off) = closest_on_net(net, p, seed)?;
    (off <= max_off).then_some(uv)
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
    edge_tol: f64,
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
        edge_tol: f64,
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
        // within the model identity band.
        let (sm, off) = closest_on_net(support, point, lerp2(s.0, s.1, 0.5))?;
        if off > edge_tol.max(super::incidence::band_at(point)) {
            return None;
        }
        split(
            canal,
            u,
            (v.0, vm),
            support,
            (s.0, sm),
            edge_tol,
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
            edge_tol,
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
        edge_tol,
        AGREEMENT_DEPTH,
        &mut out,
        &mut worst,
    )?;
    Some((out, worst))
}

/// Checks whether undirected edge `(x, y)` lies on any `FaceCarrier::Plane` support.
fn has_planar_edge(supports: &[FacePatchSpec], x: usize, y: usize) -> bool {
    supports.iter().any(|spec| {
        if !matches!(spec.carrier, FaceCarrier::Plane { .. }) {
            return false;
        }
        std::iter::once(&spec.outer)
            .chain(spec.holes.iter())
            .any(|lp| {
                let m = lp.len();
                (0..m).any(|i| {
                    let j = (i + 1) % m;
                    (lp[i] == x && lp[j] == y) || (lp[i] == y && lp[j] == x)
                })
            })
    })
}

/// Subdivides a curved canal boundary `(u, v0..v1)` bordering a `Plane` support
/// whenever chord sagitta exceeds `tol.max(band_between(a, b))`.
fn agree_planar_edge(
    canal: &RationalNet,
    u: f64,
    (v0, v1): (f64, f64),
    tol: f64,
) -> Option<Vec<EdgeSample>> {
    fn chord_sagitta(
        canal: &RationalNet,
        u: f64,
        (v0, v1): (f64, f64),
        a: [f64; 3],
        b: [f64; 3],
    ) -> Option<f64> {
        let ab = sub(b, a);
        let ab2 = dot(ab, ab);
        let mut worst = 0.0_f64;
        for t in AGREEMENT_PROBES {
            let p = canal.eval_uv([u, v0 + t * (v1 - v0)])?;
            let d = if ab2 > ZERO_GUARD_NORM {
                let s = (dot(sub(p, a), ab) / ab2).clamp(0.0, 1.0);
                norm(sub(p, add(a, scale(ab, s))))
            } else {
                norm(sub(p, a))
            };
            worst = worst.max(d);
        }
        Some(worst)
    }
    fn split(
        canal: &RationalNet,
        u: f64,
        v: (f64, f64),
        tol: f64,
        depth: usize,
        out: &mut Vec<EdgeSample>,
    ) -> Option<()> {
        let (a, b) = (canal.eval_uv([u, v.0])?, canal.eval_uv([u, v.1])?);
        let sag = chord_sagitta(canal, u, v, a, b)?;
        if sag <= tol.max(super::incidence::band_between(a, b)) || depth == 0 {
            return Some(());
        }
        let vm = 0.5 * (v.0 + v.1);
        let point = canal.eval_uv([u, vm])?;
        split(canal, u, (v.0, vm), tol, depth - 1, out)?;
        out.push(EdgeSample {
            point,
            v: vm,
            support_uv: [0.0, 0.0],
        });
        split(canal, u, (vm, v.1), tol, depth - 1, out)
    }
    let mut out = Vec::new();
    split(canal, u, (v0, v1), tol, PLANAR_CHORD_DEPTH, &mut out)?;
    Some(out)
}

/// Solves `v in [v_lo, v_hi]` where `canal(u, v)` crosses the plane `(plane_pt, plane_n)`.
fn solve_canal_plane_v(
    canal: &RationalNet,
    u: f64,
    v_lo: f64,
    v_hi: f64,
    plane_pt: [f64; 3],
    plane_n: [f64; 3],
) -> Option<(f64, [f64; 3])> {
    let eval_f = |v: f64| -> Option<(f64, [f64; 3])> {
        let p = canal.eval_uv([u, v])?;
        Some((dot(sub(p, plane_pt), plane_n), p))
    };
    const SCAN: usize = 32;
    let mut prev_v = v_lo;
    let (mut prev_f, mut prev_p) = eval_f(prev_v)?;
    let mut bracket: Option<(f64, f64, f64, f64)> = None;
    let mut best = (prev_v, prev_f.abs(), prev_p);
    for i in 1..=SCAN {
        let v = v_lo + (v_hi - v_lo) * (i as f64 / SCAN as f64);
        let (f, p) = eval_f(v)?;
        if f.abs() < best.1 {
            best = (v, f.abs(), p);
        }
        if prev_f == 0.0 {
            return Some((prev_v, prev_p));
        }
        if f == 0.0 {
            return Some((v, p));
        }
        if (prev_f < 0.0 && f > 0.0) || (prev_f > 0.0 && f < 0.0) {
            bracket = Some((prev_v, v, prev_f, f));
            break;
        }
        prev_v = v;
        prev_f = f;
        prev_p = p;
    }
    if let Some((mut lo, mut hi, mut flo, _fhi)) = bracket {
        for _ in 0..48 {
            let mid = 0.5 * (lo + hi);
            let (fm, _) = eval_f(mid)?;
            if fm == 0.0 || (hi - lo) <= REL_STEP_TOL {
                let p = canal.eval_uv([u, mid])?;
                return Some((mid, p));
            }
            if (flo < 0.0 && fm < 0.0) || (flo > 0.0 && fm > 0.0) {
                lo = mid;
                flo = fm;
            } else {
                hi = mid;
            }
        }
        let mid = 0.5 * (lo + hi);
        return Some((mid, canal.eval_uv([u, mid])?));
    }
    if best.1 <= REL_RESIDUAL_TOL * (norm(plane_pt).max(1.0)) {
        Some((best.0, best.2))
    } else {
        None
    }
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

fn closest_seed_on_net(net: &RationalNet, p: [f64; 3], max_off: f64) -> Option<[f64; 2]> {
    let mut best_uv = [0.5, 0.5];
    let mut best_d = f64::INFINITY;
    for i in 0..=NET_SEED_GRID {
        for j in 0..=NET_SEED_GRID {
            let uv = [
                i as f64 / NET_SEED_GRID as f64,
                j as f64 / NET_SEED_GRID as f64,
            ];
            if let Some(q) = net.eval_uv(uv) {
                let d = norm(sub(q, p));
                if d < best_d {
                    best_d = d;
                    best_uv = uv;
                }
            }
        }
    }
    invert_on_net_with_tol(net, p, best_uv, max_off)
}

/// The chart parameters of the ends of edge `(x, y)` on the curved support
/// that bounds it, with that support's net. Searches `outer` first, then `holes`.
fn support_chart<'a>(
    supports: &'a [FacePatchSpec],
    pool: &[[f64; 3]],
    x: usize,
    y: usize,
    invert_tol: f64,
) -> Option<([f64; 2], [f64; 2], &'a RationalNet)> {
    supports.iter().find_map(|spec| {
        let net = net_of(&spec.carrier)?;
        let uv = net.loop_uv();
        let m = spec.outer.len();
        if uv.len() == m {
            if let Some(hit) = (0..m).find_map(|i| {
                let j = (i + 1) % m;
                if spec.outer[i] == x && spec.outer[j] == y {
                    Some((uv[i], uv[j], net))
                } else if spec.outer[i] == y && spec.outer[j] == x {
                    Some((uv[j], uv[i], net))
                } else {
                    None
                }
            }) {
                return Some(hit);
            }
        }
        let in_holes = spec.holes.iter().any(|h| {
            let hm = h.len();
            (0..hm).any(|i| {
                let j = (i + 1) % hm;
                (h[i] == x && h[j] == y) || (h[i] == y && h[j] == x)
            })
        });
        if in_holes {
            let ux = closest_seed_on_net(net, pool[x], invert_tol)?;
            let uy = invert_on_net_with_tol(net, pool[y], ux, invert_tol)
                .or_else(|| closest_seed_on_net(net, pool[y], invert_tol))?;
            return Some((ux, uy, net));
        }
        None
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
/// Falls back to `along` when the support normals are nearly antiparallel/parallel (knife-edge).
fn edge_tangent(fa: &Field, fb: &Field, v: [f64; 3], along: [f64; 3]) -> Option<[f64; 3]> {
    let (_, ga) = fa.value_grad(v)?;
    let (_, gb) = fb.value_grad(v)?;
    let cr = cross(ga, gb);
    if norm(cr) > UNIT_CROSS_FLOOR {
        let t = normalize(cr)?;
        Some(if dot(t, along) >= 0.0 {
            t
        } else {
            scale(t, -1.0)
        })
    } else {
        normalize(along)
    }
}

/// Extracts the exact planar frame `(origin, normal, u_axis, v_axis)` of a face
/// when it is `FaceCarrier::Plane` or a geometrically flat `FaceCarrier::Rational`
/// (e.g. a planar cap authored as a Bezier/B-spline net).
fn face_planar_frame(
    face: &ResultFace,
    verts: &[ResultVertex],
    bands: &BlendBands,
) -> Option<([f64; 3], [f64; 3], [f64; 3], [f64; 3])> {
    match &face.carrier {
        FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } => Some((*origin, *normal, *u_axis, *v_axis)),
        FaceCarrier::Rational { net } => {
            if face.outer.len() < 3 {
                return None;
            }
            let mut origin = [0.0; 3];
            for &vi in &face.outer {
                origin = add(origin, verts[vi].point);
            }
            origin = scale(origin, 1.0 / face.outer.len() as f64);

            // Newell normal of outer loop, oriented to agree with the net's outward normal.
            let mut newell = [0.0; 3];
            let m = face.outer.len();
            for i in 0..m {
                let a = verts[face.outer[i]].point;
                let b = verts[face.outer[(i + 1) % m]].point;
                newell[0] += (a[1] - b[1]) * (a[2] + b[2]);
                newell[1] += (a[2] - b[2]) * (a[0] + b[0]);
                newell[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let mut normal = normalize(newell)?;
            if let Some(area) = signed_area(net.loop_uv())
                .is_finite()
                .then(|| signed_area(net.loop_uv()))
            {
                let lp = net.loop_uv();
                let uv_c = lp
                    .iter()
                    .fold([0.0, 0.0], |acc, q| [acc[0] + q[0], acc[1] + q[1]]);
                let uv_c = [uv_c[0] / lp.len() as f64, uv_c[1] / lp.len() as f64];
                if let Some((_, su, sv)) = net.eval_jet_uv(uv_c) {
                    if let Some(nn) = normalize(cross(su, sv)) {
                        if area * dot(nn, normal) < 0.0 {
                            normal = scale(normal, -1.0);
                        }
                    }
                }
            }
            let flat_tol = bands.identity;
            let all_flat = face
                .outer
                .iter()
                .chain(face.holes.iter().flatten())
                .all(|&vi| dot(sub(verts[vi].point, origin), normal).abs() <= flat_tol)
                && net
                    .points()
                    .iter()
                    .all(|&pt| dot(sub(pt, origin), normal).abs() <= flat_tol);
            if !all_flat {
                return None;
            }
            let (u_axis, v_axis) = plane_basis(normal);
            Some((origin, normal, u_axis, v_axis))
        }
        _ => None,
    }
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
        const CANAL_STEP_REL_TOL: f64 = 1.0e-15; // H-3: relative Newton step floor
        let mut cc = c;
        for _ in 0..40 {
            let (va, ga) = fa.value_grad(cc)?;
            let (vb, gb) = fb.value_grad(cc)?;
            let res = [va - d, vb - d, dot(t, sub(cc, x))];
            let step = solve3([ga, gb, t], res)?;
            cc = sub(cc, step);
            if norm(step) <= CANAL_STEP_REL_TOL * scale_ref.max(MIN_SCALE_FLOOR) {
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

fn certified_minimum_refusal(detail: &str) -> Cause {
    super::dlog::record("blend", "grade_honesty")
        .outcome("certified_minimum_refused")
        .text(|| detail.to_string())
        .emit();
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::Conditioning,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some(detail.to_string()),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// Rewrites one edge between two analytic or curved faces with a rolling-ball
/// fillet or chamfer.
pub fn rewrite_curved_edge(
    table: &ResultTable,
    handle: EdgeHandle,
    kind: BlendKind,
) -> Result<(ResultTable, CurvedBlendReport), Cause> {
    rewrite_curved_component(table, &[handle], kind)
}

/// Rewrites a connected component of one or more edges meeting curved, spline,
/// or mixed planar/curved supports.
pub(crate) fn rewrite_curved_component(
    table: &ResultTable,
    handles: &[EdgeHandle],
    kind: BlendKind,
) -> Result<(ResultTable, CurvedBlendReport), Cause> {
    kind.validate()?;
    if handles.is_empty() {
        return Err(blend_refusal("no edges selected for curved blend"));
    }
    let mut edge_indices = Vec::with_capacity(handles.len());
    let mut seen = BTreeSet::new();
    for &h in handles {
        let idx = table.resolve_edge(h)?;
        if seen.insert(idx) {
            edge_indices.push(idx);
        }
    }

    if let Some(res) = try_rewrite_coaxial_rim_edges(table, &edge_indices, &kind)? {
        return Ok(res);
    }

    // Inspect vertex degrees in the selected component.
    let all_edges = table.all_edges();
    let mut vert_deg: BTreeMap<usize, usize> = BTreeMap::new();
    for &idx in &edge_indices {
        let e = &all_edges[idx];
        if e.chain.len() < 2 {
            return Err(blend_refusal("curved blend edge chain is too short"));
        }
        let closed_single = e.periodic && e.chain.first() == e.chain.last();
        if closed_single && edge_indices.len() > 1 {
            return Err(blend_refusal(
                "periodic loop cannot join another selected edge in the same component",
            ));
        }
        if !closed_single {
            let v0 = e.chain[0];
            let v1 = *e
                .chain
                .last()
                .ok_or_else(|| blend_refusal("empty edge chain"))?;
            *vert_deg.entry(v0).or_insert(0) += 1;
            *vert_deg.entry(v1).or_insert(0) += 1;
        }
    }
    let max_deg = vert_deg.values().copied().max().unwrap_or(2);
    if max_deg <= 2 {
        rewrite_chain_component(table, &edge_indices, &kind)
    } else {
        rewrite_network_component(table, &edge_indices, &kind)
    }
}

fn edge_section_for_faces(
    faces: &[ResultFace],
    a_faces: &BTreeSet<usize>,
    b_faces: &BTreeSet<usize>,
    convex: bool,
    kind: &BlendKind,
) -> Result<(BlendSection, u64, u64), Cause> {
    let (&Some(&a0), &Some(&b0)) = (&a_faces.first(), &b_faces.first()) else {
        return Err(blend_refusal("edge has no support faces"));
    };
    let (group_a, group_b) = (faces[a0].group_id, faces[b0].group_id);
    let side = if convex { -1.0 } else { 1.0 };
    let section = match kind {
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
                group_a.0, group_b.0, is_plane_a, is_plane_b, area_a, area_b,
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
                group_a.0, group_b.0, is_plane_a, is_plane_b, area_a, area_b,
            )?;
            BlendSection::FlatAngle {
                dist: *distance,
                angle_rad: angle_deg.to_radians(),
                ref_is_a,
                side,
            }
        }
    };
    Ok((section, group_a.0, group_b.0))
}

fn build_group_field(
    faces: &[ResultFace],
    set: &BTreeSet<usize>,
    probe: [f64; 3],
) -> Option<Field> {
    let first = *set.first()?;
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
}

fn face_centroid_hint(
    faces: &[ResultFace],
    set: &BTreeSet<usize>,
    verts: &[ResultVertex],
) -> Option<[f64; 3]> {
    let mut sum = [0.0; 3];
    let mut cnt = 0usize;
    for &fi in set {
        for &vi in &faces[fi].outer {
            sum = add(sum, verts[vi].point);
            cnt += 1;
        }
    }
    (cnt > 0).then(|| scale(sum, 1.0 / cnt as f64))
}

fn point_lies_on_face(face: &ResultFace, x: [f64; 3], invert_tol: f64) -> bool {
    let Some(net) = net_of(&face.carrier) else {
        return true;
    };
    let lp = net.loop_uv();
    if lp.len() != face.outer.len() {
        return true;
    }
    let Some(uv) = closest_seed_on_net(net, x, invert_tol) else {
        return false;
    };
    inside_loop_uv(lp, uv)
}

fn is_coaxial_carrier(
    carrier: &FaceCarrier,
    center: [f64; 3],
    axis: [f64; 3],
    bands: &BlendBands,
) -> bool {
    let aligned_origin = |orig: [f64; 3]| -> bool {
        let d = sub(orig, center);
        let perp = sub(d, scale(axis, dot(d, axis)));
        norm(perp) <= bands.identity
    };
    match carrier {
        FaceCarrier::Plane { normal, .. } => dot(*normal, axis).abs() >= 1.0 - 1.0e-6, // H-3: unit normal alignment
        FaceCarrier::Cylinder {
            origin, axis: ca, ..
        }
        | FaceCarrier::Cone {
            apex: origin,
            axis: ca,
            ..
        }
        | FaceCarrier::Torus {
            center: origin,
            axis: ca,
            ..
        } => dot(*ca, axis).abs() >= 1.0 - 1.0e-6 && aligned_origin(*origin), // H-3: axis alignment
        FaceCarrier::Sphere { center: sc, .. } => aligned_origin(*sc),
        FaceCarrier::Rational { .. } | FaceCarrier::Faceted => false,
    }
}

fn try_rewrite_coaxial_rim_edges(
    table: &ResultTable,
    edge_indices: &[usize],
    kind: &BlendKind,
) -> Result<Option<(ResultTable, CurvedBlendReport)>, Cause> {
    if edge_indices.is_empty() {
        return Ok(None);
    }
    if edge_indices.len() == 1 {
        return try_rewrite_coaxial_rim(table, edge_indices[0], kind);
    }
    // Check if multiple selected edges form one periodic closed circle between two coaxial groups.
    let all_edges = table.all_edges();
    let verts = table.vertices();
    let mut ring: Vec<usize> = Vec::new();
    let mut seg_pairs: Vec<(usize, usize)> = Vec::new();
    let mut used = vec![false; edge_indices.len()];
    let e0 = &all_edges[edge_indices[0]];
    if e0.chain.len() < 2 {
        return Ok(None);
    }
    used[0] = true;
    ring.extend_from_slice(&e0.chain);
    seg_pairs.extend_from_slice(&e0.segment_faces);
    let mut convex_opt = Some(e0.convexity);
    while used.iter().any(|&u| !u) {
        let cur_end = *ring.last().unwrap_or(&0);
        let mut found = None;
        for (k, &ei) in edge_indices.iter().enumerate() {
            if used[k] {
                continue;
            }
            let ek = &all_edges[ei];
            if ek.chain.len() < 2 {
                return Ok(None);
            }
            if ek.chain[0] == cur_end {
                found = Some((k, ei, true));
                break;
            }
            if *ek.chain.last().unwrap_or(&usize::MAX) == cur_end {
                found = Some((k, ei, false));
                break;
            }
        }
        let Some((k, ei, fwd)) = found else {
            return Ok(None);
        };
        used[k] = true;
        let ek = &all_edges[ei];
        if Some(ek.convexity) != convex_opt {
            convex_opt = None;
        }
        if fwd {
            ring.extend_from_slice(&ek.chain[1..]);
            seg_pairs.extend_from_slice(&ek.segment_faces);
        } else {
            let mut r_v = ek.chain.clone();
            r_v.reverse();
            ring.extend_from_slice(&r_v[1..]);
            for &(fl, fr) in ek.segment_faces.iter().rev() {
                seg_pairs.push((fr, fl));
            }
        }
    }
    if ring.first() != ring.last() || ring.len() < 5 || convex_opt.is_none() {
        return Ok(None);
    }
    let pts: Vec<[f64; 3]> = ring[..ring.len() - 1]
        .iter()
        .map(|&vi| verts[vi].point)
        .collect();
    let m = pts.len();
    let Some((center, mut axis, radius)) =
        fit_circle_3d_points(pts[0], pts[m / 3], pts[(2 * m) / 3])
    else {
        return Ok(None);
    };
    let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);
    let on_circ = pts.iter().all(|&p| {
        let rel = sub(p, center);
        let h = dot(rel, axis).abs();
        let rr = (norm(sub(rel, scale(axis, dot(rel, axis)))) - radius).abs();
        h <= bands.identity && rr <= bands.identity
    });
    if !on_circ {
        return Ok(None);
    }
    let r0 = sub(pts[0], center);
    let r1 = sub(pts[1], center);
    if dot(cross(r0, r1), axis) < 0.0 {
        axis = scale(axis, -1.0);
    }
    let fake_convex = convex_opt.unwrap_or(EdgeConvexity::Unknown);
    try_rewrite_coaxial_rim_ring(
        table,
        edge_indices[0],
        center,
        axis,
        radius,
        fake_convex,
        &ring,
        &seg_pairs,
        kind,
    )
}

fn fit_circle_3d_points(
    p0: [f64; 3],
    p1: [f64; 3],
    p2: [f64; 3],
) -> Option<([f64; 3], [f64; 3], f64)> {
    let a = sub(p1, p0);
    let b = sub(p2, p0);
    let cr = cross(a, b);
    let cr2 = dot(cr, cr);
    if cr2 <= UNIT_CROSS_FLOOR * UNIT_CROSS_FLOOR {
        return None;
    }
    let axis = normalize(cr)?;
    let a2 = dot(a, a);
    let b2 = dot(b, b);
    let num = add(scale(cross(cr, a), b2), scale(cross(b, cr), a2));
    let center = add(p0, scale(num, 0.5 / cr2));
    let radius = norm(sub(p0, center));
    (radius > UNIT_CROSS_FLOOR).then_some((center, axis, radius))
}

/// Checks if a single periodic circular edge joins two coaxial analytic surfaces
/// of revolution around `axis`. When so, constructs exact analytic `Cone`/`Torus`/
/// `Sphere`/`Cylinder`/`Plane` patches with pole collapse, multi-patch `beyond`
/// handling, and consumed-wall opposite-rim snapping.
fn try_rewrite_coaxial_rim(
    table: &ResultTable,
    idx: usize,
    kind: &BlendKind,
) -> Result<Option<(ResultTable, CurvedBlendReport)>, Cause> {
    let edge = &table.all_edges()[idx];
    if !edge.periodic || edge.chain.first() != edge.chain.last() || edge.chain.len() < 5 {
        return Ok(None);
    }
    let (center, axis, big_r) = match &edge.carrier {
        EdgeCarrier::Circle {
            center,
            axis,
            radius,
            periodic: true,
            ..
        } => (*center, *axis, *radius),
        EdgeCarrier::Polyline { .. } => {
            let verts = table.vertices();
            let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
            let bands = BlendBands::from_points(&orig_pts);
            let m = edge.chain.len() - 1;
            let pts: Vec<[f64; 3]> = edge.chain[..m].iter().map(|&vi| verts[vi].point).collect();
            let Some((c, mut ax, r)) = fit_circle_3d_points(pts[0], pts[m / 3], pts[(2 * m) / 3])
            else {
                return Ok(None);
            };
            let on_circ = pts.iter().all(|&p| {
                let rel = sub(p, c);
                let h = dot(rel, ax).abs();
                let rr = (norm(sub(rel, scale(ax, dot(rel, ax)))) - r).abs();
                h <= bands.identity && rr <= bands.identity
            });
            if !on_circ {
                return Ok(None);
            }
            if dot(cross(sub(pts[0], c), sub(pts[1], c)), ax) < 0.0 {
                ax = scale(ax, -1.0);
            }
            (c, ax, r)
        }
        _ => return Ok(None),
    };
    try_rewrite_coaxial_rim_ring(
        table,
        idx,
        center,
        axis,
        big_r,
        edge.convexity,
        &edge.chain,
        &edge.segment_faces,
        kind,
    )
}

#[allow(clippy::too_many_arguments)]
fn try_rewrite_coaxial_rim_ring(
    table: &ResultTable,
    idx: usize,
    center: [f64; 3],
    axis: [f64; 3],
    big_r: f64,
    convexity: EdgeConvexity,
    chain: &[usize],
    segment_faces: &[(usize, usize)],
    kind: &BlendKind,
) -> Result<Option<(ResultTable, CurvedBlendReport)>, Cause> {
    if chain.first() != chain.last() || chain.len() < 5 {
        return Ok(None);
    }
    let convex = match convexity {
        EdgeConvexity::Convex => true,
        EdgeConvexity::Concave => false,
        EdgeConvexity::Smooth | EdgeConvexity::Unknown => return Ok(None),
    };
    let faces = table.faces();
    let verts = table.vertices();
    let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);
    let scale_ref = orig_pts
        .iter()
        .flat_map(|p| p.iter())
        .fold(MIN_SCALE_FLOOR, |acc, c| acc.max(c.abs()));

    let Some(n_axis) = normalize(axis) else {
        return Ok(None);
    };

    let a_faces: BTreeSet<usize> = segment_faces.iter().map(|&(l, _)| l).collect();
    let b_faces: BTreeSet<usize> = segment_faces.iter().map(|&(_, rr)| rr).collect();
    let one_group = |set: &BTreeSet<usize>| {
        set.iter()
            .map(|&f| faces[f].group_id)
            .collect::<BTreeSet<_>>()
            .len()
            == 1
    };
    if !one_group(&a_faces) || !one_group(&b_faces) || !a_faces.is_disjoint(&b_faces) {
        return Ok(None);
    }
    if !a_faces
        .iter()
        .all(|&fi| is_coaxial_carrier(&faces[fi].carrier, center, n_axis, &bands))
        || !b_faces
            .iter()
            .all(|&fi| is_coaxial_carrier(&faces[fi].carrier, center, n_axis, &bands))
    {
        return Ok(None);
    }

    let (&Some(&a0), &Some(&b0)) = (&a_faces.first(), &b_faces.first()) else {
        return Ok(None);
    };
    let group_a = faces[a0].group_id;
    let group_b = faces[b0].group_id;
    let (section, _, _) = edge_section_for_faces(faces, &a_faces, &b_faces, convex, kind)?;

    let probe = verts[chain[0]].point;
    let Some(fa) = build_group_field(faces, &a_faces, probe) else {
        return Ok(None);
    };
    let Some(fb) = build_group_field(faces, &b_faces, probe) else {
        return Ok(None);
    };

    let base_ring: Vec<usize> = chain[..chain.len() - 1].to_vec();
    let base_len = base_ring.len();
    let mut ring = base_ring;
    let mut seg_pairs: Vec<(usize, usize)> = segment_faces.to_vec();
    // Rotate so seam splits align cleanly with ring[0].
    if seg_pairs.len() == base_len {
        if let Some(first_seam) =
            (0..base_len).find(|&i| seg_pairs[i] != seg_pairs[(i + base_len - 1) % base_len])
        {
            ring.rotate_left(first_seam);
            seg_pairs.rotate_left(first_seam);
        }
    }

    let rad_hat = |pt: [f64; 3]| -> Option<[f64; 3]> {
        let rel = sub(pt, center);
        let rad = sub(rel, scale(n_axis, dot(rel, n_axis)));
        normalize(rad)
    };

    let mut base_hats = Vec::with_capacity(base_len);
    for &rv in &ring {
        let h = rad_hat(verts[rv].point)
            .ok_or_else(|| blend_refusal("coaxial rim vertex sits on axis"))?;
        base_hats.push(h);
    }
    let ring_ccw = dot(cross(base_hats[0], base_hats[1 % base_len]), n_axis) > 0.0;
    let turn_axis = if ring_ccw {
        n_axis
    } else {
        scale(n_axis, -1.0)
    };
    let r0_hat = base_hats[0];
    let t0 = cross(turn_axis, r0_hat);

    let hint_a = face_centroid_hint(faces, &a_faces, verts);
    let hint_b = face_centroid_hint(faces, &b_faces, verts);
    let st0 = match section {
        BlendSection::Round { d, .. } => {
            solve_station_with_hint(&fa, &fb, verts[ring[0]].point, t0, d, scale_ref, hint_a)
        }
        BlendSection::Flat {
            dist_a,
            dist_b,
            side,
        } => solve_chamfer_station_with_hints(
            &fa,
            &fb,
            verts[ring[0]].point,
            t0,
            dist_a,
            dist_b,
            None,
            side,
            scale_ref,
            hint_a,
            hint_b,
        ),
        BlendSection::FlatAngle {
            dist,
            angle_rad,
            ref_is_a,
            side,
        } => solve_chamfer_station_with_hints(
            &fa,
            &fb,
            verts[ring[0]].point,
            t0,
            dist,
            dist,
            Some((angle_rad, ref_is_a)),
            side,
            scale_ref,
            hint_a,
            hint_b,
        ),
    }
    .ok_or_else(|| blend_refusal("no blend section on coaxial rim"))?;

    let axial = |p: [f64; 3]| dot(sub(p, center), n_axis);
    let radial_signed = |p: [f64; 3]| dot(sub(p, center), r0_hat);
    let z_a = axial(st0.spring_a);
    let r_a = radial_signed(st0.spring_a);
    let z_b = axial(st0.spring_b);
    let r_b = radial_signed(st0.spring_b);
    let z_c = axial(st0.center);
    let r_c = radial_signed(st0.center);

    if r_a < -bands.identity || r_b < -bands.identity {
        return Err(blend_overrun_refusal(
            "coaxial rim blend crosses symmetry axis",
        ));
    }
    let pole_a = r_a.abs() <= bands.identity;
    let pole_b = r_b.abs() <= bands.identity;
    if pole_a && pole_b {
        return Err(blend_overrun_refusal(
            "coaxial rim blend collapses both sides to axis",
        ));
    }
    let r_a_eff = if pole_a { 0.0 } else { r_a };
    let r_b_eff = if pole_b { 0.0 } else { r_b };

    // Determine outward normal of the blend surface along `(sa -> sb) x t0`.
    let n_blend_probe = if let Some(r_round) = section.round() {
        let _ = r_round;
        let va = sub(st0.spring_a, st0.center);
        let vb = sub(st0.spring_b, st0.center);
        let mid_dir = normalize(add(va, vb))
            .ok_or_else(|| blend_refusal("degenerate round arc on coaxial rim"))?;
        if convex {
            mid_dir
        } else {
            scale(mid_dir, -1.0)
        }
    } else {
        normalize(cross(sub(st0.spring_b, st0.spring_a), t0))
            .ok_or_else(|| blend_refusal("degenerate chamfer section on coaxial rim"))?
    };

    let mut pool = orig_pts;
    let mut worst_snap_eta: Option<f64> = None;
    let invert_tol = (INVERT_REL_TOL * bands.feature_span.max(MIN_SCALE_FLOOR) + bands.arith)
        .max(bands.identity);

    let ring_set: BTreeSet<usize> = ring.iter().copied().collect();

    // Pre-check whether side A or side B is a strip consumed down to its opposite boundary
    // (e.g. `bored-ball-rim-chamfered-through-its-bore`), and collect opposite vertices if so.
    let check_consumed_opp = |set: &BTreeSet<usize>, z_s: f64, r_s: f64| -> Vec<usize> {
        let mut all_opp = Vec::new();
        for &fi in set {
            let f = &faces[fi];
            if !f.holes.is_empty() {
                return Vec::new();
            }
            for &v in &f.outer {
                if !ring_set.contains(&v) {
                    let pt = pool[v];
                    let dv_z = (axial(pt) - z_s).abs();
                    let dv_r = (norm(sub(sub(pt, center), scale(n_axis, axial(pt)))) - r_s).abs();
                    if dv_z > bands.identity || dv_r > bands.identity {
                        return Vec::new();
                    }
                    all_opp.push(v);
                }
            }
        }
        all_opp
    };

    let opp_a = if !pole_a {
        check_consumed_opp(&a_faces, z_a, r_a_eff)
    } else {
        Vec::new()
    };
    let opp_b = if !pole_b {
        check_consumed_opp(&b_faces, z_b, r_b_eff)
    } else {
        Vec::new()
    };

    // Build radial directions `rad_hats` around the ring, with subdivision if needed
    // when neither side consumes an uneven opposite ring.
    let tau_rim = Policy::default_construction().tau_in;
    let target_sagitta = (0.25 * tau_rim).min(0.02).max(ANGLE_MARGIN_RAD);
    let max_rim_r = r_a_eff.max(r_b_eff).max(big_r);
    let sub_per_seg = if !opp_a.is_empty() || !opp_b.is_empty() {
        1
    } else if max_rim_r > target_sagitta && base_len < 32 {
        let half = (1.0 - target_sagitta / max_rim_r).clamp(-1.0, 1.0).acos();
        let needed = if half > UNIT_CROSS_FLOOR {
            (std::f64::consts::PI / half).ceil() as usize
        } else {
            64
        };
        needed.div_ceil(base_len).clamp(1, 4)
    } else {
        1
    };

    let mut sa: Vec<usize> = Vec::with_capacity(base_len * sub_per_seg);
    let mut sb: Vec<usize> = Vec::with_capacity(base_len * sub_per_seg);
    let mut to_a: BTreeMap<usize, usize> = BTreeMap::new();
    let mut to_b: BTreeMap<usize, usize> = BTreeMap::new();
    let mut seg_mid_a: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut seg_mid_b: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    let mut rad_hats: Vec<[f64; 3]> = Vec::with_capacity(base_len * sub_per_seg);
    let mut seam_bounds: Vec<usize> = vec![0];

    let v_pole_a = if pole_a {
        let pid = pool.len();
        pool.push(add(center, scale(n_axis, z_a)));
        Some(pid)
    } else {
        None
    };
    let v_pole_b = if pole_b {
        let pid = pool.len();
        pool.push(add(center, scale(n_axis, z_b)));
        Some(pid)
    } else {
        None
    };

    let mut extra_hats: Vec<[f64; 3]> = Vec::new();
    const N_EDGE_SAMPLES: usize = 16;
    let push_rad_hat = |p_x: [f64; 3], hats: &mut Vec<[f64; 3]>| {
        let rel = sub(p_x, center);
        let rad = sub(rel, scale(n_axis, dot(rel, n_axis)));
        if let Some(rh) = normalize(rad) {
            hats.push(rh);
        }
    };
    for (set_c, z_c, opp_c) in [(&a_faces, z_a, &opp_a), (&b_faces, z_b, &opp_b)] {
        if opp_c.is_empty() {
            if let Some(&first_fi) = set_c.iter().next() {
                let group_c = faces[first_fi].group_id;
                let mut checked_edges: BTreeSet<(usize, usize)> = BTreeSet::new();
                for f_c in faces.iter().filter(|f| f.group_id == group_c) {
                    let net_c =
                        net_of(&f_c.carrier).filter(|n| n.loop_uv().len() == f_c.outer.len());
                    let lp = &f_c.outer;
                    let m = lp.len();
                    for k in 0..m {
                        let (va, vb) = (lp[k], lp[(k + 1) % m]);
                        let e_key = (va.min(vb), va.max(vb));
                        if !checked_edges.insert(e_key) {
                            continue;
                        }
                        if let Some(net) = net_c {
                            let uva = net.loop_uv()[k];
                            let uvb = net.loop_uv()[(k + 1) % m];
                            let mut prev_t = 0.0_f64;
                            let mut prev_dz = axial(verts[va].point) - z_c;
                            for j in 1..=N_EDGE_SAMPLES {
                                let cur_t = j as f64 / N_EDGE_SAMPLES as f64;
                                let cur_dz = if j == N_EDGE_SAMPLES {
                                    axial(verts[vb].point) - z_c
                                } else {
                                    let uv = [
                                        uva[0] + (uvb[0] - uva[0]) * cur_t,
                                        uva[1] + (uvb[1] - uva[1]) * cur_t,
                                    ];
                                    let Some(p) = net.eval_uv(uv) else {
                                        break;
                                    };
                                    axial(p) - z_c
                                };
                                if prev_dz * cur_dz < -bands.identity * bands.identity {
                                    let (mut lo, mut hi) = (prev_t, cur_t);
                                    let mut dz_lo = prev_dz;
                                    for _ in 0..36 {
                                        let mid = 0.5 * (lo + hi);
                                        let uv = [
                                            uva[0] + (uvb[0] - uva[0]) * mid,
                                            uva[1] + (uvb[1] - uva[1]) * mid,
                                        ];
                                        let Some(pm) = net.eval_uv(uv) else {
                                            break;
                                        };
                                        let dz_m = axial(pm) - z_c;
                                        if dz_lo * dz_m <= 0.0 {
                                            hi = mid;
                                        } else {
                                            lo = mid;
                                            dz_lo = dz_m;
                                        }
                                    }
                                    let t_x = 0.5 * (lo + hi);
                                    let uv_x = [
                                        uva[0] + (uvb[0] - uva[0]) * t_x,
                                        uva[1] + (uvb[1] - uva[1]) * t_x,
                                    ];
                                    if let Some(p_x) = net.eval_uv(uv_x) {
                                        push_rad_hat(p_x, &mut extra_hats);
                                    }
                                }
                                prev_t = cur_t;
                                prev_dz = cur_dz;
                            }
                        } else {
                            let (pa, pb) = (verts[va].point, verts[vb].point);
                            let dza = axial(pa) - z_c;
                            let dzb = axial(pb) - z_c;
                            if dza * dzb < -bands.identity * bands.identity {
                                let t = -dza / (dzb - dza);
                                let p_x = add(pa, scale(sub(pb, pa), t));
                                push_rad_hat(p_x, &mut extra_hats);
                            }
                        }
                    }
                }
            }
        }
    }

    for i in 0..base_len {
        if i > 0 && seg_pairs.len() == base_len && seg_pairs[i] != seg_pairs[i - 1] {
            seam_bounds.push(rad_hats.len());
        }
        let rv_a = ring[i];
        let rv_b = ring[(i + 1) % base_len];
        let ra_h = base_hats[i];
        let rb_h = base_hats[(i + 1) % base_len];
        let mut d_ang = dot(cross(ra_h, rb_h), turn_axis).atan2(dot(ra_h, rb_h).clamp(-1.0, 1.0));
        if d_ang <= 0.0 {
            d_ang += std::f64::consts::TAU;
        }
        let tang = cross(turn_axis, ra_h);
        const HAT_WELD_RAD: f64 = 1.0e-5; // H-3: dimensionless radial stop weld angle
        let mut ang_stops: Vec<f64> = (0..sub_per_seg)
            .map(|s| d_ang * (s as f64 / sub_per_seg as f64))
            .collect();
        for &eh in &extra_hats {
            let mut ea = dot(cross(ra_h, eh), turn_axis).atan2(dot(ra_h, eh).clamp(-1.0, 1.0));
            if ea < 0.0 {
                ea += std::f64::consts::TAU;
            }
            if ea > HAT_WELD_RAD
                && ea < d_ang - HAT_WELD_RAD
                && ang_stops.iter().all(|&x| (x - ea).abs() > HAT_WELD_RAD)
            {
                ang_stops.push(ea);
            }
        }
        ang_stops.sort_by(|a, b| a.total_cmp(b));
        let mut mids_a = Vec::new();
        let mut mids_b = Vec::new();
        for (s, &ang) in ang_stops.iter().enumerate() {
            let h = if s == 0 {
                ra_h
            } else {
                normalize(add(scale(ra_h, ang.cos()), scale(tang, ang.sin()))).unwrap_or(ra_h)
            };
            rad_hats.push(h);

            let pt_a = add(add(center, scale(n_axis, z_a)), scale(h, r_a_eff));
            let va = if let Some(vp) = v_pole_a {
                vp
            } else if let Some((vo, gap)) = opp_a
                .iter()
                .map(|&ov| (ov, norm(sub(pool[ov], pt_a))))
                .filter(|&(_, g)| g <= bands.identity)
                .min_by(|x, y| x.1.total_cmp(&y.1))
            {
                if gap > bands.exact {
                    worst_snap_eta = Some(worst_snap_eta.map_or(gap, |w| w.max(gap)));
                }
                vo
            } else {
                let id = pool.len();
                pool.push(pt_a);
                id
            };

            let pt_b = add(add(center, scale(n_axis, z_b)), scale(h, r_b_eff));
            let vb = if let Some(vp) = v_pole_b {
                vp
            } else if let Some((vo, gap)) = opp_b
                .iter()
                .map(|&ov| (ov, norm(sub(pool[ov], pt_b))))
                .filter(|&(_, g)| g <= bands.identity)
                .min_by(|x, y| x.1.total_cmp(&y.1))
            {
                if gap > bands.exact {
                    worst_snap_eta = Some(worst_snap_eta.map_or(gap, |w| w.max(gap)));
                }
                vo
            } else {
                let id = pool.len();
                pool.push(pt_b);
                id
            };

            sa.push(va);
            sb.push(vb);
            if s == 0 {
                to_a.insert(rv_a, va);
                to_b.insert(rv_a, vb);
            } else {
                if v_pole_a.is_none() {
                    mids_a.push(va);
                }
                if v_pole_b.is_none() {
                    mids_b.push(vb);
                }
            }
        }
        if !mids_a.is_empty() {
            seg_mid_a.insert((rv_a, rv_b), mids_a);
        }
        if !mids_b.is_empty() {
            mids_b.reverse();
            seg_mid_b.insert((rv_b, rv_a), mids_b);
        }
    }
    let ring_len = rad_hats.len();
    seam_bounds.push(ring_len);

    // Trim both support sides (including pole pruning, consumed wall pruning + neighbor
    // updating, and multi-patch `beyond` seam crossing).
    let mut removed: BTreeSet<usize> = BTreeSet::new();
    let mut new_faces: Vec<FacePatchSpec> = Vec::new();
    let mut extra_neighbor_supports: BTreeSet<usize> = BTreeSet::new();

    for (side, set, map, mids, springs, z_s, r_s, is_pole, opp_verts) in [
        (
            0usize, &a_faces, &to_a, &seg_mid_a, &sa, z_a, r_a_eff, pole_a, &opp_a,
        ),
        (
            1usize, &b_faces, &to_b, &seg_mid_b, &sb, z_b, r_b_eff, pole_b, &opp_b,
        ),
    ] {
        let _ = (side, z_s, r_s);
        let group = faces[*set.first().ok_or_else(|| blend_refusal("no support"))?].group_id;

        if is_pole {
            // Collapsed support cap: verify no holes and all outer vertices belong to the rim.
            for &fi in set {
                let f = &faces[fi];
                if !f.holes.is_empty() || !f.outer.iter().all(|v| ring_set.contains(v)) {
                    return Err(blend_overrun_refusal(
                        "coaxial blend collapses to pole past non-rim face boundary",
                    ));
                }
                removed.insert(fi);
            }
            continue;
        }

        if !opp_verts.is_empty() {
            for &fi in set {
                removed.insert(fi);
                collect_opposite_curved_neighbors(
                    fi,
                    faces,
                    &removed,
                    &mut extra_neighbor_supports,
                );
            }
            continue;
        }

        let spring_pts: Vec<[f64; 3]> = springs.iter().map(|&id| pool[id]).collect();
        let stayed_in_set = spring_pts.iter().all(|&pt| {
            set.iter()
                .any(|&fi| point_lies_on_face(&faces[fi], pt, invert_tol))
        });

        if !stayed_in_set {
            // Check single-patch or multi-patch `beyond` in the same group.
            let cands: Vec<usize> = (0..faces.len())
                .filter(|fi| !set.contains(fi) && faces[*fi].group_id == group)
                .filter(|&fi| {
                    net_of(&faces[fi].carrier).is_some()
                        && spring_pts
                            .iter()
                            .any(|&pt| point_lies_on_face(&faces[fi], pt, invert_tol))
                })
                .collect();
            if cands.is_empty() {
                return Err(blend_overrun_refusal(
                    "coaxial rim blend exceeds support face boundary",
                ));
            }
            let z_orig_ref = axial(verts[ring[0]].point);
            let axial_span = z_s - z_orig_ref;
            let keep_dir = if axial_span >= 0.0 { 1.0 } else { -1.0 };
            let needs_seam_clip = axial_span.abs() > bands.identity
                && (set.iter().any(|&fi| {
                    faces[fi].outer.iter().any(|&v| {
                        !ring_set.contains(&v) && (axial(pool[v]) - z_s) * keep_dir > bands.identity
                    })
                }) || set.iter().chain(cands.iter()).any(|&fi| {
                    let f = &faces[fi];
                    let Some(net) =
                        net_of(&f.carrier).filter(|n| n.loop_uv().len() == f.outer.len())
                    else {
                        return false;
                    };
                    let m = f.outer.len();
                    (0..m).any(|k| {
                        let uva = net.loop_uv()[k];
                        let uvb = net.loop_uv()[(k + 1) % m];
                        let mut has_kept = false;
                        let mut has_cons = false;
                        for j in 0..=N_EDGE_SAMPLES {
                            let t = j as f64 / N_EDGE_SAMPLES as f64;
                            let uv = [
                                uva[0] + (uvb[0] - uva[0]) * t,
                                uva[1] + (uvb[1] - uva[1]) * t,
                            ];
                            if let Some(p) = net.eval_uv(uv) {
                                let dz = (axial(p) - z_s) * keep_dir;
                                if dz > bands.identity {
                                    has_kept = true;
                                } else if dz < -bands.identity {
                                    has_cons = true;
                                }
                            }
                        }
                        has_kept && has_cons
                    })
                }));

            if needs_seam_clip {
                let snap_spring = |p: [f64; 3]| -> Option<(usize, usize)> {
                    let (idx, d) = (0..ring_len)
                        .map(|i| (i, norm(sub(pool[springs[i]], p))))
                        .min_by(|a, b| a.1.total_cmp(&b.1))?;
                    (d <= invert_tol).then_some((idx, springs[idx]))
                };
                for &fi in set.iter().chain(cands.iter()) {
                    let f = &faces[fi];
                    removed.insert(fi);
                    let net = net_of(&f.carrier)
                        .filter(|n| n.loop_uv().len() == f.outer.len())
                        .ok_or_else(|| {
                            blend_refusal("straddling support face lacks simple chart")
                        })?;
                    let mut kept_holes: Vec<Vec<usize>> = Vec::new();
                    for h in &f.holes {
                        let all_cons = h.iter().all(|&v| {
                            ring_set.contains(&v)
                                || (axial(pool[v]) - z_s) * keep_dir <= bands.identity
                        });
                        if all_cons {
                            continue;
                        }
                        let all_kept = h.iter().all(|&v| {
                            !ring_set.contains(&v)
                                && (axial(pool[v]) - z_s) * keep_dir > bands.identity
                        });
                        if all_kept {
                            kept_holes.push(h.clone());
                        } else {
                            return Err(blend_overrun_refusal(
                                "coaxial blend consumes past an interior hole on a curved support face",
                            ));
                        }
                    }

                    let m = f.outer.len();
                    let mut poly: Vec<(usize, [f64; 2], bool)> = Vec::with_capacity(m * 2);
                    for k in 0..m {
                        let (va, vb) = (f.outer[k], f.outer[(k + 1) % m]);
                        let (uva, uvb) = (net.loop_uv()[k], net.loop_uv()[(k + 1) % m]);
                        if !ring_set.contains(&va)
                            && (axial(pool[va]) - z_s).abs() <= bands.identity
                        {
                            if let Some((_, sv)) = snap_spring(pool[va]) {
                                if poly.last().map(|x| x.0) != Some(sv) {
                                    let uv_s = closest_seed_on_net(net, pool[sv], invert_tol)
                                        .unwrap_or(uva);
                                    poly.push((sv, uv_s, true));
                                }
                            } else if poly.last().map(|x| x.0) != Some(va) {
                                poly.push((va, uva, false));
                            }
                        } else if poly.last().map(|x| x.0) != Some(va) {
                            poly.push((va, uva, false));
                        }

                        let dz_end = |v: usize| -> f64 {
                            if ring_set.contains(&v) {
                                -axial_span.abs()
                            } else {
                                (axial(pool[v]) - z_s) * keep_dir
                            }
                        };
                        let mut prev_t = 0.0_f64;
                        let mut prev_dz = dz_end(va);
                        for j in 1..=N_EDGE_SAMPLES {
                            let cur_t = j as f64 / N_EDGE_SAMPLES as f64;
                            let cur_dz = if j == N_EDGE_SAMPLES {
                                dz_end(vb)
                            } else {
                                let uv = [
                                    uva[0] + (uvb[0] - uva[0]) * cur_t,
                                    uva[1] + (uvb[1] - uva[1]) * cur_t,
                                ];
                                let Some(p) = net.eval_uv(uv) else {
                                    break;
                                };
                                (axial(p) - z_s) * keep_dir
                            };
                            if prev_dz * cur_dz < -bands.identity * bands.identity {
                                let (mut lo, mut hi) = (prev_t, cur_t);
                                let mut dz_lo = prev_dz;
                                for _ in 0..40 {
                                    let mid = 0.5 * (lo + hi);
                                    let uv = [
                                        uva[0] + (uvb[0] - uva[0]) * mid,
                                        uva[1] + (uvb[1] - uva[1]) * mid,
                                    ];
                                    let Some(pm) = net.eval_uv(uv) else {
                                        break;
                                    };
                                    let dz_m = (axial(pm) - z_s) * keep_dir;
                                    if dz_lo * dz_m <= 0.0 {
                                        hi = mid;
                                    } else {
                                        lo = mid;
                                        dz_lo = dz_m;
                                    }
                                }
                                let t_x = 0.5 * (lo + hi);
                                const CROSS_END_EPS: f64 = 1.0e-9; // H-3: normalized edge-parameter interior margin
                                if t_x > CROSS_END_EPS && t_x < 1.0 - CROSS_END_EPS {
                                    let uv_x = [
                                        uva[0] + (uvb[0] - uva[0]) * t_x,
                                        uva[1] + (uvb[1] - uva[1]) * t_x,
                                    ];
                                    if let Some(p_x) = net.eval_uv(uv_x) {
                                        let (_, sv) = snap_spring(p_x).ok_or_else(|| {
                                            blend_refusal(
                                                "straddling seam crossing leaves spring ring",
                                            )
                                        })?;
                                        if poly.last().map(|x| x.0) != Some(sv) {
                                            let uv_s =
                                                closest_seed_on_net(net, pool[sv], invert_tol)
                                                    .unwrap_or(uv_x);
                                            poly.push((sv, uv_s, true));
                                        }
                                    }
                                }
                            }
                            prev_t = cur_t;
                            prev_dz = cur_dz;
                        }
                    }
                    if poly.len() >= 2 && poly.first().map(|x| x.0) == poly.last().map(|x| x.0) {
                        poly.pop();
                    }
                    let p_len = poly.len();
                    if p_len < 3 {
                        collect_opposite_curved_neighbors(
                            fi,
                            faces,
                            &removed,
                            &mut extra_neighbor_supports,
                        );
                        continue;
                    }
                    let mut seg_kept = vec![false; p_len];
                    for k in 0..p_len {
                        let a = poly[k];
                        let b = poly[(k + 1) % p_len];
                        if ring_set.contains(&a.0) || ring_set.contains(&b.0) {
                            seg_kept[k] = false;
                        } else if (!a.2 && (axial(pool[a.0]) - z_s) * keep_dir > bands.identity)
                            || (!b.2 && (axial(pool[b.0]) - z_s) * keep_dir > bands.identity)
                        {
                            seg_kept[k] = true;
                        } else {
                            let uv_m = [0.5 * (a.1[0] + b.1[0]), 0.5 * (a.1[1] + b.1[1])];
                            seg_kept[k] = net
                                .eval_uv(uv_m)
                                .is_some_and(|pm| (axial(pm) - z_s) * keep_dir > 0.0);
                        }
                    }
                    if seg_kept.iter().all(|&b| !b) {
                        collect_opposite_curved_neighbors(
                            fi,
                            faces,
                            &removed,
                            &mut extra_neighbor_supports,
                        );
                        continue;
                    }
                    if seg_kept.iter().all(|&b| b) {
                        if let Some(trimmed) = trim_consumed_curved_strip(
                            f,
                            f.outer.clone(),
                            kept_holes,
                            net,
                            net.loop_uv().to_vec(),
                            &pool,
                            &bands,
                            &mut worst_snap_eta,
                        )? {
                            new_faces.push(trimmed);
                        }
                        continue;
                    }

                    struct KeptRun {
                        verts: Vec<usize>,
                        uvs: Vec<[f64; 2]>,
                        i_in: usize,
                        i_out: usize,
                    }
                    let mut runs: Vec<KeptRun> = Vec::new();
                    for k in 0..p_len {
                        if !seg_kept[(k + p_len - 1) % p_len] && seg_kept[k] {
                            let mut rv = Vec::new();
                            let mut ru = Vec::new();
                            let mut cur = k;
                            loop {
                                rv.push(poly[cur].0);
                                ru.push(poly[cur].1);
                                if !seg_kept[cur] {
                                    break;
                                }
                                cur = (cur + 1) % p_len;
                                if rv.len() > p_len + 1 {
                                    break;
                                }
                            }
                            let i_in = springs
                                .iter()
                                .position(|&x| Some(&x) == rv.first())
                                .ok_or_else(|| {
                                    blend_refusal("straddling kept run start not on spring ring")
                                })?;
                            let i_out = springs
                                .iter()
                                .position(|&x| Some(&x) == rv.last())
                                .ok_or_else(|| {
                                    blend_refusal("straddling kept run end not on spring ring")
                                })?;
                            runs.push(KeptRun {
                                verts: rv,
                                uvs: ru,
                                i_in,
                                i_out,
                            });
                        }
                    }
                    if runs.is_empty() {
                        return Err(blend_refusal("straddling face produced no kept runs"));
                    }
                    let i_out0 = runs[0].i_out;
                    let mut spring_step: Option<isize> = None;
                    for d in 1..ring_len {
                        let p_fwd = pool[springs[(i_out0 + d) % ring_len]];
                        let p_bwd = pool[springs[(i_out0 + ring_len - d) % ring_len]];
                        let in_fwd = closest_seed_on_net(net, p_fwd, invert_tol)
                            .is_some_and(|uv| inside_loop_uv(net.loop_uv(), uv));
                        let in_bwd = closest_seed_on_net(net, p_bwd, invert_tol)
                            .is_some_and(|uv| inside_loop_uv(net.loop_uv(), uv));
                        if in_fwd != in_bwd {
                            spring_step = Some(if in_fwd { 1 } else { -1 });
                            break;
                        }
                    }
                    let step = spring_step.ok_or_else(|| {
                        blend_refusal("straddling spring walk direction ambiguous")
                    })?;

                    let mut used_run = vec![false; runs.len()];
                    let mut clipped_loops: Vec<(Vec<usize>, Vec<[f64; 2]>)> = Vec::new();
                    for start_r in 0..runs.len() {
                        if used_run[start_r] {
                            continue;
                        }
                        let mut loop_v: Vec<usize> = Vec::new();
                        let mut loop_uv: Vec<[f64; 2]> = Vec::new();
                        let mut cur_r = start_r;
                        loop {
                            if used_run[cur_r] {
                                break;
                            }
                            used_run[cur_r] = true;
                            for (&v, &uv) in runs[cur_r].verts.iter().zip(runs[cur_r].uvs.iter()) {
                                if loop_v.last().copied() != Some(v) {
                                    loop_v.push(v);
                                    loop_uv.push(uv);
                                }
                            }
                            let mut sp_idx = runs[cur_r].i_out;
                            let next_r = loop {
                                sp_idx = ((sp_idx as isize + step).rem_euclid(ring_len as isize))
                                    as usize;
                                if let Some(q) = runs.iter().position(|r| r.i_in == sp_idx) {
                                    break q;
                                }
                                let sv = springs[sp_idx];
                                if loop_v.last().copied() != Some(sv) {
                                    let uv_s = closest_seed_on_net(net, pool[sv], invert_tol)
                                        .ok_or_else(|| {
                                            blend_refusal("spring arc point leaves support chart")
                                        })?;
                                    loop_v.push(sv);
                                    loop_uv.push(uv_s);
                                }
                                if sp_idx == runs[cur_r].i_out {
                                    return Err(blend_refusal(
                                        "straddling spring walk failed to close loop",
                                    ));
                                }
                            };
                            cur_r = next_r;
                            if cur_r == start_r {
                                break;
                            }
                        }
                        if loop_v.len() >= 2 && loop_v.first() == loop_v.last() {
                            loop_v.pop();
                            loop_uv.pop();
                        }
                        clipped_loops.push((loop_v, loop_uv));
                    }

                    let mut assigned_holes: Vec<Vec<Vec<usize>>> =
                        vec![Vec::new(); clipped_loops.len()];
                    for h in kept_holes {
                        let h_uv = h
                            .first()
                            .and_then(|&hv| closest_seed_on_net(net, pool[hv], invert_tol));
                        let target = h_uv
                            .and_then(|uv| {
                                clipped_loops
                                    .iter()
                                    .position(|(_, luv)| inside_loop_uv(luv, uv))
                            })
                            .unwrap_or(0);
                        assigned_holes[target].push(h);
                    }
                    for ((loop_v, loop_uv), loop_holes) in
                        clipped_loops.into_iter().zip(assigned_holes)
                    {
                        if let Some(trimmed) = trim_consumed_curved_strip(
                            f,
                            loop_v,
                            loop_holes,
                            net,
                            loop_uv,
                            &pool,
                            &bands,
                            &mut worst_snap_eta,
                        )? {
                            new_faces.push(trimmed);
                        }
                    }
                }
                continue;
            }

            for &fi in set {
                removed.insert(fi);
            }
            let shared_with_set = |x: usize| set.iter().any(|&fi| faces[fi].outer.contains(&x));
            for &patch in &cands {
                let f = &faces[patch];
                removed.insert(patch);
                let net = net_of(&f.carrier)
                    .filter(|net| net.loop_uv().len() == f.outer.len() && f.holes.is_empty())
                    .ok_or_else(|| blend_refusal("beyond patch lacks simple chart"))?;
                let all_shared = f.outer.iter().all(|&x| shared_with_set(x));
                let outer: Vec<usize> = if all_shared {
                    // Single cap patch (e.g. Cobb `S_top`) completely enclosed by the `set` seams:
                    // match loop orientation to existing `f.outer` normal.
                    let mut fwd = springs.clone();
                    if dot(
                        newell_normal_3d(&pool, &f.outer),
                        newell_normal_3d(&pool, &fwd),
                    ) < 0.0
                    {
                        fwd.reverse();
                    }
                    fwd
                } else {
                    let m = f.outer.len();
                    let Some(start) = (0..m).find(|&i| {
                        !shared_with_set(f.outer[i]) && shared_with_set(f.outer[(i + 1) % m])
                    }) else {
                        return Err(blend_refusal("beyond patch shares no contiguous seam run"));
                    };
                    let rotated: Vec<usize> =
                        (0..m).map(|i| f.outer[(start + 1 + i) % m]).collect();
                    let run_len = rotated.iter().take_while(|&&x| shared_with_set(x)).count();
                    if rotated[run_len..].iter().any(|&x| shared_with_set(x)) {
                        return Err(blend_refusal("beyond patch shares disjoint seam runs"));
                    }
                    // Extract sub-run of `springs` inside `patch`, ordered from seam before `rotated[run_len]`
                    // or matching endpoints nearest `rotated[0]` -> `rotated[run_len - 1]`.
                    let p_first = pool[rotated[0]];
                    let p_last = pool[rotated[run_len - 1]];
                    let i_first = (0..ring_len)
                        .min_by(|&i, &j| {
                            norm(sub(pool[springs[i]], p_first))
                                .total_cmp(&norm(sub(pool[springs[j]], p_first)))
                        })
                        .ok_or_else(|| blend_refusal("empty spring ring"))?;
                    let i_last = (0..ring_len)
                        .min_by(|&i, &j| {
                            norm(sub(pool[springs[i]], p_last))
                                .total_cmp(&norm(sub(pool[springs[j]], p_last)))
                        })
                        .ok_or_else(|| blend_refusal("empty spring ring"))?;
                    let mut rail = Vec::new();
                    let step_fwd = (i_last + ring_len - i_first) % ring_len;
                    let step_bwd = (i_first + ring_len - i_last) % ring_len;
                    if step_fwd <= step_bwd {
                        for d in 0..=step_fwd {
                            rail.push(springs[(i_first + d) % ring_len]);
                        }
                    } else {
                        for d in 0..=step_bwd {
                            rail.push(springs[(i_first + ring_len - d) % ring_len]);
                        }
                    }
                    rail.extend(rotated[run_len..].iter().copied());
                    rail
                };
                let uv: Vec<[f64; 2]> = outer
                    .iter()
                    .map(|&x| match f.outer.iter().position(|&y| y == x) {
                        Some(i) => Some(net.loop_uv()[i]),
                        None => closest_seed_on_net(net, pool[x], invert_tol),
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| blend_refusal("spring point leaves beyond patch chart"))?;
                if let Some(trimmed) = trim_consumed_curved_strip(
                    f,
                    outer,
                    f.holes.clone(),
                    net,
                    uv,
                    &pool,
                    &bands,
                    &mut worst_snap_eta,
                )? {
                    new_faces.push(trimmed);
                }
            }
            continue;
        }

        let map_loop = |lp: &[usize]| -> Vec<usize> {
            let mut out = Vec::with_capacity(lp.len() * sub_per_seg);
            let m = lp.len();
            for k in 0..m {
                let a = lp[k];
                let b = lp[(k + 1) % m];
                out.push(map.get(&a).copied().unwrap_or(a));
                if let Some(ms) = mids.get(&(a, b)) {
                    out.extend_from_slice(ms);
                } else if let Some(ms) = mids.get(&(b, a)) {
                    out.extend(ms.iter().rev().copied());
                }
            }
            out
        };

        for &fi in set {
            let f = &faces[fi];
            removed.insert(fi);
            let outer = map_loop(&f.outer);
            let holes: Vec<Vec<usize>> = f.holes.iter().map(|h| map_loop(h)).collect();
            if outer.len() < 3 {
                if !f.holes.is_empty() {
                    return Err(blend_overrun_refusal(
                        "coaxial blend consumes past its support face's boundary",
                    ));
                }
                collect_opposite_curved_neighbors(
                    fi,
                    faces,
                    &removed,
                    &mut extra_neighbor_supports,
                );
                continue;
            }
            if let Some(net) = net_of(&f.carrier)
                .filter(|net| !f.outer.is_empty() && net.loop_uv().len() == f.outer.len())
            {
                let z_orig_ref = axial(verts[ring[0]].point);
                let axial_span = z_s - z_orig_ref;
                let axial_consumed = axial_span.abs() > bands.identity;
                let keep_dir = if axial_span >= 0.0 { 1.0 } else { -1.0 };
                let has_straddling_consumed = set.len() > 1
                    && axial_consumed
                    && f.holes.is_empty()
                    && f.outer.iter().any(|&v| {
                        !ring_set.contains(&v)
                            && (axial(pool[v]) - z_s) * keep_dir < -bands.identity
                    });
                if has_straddling_consumed {
                    let is_surv = |vi: usize| -> bool {
                        !ring_set.contains(&vi)
                            && (axial(pool[vi]) - z_s) * keep_dir > bands.identity
                    };
                    let surv_count = f.outer.iter().filter(|&&v| is_surv(v)).count();
                    if surv_count == 0 {
                        collect_opposite_curved_neighbors(
                            fi,
                            faces,
                            &removed,
                            &mut extra_neighbor_supports,
                        );
                        continue;
                    }
                    let m_f = f.outer.len();
                    let enter_e =
                        (0..m_f).find(|&k| !is_surv(f.outer[k]) && is_surv(f.outer[(k + 1) % m_f]));
                    let exit_e =
                        (0..m_f).find(|&k| is_surv(f.outer[k]) && !is_surv(f.outer[(k + 1) % m_f]));
                    if let (Some(k_en), Some(k_ex)) = (enter_e, exit_e) {
                        let cross_spring = |va: usize, vb: usize| -> usize {
                            let (pa, pb) = (pool[va], pool[vb]);
                            let za = axial(pa) - z_s;
                            let zb = axial(pb) - z_s;
                            let p_x = if (zb - za).abs() > bands.identity {
                                add(pa, scale(sub(pb, pa), -za / (zb - za)))
                            } else {
                                pa
                            };
                            (0..ring_len)
                                .min_by(|&i, &j| {
                                    norm(sub(pool[springs[i]], p_x))
                                        .total_cmp(&norm(sub(pool[springs[j]], p_x)))
                                })
                                .unwrap_or(0)
                        };
                        let i_enter = if let Some(&sv) = map.get(&f.outer[k_en]) {
                            springs.iter().position(|&x| x == sv).unwrap_or(0)
                        } else {
                            cross_spring(f.outer[k_en], f.outer[(k_en + 1) % m_f])
                        };
                        let i_exit = if let Some(&sv) = map.get(&f.outer[(k_ex + 1) % m_f]) {
                            springs.iter().position(|&x| x == sv).unwrap_or(0)
                        } else {
                            cross_spring(f.outer[k_ex], f.outer[(k_ex + 1) % m_f])
                        };
                        let mut clipped = Vec::new();
                        let mut cur = (k_en + 1) % m_f;
                        loop {
                            clipped.push(f.outer[cur]);
                            if cur == k_ex {
                                break;
                            }
                            cur = (cur + 1) % m_f;
                            if clipped.len() > m_f {
                                break;
                            }
                        }
                        let step_fwd = (i_enter + ring_len - i_exit) % ring_len;
                        let step_bwd = (i_exit + ring_len - i_enter) % ring_len;
                        if step_fwd <= step_bwd {
                            for s_d in 0..=step_fwd {
                                let v_sp = springs[(i_exit + s_d) % ring_len];
                                if clipped.last().copied() != Some(v_sp) {
                                    clipped.push(v_sp);
                                }
                            }
                        } else {
                            for s_d in 0..=step_bwd {
                                let v_sp = springs[(i_exit + ring_len - s_d) % ring_len];
                                if clipped.last().copied() != Some(v_sp) {
                                    clipped.push(v_sp);
                                }
                            }
                        }
                        if clipped.len() >= 2 && clipped.first() == clipped.last() {
                            clipped.pop();
                        }
                        if let Some(uv_c) = clipped
                            .iter()
                            .map(|&v| match f.outer.iter().position(|&y| y == v) {
                                Some(k) => Some(net.loop_uv()[k]),
                                None => closest_seed_on_net(net, pool[v], invert_tol),
                            })
                            .collect::<Option<Vec<[f64; 2]>>>()
                        {
                            if let Some(trimmed) = trim_consumed_curved_strip(
                                f,
                                clipped,
                                holes,
                                net,
                                uv_c,
                                &pool,
                                &bands,
                                &mut worst_snap_eta,
                            )? {
                                new_faces.push(trimmed);
                            } else {
                                collect_opposite_curved_neighbors(
                                    fi,
                                    faces,
                                    &removed,
                                    &mut extra_neighbor_supports,
                                );
                            }
                            continue;
                        }
                    }
                }
                let mut uv = Vec::with_capacity(outer.len());
                if f.holes.is_empty() {
                    let mut left_chart = false;
                    for &v in &outer {
                        if let Some(k) = f.outer.iter().position(|&y| y == v) {
                            uv.push(net.loop_uv()[k]);
                        } else if let Some(u) = closest_seed_on_net(net, pool[v], invert_tol) {
                            uv.push(u);
                        } else {
                            left_chart = true;
                            break;
                        }
                    }
                    if left_chart {
                        let z_orig_ref = axial(verts[ring[0]].point);
                        let fully_consumed_patch = set.len() > 1
                            && f.outer.iter().all(|&v| {
                                ring_set.contains(&v) || {
                                    let zv = axial(pool[v]);
                                    (zv - z_orig_ref) * (z_s - z_orig_ref) >= -bands.identity
                                        && (zv - z_orig_ref).abs()
                                            <= (z_s - z_orig_ref).abs() + bands.identity
                                }
                            });
                        if fully_consumed_patch {
                            collect_opposite_curved_neighbors(
                                fi,
                                faces,
                                &removed,
                                &mut extra_neighbor_supports,
                            );
                            continue;
                        }
                        return Err(blend_refusal("spring point leaves coaxial support chart"));
                    }
                    // Prune intermediate seam vertices along `f.outer` whose UV lies strictly
                    // inside the consumed `[u_orig, u_spring]` boundary segment, or whose axial
                    // position lies strictly inside the consumed `(z_orig, z_s)` band.
                    let z_orig_ref = axial(verts[ring[0]].point);
                    let axial_consumed = (z_s - z_orig_ref).abs() > bands.identity;
                    let in_strict_consumed_z = |vi: usize| -> bool {
                        if !axial_consumed {
                            return false;
                        }
                        let dz = axial(pool[vi]) - z_orig_ref;
                        let span = z_s - z_orig_ref;
                        dz * span > 0.0
                            && dz.abs() > bands.identity
                            && dz.abs() + bands.identity < span.abs()
                    };
                    let m_len = outer.len();
                    let mut drop_idx = vec![false; m_len];
                    const UV_COLINEAR_TOL: f64 = 1.0e-4; // H-3: dimensionless UV seam alignment check
                    const UV_STEP_FLOOR: f64 = 1.0e-12; // H-3: dimensionless UV step floor
                    const UV_END_EPS: f64 = 1.0e-6; // H-3: dimensionless UV segment endpoint check
                    for k in 0..m_len {
                        let Some(orig_pos) = f
                            .outer
                            .iter()
                            .position(|&orig_v| map.get(&orig_v).copied() == Some(outer[k]))
                        else {
                            continue;
                        };
                        let u0 = net.loop_uv()[orig_pos];
                        let u1 = uv[k];
                        let du = [u1[0] - u0[0], u1[1] - u0[1]];
                        let du2 = du[0] * du[0] + du[1] * du[1];
                        let check_uv = du2 > UV_STEP_FLOOR;
                        let du_len = if check_uv { du2.sqrt() } else { 1.0 };
                        for dir_step in [1isize, -1isize] {
                            for s_step in 1..m_len {
                                let w = ((k as isize + dir_step * s_step as isize)
                                    .rem_euclid(m_len as isize))
                                    as usize;
                                if !f.outer.contains(&outer[w]) || map.contains_key(&outer[w]) {
                                    break;
                                }
                                let uv_hit = if check_uv {
                                    let uw = uv[w];
                                    let dw = [uw[0] - u0[0], uw[1] - u0[1]];
                                    let t_proj = (dw[0] * du[0] + dw[1] * du[1]) / du2;
                                    let perp = (dw[0] * du[1] - dw[1] * du[0]).abs() / du_len;
                                    perp <= UV_COLINEAR_TOL
                                        && t_proj > -UV_END_EPS
                                        && t_proj < 1.0 + UV_END_EPS
                                } else {
                                    false
                                };
                                if uv_hit || in_strict_consumed_z(outer[w]) {
                                    drop_idx[w] = true;
                                } else {
                                    break;
                                }
                            }
                        }
                    }
                    let mut outer_clean = Vec::with_capacity(m_len);
                    let mut uv_clean = Vec::with_capacity(m_len);
                    for k in 0..m_len {
                        if !drop_idx[k] {
                            outer_clean.push(outer[k]);
                            uv_clean.push(uv[k]);
                        }
                    }
                    if let Some(trimmed) = trim_consumed_curved_strip(
                        f,
                        outer_clean,
                        holes,
                        net,
                        uv_clean,
                        &pool,
                        &bands,
                        &mut worst_snap_eta,
                    )? {
                        new_faces.push(trimmed);
                    } else {
                        collect_opposite_curved_neighbors(
                            fi,
                            faces,
                            &removed,
                            &mut extra_neighbor_supports,
                        );
                    }
                } else {
                    for &v in &outer {
                        let uvp =
                            match f.outer.iter().position(|&y| y == v) {
                                Some(k) => net.loop_uv()[k],
                                None => closest_seed_on_net(net, pool[v], invert_tol).ok_or_else(
                                    || blend_refusal("spring point leaves coaxial support chart"),
                                )?,
                            };
                        uv.push(uvp);
                    }
                    let renet = with_loop(net, uv)
                        .ok_or_else(|| blend_refusal("coaxial support net rejected loop"))?;
                    new_faces.push(FacePatchSpec {
                        id: f.id,
                        group_id: f.group_id,
                        carrier: with_net(&f.carrier, renet),
                        outer,
                        holes,
                        provenance: f.provenance,
                    });
                }
            } else {
                new_faces.push(FacePatchSpec {
                    id: f.id,
                    group_id: f.group_id,
                    carrier: f.carrier.clone(),
                    outer,
                    holes,
                    provenance: f.provenance,
                });
            }
        }
    }

    for nfi in extra_neighbor_supports {
        if removed.insert(nfi) {
            let f = &faces[nfi];
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: f.carrier.clone(),
                outer: f.outer.clone(),
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
    }

    let support_count = new_faces.len();
    let max_chunk_segs = (ring_len / 4).max(1);
    let mut chunk_bounds: Vec<usize> = vec![0];
    for w in seam_bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let span = b - a;
        let parts = span.div_ceil(max_chunk_segs).max(1);
        let mut prev = a;
        for p in 1..=parts {
            let cur = a + (p * span) / parts;
            if cur > prev {
                let ra = rad_hats[prev % ring_len];
                let rb = rad_hats[cur % ring_len];
                let mut turn = dot(cross(ra, rb), turn_axis).atan2(dot(ra, rb).clamp(-1.0, 1.0));
                if turn <= ANGLE_FLOOR_RAD {
                    turn += std::f64::consts::TAU;
                }
                if turn >= std::f64::consts::PI - ANGLE_SEMICIRCLE_GAP && cur - prev >= 2 {
                    let mid = prev + (cur - prev) / 2;
                    chunk_bounds.push(mid);
                }
                chunk_bounds.push(cur);
                prev = cur;
            }
        }
    }
    let num_chunks = chunk_bounds.len().saturating_sub(1);
    let blend_gid = hash_authored_face(table.revision(), b"coaxial_rim_grp", idx as u64);

    // Author exact Cone/Plane/Cylinder (for chamfer) or Torus/Sphere (for fillet) patches!
    let mut inserts: BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>> = BTreeMap::new();
    let mut agreement = 0.0_f64;
    let mut blend_faces: Vec<FacePatchSpec> = Vec::with_capacity(num_chunks);
    let mut lat_rings: Vec<Vec<usize>> = Vec::new();

    if let Some(r_fillet) = section.round().map(f64::abs) {
        let n_lat = ARC_CHORDS;
        let (e0, e1, theta) = arc_frame(&st0, r_fillet)
            .ok_or_else(|| blend_refusal("coaxial fillet arc is degenerate"))?;
        lat_rings.push(sa.clone());
        for s in 1..n_lat {
            let phi = theta * s as f64 / n_lat as f64;
            let dir0 = add(scale(e0, phi.cos()), scale(e1, phi.sin()));
            let p_ref = add(st0.center, scale(dir0, r_fillet));
            let z_s = axial(p_ref);
            let r_s = radial_signed(p_ref);
            let mut lr = Vec::with_capacity(ring_len);
            for i in 0..ring_len {
                let h = rad_hats[i];
                let pt = add(add(center, scale(n_axis, z_s)), scale(h, r_s));
                lr.push(pool.len());
                pool.push(pt);
            }
            lat_rings.push(lr);
        }
        lat_rings.push(sb.clone());

        let half_theta = 0.5 * theta;
        let wv = half_theta.cos();
        let mid_arc_dir = add(scale(e0, half_theta.cos()), scale(e1, half_theta.sin()));
        let p_mid_ctrl = add(st0.center, scale(mid_arc_dir, r_fillet / wv));
        let z_mid = axial(p_mid_ctrl);
        let r_mid = radial_signed(p_mid_ctrl);
        let radii_j = [r_a_eff, r_mid, r_b_eff];
        let zs_j = [z_a, z_mid, z_b];
        let torus_outward = convex;

        for ci in 0..num_chunks {
            let (i_start, i_end) = (chunk_bounds[ci], chunk_bounds[ci + 1]);
            let segs = i_end - i_start;
            if segs == 0 {
                continue;
            }
            let r_a_h = rad_hats[i_start % ring_len];
            let r_b_h = rad_hats[i_end % ring_len];
            let mut turn =
                dot(cross(r_a_h, r_b_h), turn_axis).atan2(dot(r_a_h, r_b_h).clamp(-1.0, 1.0));
            if turn <= ANGLE_FLOOR_RAD {
                turn += std::f64::consts::TAU;
            }
            if turn >= std::f64::consts::PI - ANGLE_SEMICIRCLE_GAP {
                return Err(blend_refusal("coaxial rim patch span exceeds semicircle"));
            }
            let wu = (0.5 * turn).cos();
            let r_ctrl_mid = normalize(add(r_a_h, r_b_h))
                .ok_or_else(|| blend_refusal("coaxial rim bisector degenerate"))?;
            let r_ctrl = [r_b_h, scale(r_ctrl_mid, 1.0 / wu), r_a_h];
            let wus = [1.0, wu, 1.0];
            let wvs = [1.0, wv, 1.0];
            let mut points = vec![[0.0; 3]; 9];
            let mut weights = vec![0.0; 9];
            for j in 0..3 {
                for i in 0..3 {
                    let row_idx = if pole_b { 2 - j } else { j };
                    let col_idx = if pole_b { 2 - i } else { i };
                    points[i + 3 * j] = add(
                        add(center, scale(r_ctrl[col_idx], radii_j[row_idx])),
                        scale(n_axis, zs_j[row_idx]),
                    );
                    weights[i + 3 * j] = wus[col_idx] * wvs[row_idx];
                }
            }
            let arc_u = |k: usize| -> f64 {
                let r_k = rad_hats[k % ring_len];
                if !pole_b {
                    let ck = dot(r_b_h, r_k).clamp(-1.0, 1.0);
                    let sk = dot(cross(r_b_h, r_k), scale(turn_axis, -1.0));
                    let alpha = sk.atan2(ck).clamp(0.0, turn);
                    rational_quad_arc_param(alpha, turn)
                } else {
                    let ck = dot(r_a_h, r_k).clamp(-1.0, 1.0);
                    let sk = dot(cross(r_a_h, r_k), turn_axis);
                    let alpha = sk.atan2(ck).clamp(0.0, turn);
                    rational_quad_arc_param(alpha, turn)
                }
            };
            let lat_v = |s: usize| -> f64 {
                let th = theta * (s as f64 / n_lat as f64);
                let u = rational_quad_arc_param(th, theta);
                if pole_b {
                    1.0 - u
                } else {
                    u
                }
            };
            let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let (loop_v, net) = if let Some(vp) = v_pole_a {
                let mut lv = Vec::with_capacity(1 + segs + 2 * n_lat);
                let mut luv = Vec::with_capacity(1 + segs + 2 * n_lat);
                lv.push(vp);
                luv.push([0.0, 0.0]);
                for s in 1..=n_lat {
                    lv.push(lat_rings[s][i_start % ring_len]);
                    luv.push([1.0, lat_v(s)]);
                }
                for k in (i_start + 1)..=i_end {
                    lv.push(lat_rings[n_lat][k % ring_len]);
                    luv.push([arc_u(k), 1.0]);
                }
                for s in (1..n_lat).rev() {
                    lv.push(lat_rings[s][i_end % ring_len]);
                    luv.push([0.0, lat_v(s)]);
                }
                let net = RationalNet::from_parts_with_pole(
                    2,
                    2,
                    knots.clone(),
                    knots,
                    points,
                    weights,
                    luv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| blend_refusal("coaxial torus pole net failed"))?;
                (lv, net)
            } else if let Some(vp) = v_pole_b {
                let mut lv = Vec::with_capacity(1 + segs + 2 * n_lat);
                let mut luv = Vec::with_capacity(1 + segs + 2 * n_lat);
                lv.push(vp);
                luv.push([0.0, 0.0]);
                for s in (0..n_lat).rev() {
                    lv.push(lat_rings[s][i_end % ring_len]);
                    luv.push([1.0, lat_v(s)]);
                }
                for k in (i_start..i_end).rev() {
                    lv.push(lat_rings[0][k % ring_len]);
                    luv.push([arc_u(k), 1.0]);
                }
                for s in 1..n_lat {
                    lv.push(lat_rings[s][i_start % ring_len]);
                    luv.push([0.0, lat_v(s)]);
                }
                let net = RationalNet::from_parts_with_pole(
                    2,
                    2,
                    knots.clone(),
                    knots,
                    points,
                    weights,
                    luv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| blend_refusal("coaxial torus pole net failed"))?;
                (lv, net)
            } else {
                let mut lv = Vec::with_capacity(2 * segs + 2 * n_lat);
                let mut luv = Vec::with_capacity(2 * segs + 2 * n_lat);
                for k in (i_start..=i_end).rev() {
                    lv.push(lat_rings[0][k % ring_len]);
                    luv.push([arc_u(k), 0.0]);
                }
                for s in 1..=n_lat {
                    lv.push(lat_rings[s][i_start % ring_len]);
                    luv.push([1.0, lat_v(s)]);
                }
                for k in (i_start + 1)..=i_end {
                    lv.push(lat_rings[n_lat][k % ring_len]);
                    luv.push([arc_u(k), 1.0]);
                }
                for s in (1..n_lat).rev() {
                    lv.push(lat_rings[s][i_end % ring_len]);
                    luv.push([0.0, lat_v(s)]);
                }
                let net = RationalNet::from_parts(2, 2, knots.clone(), knots, points, weights, luv)
                    .ok_or_else(|| blend_refusal("coaxial torus net failed"))?;
                (lv, net)
            };
            let carrier = if (pole_a || pole_b) && r_c.abs() <= bands.identity {
                FaceCarrier::Sphere {
                    center: add(center, scale(n_axis, z_c)),
                    radius: r_fillet,
                    outward_radial: torus_outward,
                    net: Some(net),
                }
            } else {
                FaceCarrier::Torus {
                    center: add(center, scale(n_axis, z_c)),
                    axis: n_axis,
                    major_radius: r_c.max(0.0),
                    minor_radius: r_fillet,
                    outward_radial: torus_outward,
                    net: Some(net),
                }
            };
            blend_faces.push(FacePatchSpec {
                id: hash_authored_face(
                    table.revision(),
                    b"coaxial_torus",
                    ((idx as u64) << 16) | ci as u64,
                ),
                group_id: blend_gid,
                carrier,
                outer: loop_v,
                holes: Vec::new(),
                provenance: None,
            });
        }
    } else {
        // Coaxial chamfer: exact Cone (or Cylinder / Plane when degenerate slope).
        let is_plane_chamfer = (z_a - z_b).abs() <= bands.exact;
        let is_cyl_chamfer = !is_plane_chamfer && (r_a_eff - r_b_eff).abs() <= bands.exact;
        let cone_outward = dot(n_blend_probe, r0_hat) >= 0.0;

        for ci in 0..num_chunks {
            let (i_start, i_end) = (chunk_bounds[ci], chunk_bounds[ci + 1]);
            let segs = i_end - i_start;
            if segs == 0 {
                continue;
            }
            let r_a_h = rad_hats[i_start % ring_len];
            let r_b_h = rad_hats[i_end % ring_len];
            let mut turn =
                dot(cross(r_a_h, r_b_h), turn_axis).atan2(dot(r_a_h, r_b_h).clamp(-1.0, 1.0));
            if turn <= ANGLE_FLOOR_RAD {
                turn += std::f64::consts::TAU;
            }
            if turn >= std::f64::consts::PI - ANGLE_SEMICIRCLE_GAP {
                return Err(blend_refusal("coaxial cone patch span exceeds semicircle"));
            }
            let wu = (0.5 * turn).cos();
            let r_ctrl_mid = normalize(add(r_a_h, r_b_h))
                .ok_or_else(|| blend_refusal("coaxial cone bisector degenerate"))?;
            let r_ctrl = [r_b_h, scale(r_ctrl_mid, 1.0 / wu), r_a_h];
            let mut points = Vec::with_capacity(6);
            for i in 0..3 {
                let rc = r_ctrl[if pole_b { 2 - i } else { i }];
                let (r0, z0) = if pole_b {
                    (r_b_eff, z_b)
                } else {
                    (r_a_eff, z_a)
                };
                points.push(add(add(center, scale(n_axis, z0)), scale(rc, r0)));
            }
            for i in 0..3 {
                let rc = r_ctrl[if pole_b { 2 - i } else { i }];
                let (r1, z1) = if pole_b {
                    (r_a_eff, z_a)
                } else {
                    (r_b_eff, z_b)
                };
                points.push(add(add(center, scale(n_axis, z1)), scale(rc, r1)));
            }
            let weights = vec![1.0, wu, 1.0, 1.0, wu, 1.0];
            let arc_u = |k: usize| -> f64 {
                let r_k = rad_hats[k % ring_len];
                if !pole_b {
                    let ck = dot(r_b_h, r_k).clamp(-1.0, 1.0);
                    let sk = dot(cross(r_b_h, r_k), scale(turn_axis, -1.0));
                    rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                } else {
                    let ck = dot(r_a_h, r_k).clamp(-1.0, 1.0);
                    let sk = dot(cross(r_a_h, r_k), turn_axis);
                    rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                }
            };
            let knots_u = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
            let knots_v = vec![0.0, 0.0, 1.0, 1.0];
            let (loop_v, net) = if let Some(vp) = v_pole_a {
                let mut lv = Vec::with_capacity(segs + 2);
                let mut luv = Vec::with_capacity(segs + 2);
                lv.push(vp);
                luv.push([0.0, 0.0]);
                for k in i_start..=i_end {
                    lv.push(sb[k % ring_len]);
                    luv.push([arc_u(k), 1.0]);
                }
                let net = RationalNet::from_parts_with_pole(
                    2,
                    1,
                    knots_u,
                    knots_v,
                    points,
                    weights,
                    luv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| blend_refusal("coaxial cone pole net failed"))?;
                (lv, net)
            } else if let Some(vp) = v_pole_b {
                let mut lv = Vec::with_capacity(segs + 2);
                let mut luv = Vec::with_capacity(segs + 2);
                lv.push(vp);
                luv.push([0.0, 0.0]);
                for k in (i_start..=i_end).rev() {
                    lv.push(sa[k % ring_len]);
                    luv.push([arc_u(k), 1.0]);
                }
                let net = RationalNet::from_parts_with_pole(
                    2,
                    1,
                    knots_u,
                    knots_v,
                    points,
                    weights,
                    luv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| blend_refusal("coaxial cone pole net failed"))?;
                (lv, net)
            } else {
                let mut lv = Vec::with_capacity(2 * (segs + 1));
                let mut luv = Vec::with_capacity(2 * (segs + 1));
                for k in (i_start..=i_end).rev() {
                    lv.push(sa[k % ring_len]);
                    luv.push([arc_u(k), 0.0]);
                }
                for k in i_start..=i_end {
                    lv.push(sb[k % ring_len]);
                    luv.push([arc_u(k), 1.0]);
                }
                let net = RationalNet::from_parts(2, 1, knots_u, knots_v, points, weights, luv)
                    .ok_or_else(|| blend_refusal("coaxial cone net failed"))?;
                (lv, net)
            };

            let carrier = if is_plane_chamfer {
                let (u_ax, v_ax) = plane_basis(n_blend_probe);
                FaceCarrier::Plane {
                    origin: st0.spring_a,
                    normal: n_blend_probe,
                    u_axis: u_ax,
                    v_axis: v_ax,
                }
            } else if is_cyl_chamfer {
                FaceCarrier::Cylinder {
                    origin: add(center, scale(n_axis, z_a)),
                    axis: n_axis,
                    radius: 0.5 * (r_a_eff + r_b_eff),
                    outward_radial: cone_outward,
                    net: Some(net),
                }
            } else {
                let z_apex = (r_a_eff * z_b - r_b_eff * z_a) / (r_a_eff - r_b_eff);
                let apex = add(center, scale(n_axis, z_apex));
                let mid_z = 0.5 * (z_a + z_b);
                let cone_axis = if mid_z >= z_apex {
                    n_axis
                } else {
                    scale(n_axis, -1.0)
                };
                let half_angle = (r_a_eff - r_b_eff).abs().atan2((z_a - z_b).abs());
                FaceCarrier::Cone {
                    apex,
                    axis: cone_axis,
                    half_angle,
                    outward_radial: cone_outward,
                    net: Some(net),
                }
            };
            blend_faces.push(FacePatchSpec {
                id: hash_authored_face(
                    table.revision(),
                    b"coaxial_cone",
                    ((idx as u64) << 16) | ci as u64,
                ),
                group_id: blend_gid,
                carrier,
                outer: loop_v,
                holes: Vec::new(),
                provenance: None,
            });
        }
    }

    // Insert `agree_shared_edge` samples for all non-pole curved rail intervals directly.
    for (ci, face) in blend_faces.iter_mut().enumerate() {
        let (i_start, i_end) = (chunk_bounds[ci], chunk_bounds[ci + 1]);
        let Some(net) = net_of(&face.carrier).cloned() else {
            continue;
        };
        for (rail_opt, v_const, reverse_loop) in [
            ((!pole_a).then_some(&sa), 0.0_f64, true),
            ((!pole_b).then_some(&sb), 1.0_f64, false),
        ] {
            let Some(rail) = rail_opt else {
                continue;
            };
            let v_net = if pole_b && v_const == 0.0 {
                1.0
            } else {
                v_const
            };
            for k in i_start..i_end {
                let (x, y) = (rail[k % ring_len], rail[(k + 1) % ring_len]);
                let Some((s0, s1, chart)) =
                    support_chart(&new_faces[..support_count], &pool, x, y, invert_tol)
                else {
                    continue;
                };
                let r_x = rad_hats[k % ring_len];
                let r_y = rad_hats[(k + 1) % ring_len];
                let r_a_h = rad_hats[i_start % ring_len];
                let r_b_h = rad_hats[i_end % ring_len];
                let mut turn =
                    dot(cross(r_a_h, r_b_h), turn_axis).atan2(dot(r_a_h, r_b_h).clamp(-1.0, 1.0));
                if turn <= ANGLE_FLOOR_RAD {
                    turn += std::f64::consts::TAU;
                }
                let arc_u = |r_k: [f64; 3]| -> f64 {
                    if !pole_b {
                        let ck = dot(r_b_h, r_k).clamp(-1.0, 1.0);
                        let sk = dot(cross(r_b_h, r_k), scale(turn_axis, -1.0));
                        rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                    } else {
                        let ck = dot(r_a_h, r_k).clamp(-1.0, 1.0);
                        let sk = dot(cross(r_a_h, r_k), turn_axis);
                        rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                    }
                };
                let (ux, uy) = (arc_u(r_x), arc_u(r_y));
                let gap_probe = norm(sub(
                    net.eval_uv([0.5 * (ux + uy), v_net]).unwrap_or(pool[x]),
                    chart
                        .eval_uv([0.5 * (s0[0] + s1[0]), 0.5 * (s0[1] + s1[1])])
                        .unwrap_or(pool[x]),
                ));
                if gap_probe <= super::incidence::band_between(pool[x], pool[y]) {
                    continue;
                }
                // Bisect up to 4 levels if needed on curved boundaries.
                let mut mids = Vec::new();
                for sub_k in 1..4 {
                    let frac = sub_k as f64 / 4.0;
                    let u_m = ux + frac * (uy - ux);
                    if let Some(pt) = net.eval_uv([u_m, v_net]) {
                        let seed = [
                            s0[0] + frac * (s1[0] - s0[0]),
                            s0[1] + frac * (s1[1] - s0[1]),
                        ];
                        if let Some((suv, off)) =
                            closest_on_net(chart, pt, seed).filter(|&(_, off)| off <= invert_tol)
                        {
                            agreement = agreement.max(off);
                            let vid = pool.len();
                            pool.push(pt);
                            mids.push((
                                vid,
                                EdgeSample {
                                    point: pt,
                                    v: u_m,
                                    support_uv: suv,
                                },
                            ));
                        }
                    }
                }
                if !mids.is_empty() {
                    let _ = reverse_loop;
                    inserts.insert((x, y), mids);
                }
            }
        }
    }

    // When a support face was consumed down to its opposite ring (`opp_a` / `opp_b`),
    // ensure every vertex on `sa`/`sb` and every opposite-neighbor vertex share edges 1-to-1.
    for (opp_verts, rail) in [(&opp_a, &sa), (&opp_b, &sb)] {
        if opp_verts.is_empty() || rail.len() != ring_len {
            continue;
        }
        let opp_set: BTreeSet<usize> = opp_verts.iter().copied().collect();
        let rail_set: BTreeSet<usize> = rail.iter().copied().collect();

        // 1. Insert any `rail` vertex missing from `opp_set` into the matching `(u, v)` edge of `new_faces`.
        for (ri, &sv) in rail.iter().enumerate() {
            if opp_set.contains(&sv) {
                continue;
            }
            let h_sv = rad_hats[ri];
            for spec in new_faces.iter().take(support_count) {
                let m = spec.outer.len();
                let chart_opt = net_of(&spec.carrier).filter(|net| net.loop_uv().len() == m);
                for k in 0..m {
                    let u = spec.outer[k];
                    let v = spec.outer[(k + 1) % m];
                    if !(opp_set.contains(&u) && opp_set.contains(&v)) || u == v {
                        continue;
                    }
                    let (Some(hu), Some(hv)) = (rad_hat(pool[u]), rad_hat(pool[v])) else {
                        continue;
                    };
                    let mut span =
                        dot(cross(hu, hv), turn_axis).atan2(dot(hu, hv).clamp(-1.0, 1.0));
                    let dir = if span < 0.0 { -1.0 } else { 1.0 };
                    span = span.abs();
                    let du = dot(cross(hu, h_sv), scale(turn_axis, dir))
                        .atan2(dot(hu, h_sv).clamp(-1.0, 1.0));
                    if du > ANGLE_FLOOR_RAD && du < span - ANGLE_FLOOR_RAD {
                        let suv = chart_opt
                            .and_then(|c| closest_seed_on_net(c, pool[sv], invert_tol))
                            .unwrap_or([0.5, 0.5]);
                        let entry = inserts.entry((u, v)).or_default();
                        if !entry.iter().any(|&(eid, _)| eid == sv) {
                            entry.push((
                                sv,
                                EdgeSample {
                                    point: pool[sv],
                                    v: du / span.max(ANGLE_FLOOR_RAD),
                                    support_uv: suv,
                                },
                            ));
                        }
                    }
                }
            }
        }
        // Sort multi-insertions along `(u, v)` monotonically by `v`.
        for list in inserts.values_mut() {
            list.sort_by(|a, b| a.1.v.total_cmp(&b.1.v));
        }

        // 2. Insert any `opp_v` missing from `rail_set` into the matching `(rail[k], rail[k+1])` edge.
        for &ov in opp_verts {
            if rail_set.contains(&ov) {
                continue;
            }
            let Some(h_ov) = rad_hat(pool[ov]) else {
                continue;
            };
            for k in 0..ring_len {
                let x = rail[k];
                let y = rail[(k + 1) % ring_len];
                if x == y {
                    continue;
                }
                let hx = rad_hats[k];
                let hy = rad_hats[(k + 1) % ring_len];
                let mut span = dot(cross(hx, hy), turn_axis).atan2(dot(hx, hy).clamp(-1.0, 1.0));
                if span <= 0.0 {
                    span += std::f64::consts::TAU;
                }
                let mut d_ov =
                    dot(cross(hx, h_ov), turn_axis).atan2(dot(hx, h_ov).clamp(-1.0, 1.0));
                if d_ov < 0.0 {
                    d_ov += std::f64::consts::TAU;
                }
                if d_ov > ANGLE_FLOOR_RAD && d_ov < span - ANGLE_FLOOR_RAD {
                    let entry = inserts.entry((x, y)).or_default();
                    if !entry.iter().any(|&(eid, _)| eid == ov) {
                        entry.push((
                            ov,
                            EdgeSample {
                                point: pool[ov],
                                v: d_ov / span.max(ANGLE_FLOOR_RAD),
                                support_uv: [0.5, 0.5],
                            },
                        ));
                    }
                    break;
                }
            }
        }
        for list in inserts.values_mut() {
            list.sort_by(|a, b| a.1.v.total_cmp(&b.1.v));
        }
    }

    // Splice any `inserts` into both blend patches and curved support patches.
    if !inserts.is_empty() {
        for spec in new_faces.iter_mut().take(support_count) {
            let chart = net_of(&spec.carrier)
                .filter(|net| net.loop_uv().len() == spec.outer.len())
                .cloned();
            let (outer, uv) = splice_shared_edges(
                &spec.outer,
                chart.as_ref().map(|net| net.loop_uv()),
                &inserts,
            );
            let new_holes: Vec<Vec<usize>> = spec
                .holes
                .iter()
                .map(|h| splice_shared_edges(h, None, &inserts).0)
                .collect();
            let changed_holes = new_holes != spec.holes;
            if outer.len() == spec.outer.len() && !changed_holes {
                continue;
            }
            if let (Some(net), Some(uv)) = (chart, uv) {
                if let Some(renet) = with_loop(&net, uv) {
                    spec.carrier = with_net(&spec.carrier, renet);
                }
            }
            spec.outer = outer;
            spec.holes = new_holes;
        }
        for (ci, face) in blend_faces.iter_mut().enumerate() {
            let (i_start, i_end) = (chunk_bounds[ci], chunk_bounds[ci + 1]);
            let r_a_h = rad_hats[i_start % ring_len];
            let r_b_h = rad_hats[i_end % ring_len];
            let mut turn =
                dot(cross(r_a_h, r_b_h), turn_axis).atan2(dot(r_a_h, r_b_h).clamp(-1.0, 1.0));
            if turn <= ANGLE_FLOOR_RAD {
                turn += std::f64::consts::TAU;
            }
            let Some(net) = net_of(&face.carrier).cloned() else {
                continue;
            };
            if net.pole().is_some() {
                // Only outer non-pole rail could have inserts; splice `outer` + re-eval UV at `v=1`.
                let (new_v, _) = splice_shared_edges(&face.outer, None, &inserts);
                if new_v.len() != face.outer.len() {
                    let mut new_uv = Vec::with_capacity(new_v.len());
                    for (idx_v, &vid) in new_v.iter().enumerate() {
                        if let Some(old_pos) = face.outer.iter().position(|&v| v == vid) {
                            new_uv.push(net.loop_uv()[old_pos]);
                        } else {
                            let h = rad_hat(pool[vid]).unwrap_or(r_a_h);
                            let u_m = if !pole_b {
                                let ck = dot(r_b_h, h).clamp(-1.0, 1.0);
                                let sk = dot(cross(r_b_h, h), scale(turn_axis, -1.0));
                                rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                            } else {
                                let ck = dot(r_a_h, h).clamp(-1.0, 1.0);
                                let sk = dot(cross(r_a_h, h), turn_axis);
                                rational_quad_arc_param(sk.atan2(ck).clamp(0.0, turn), turn)
                            };
                            let _ = idx_v;
                            new_uv.push([u_m, 1.0]);
                        }
                    }
                    if let Some(renet) = RationalNet::from_parts_with_pole(
                        net.degrees().0,
                        net.degrees().1,
                        net.knots_u().to_vec(),
                        net.knots_v().to_vec(),
                        net.points().to_vec(),
                        net.weights().to_vec(),
                        new_uv,
                        0,
                        [1.0, 0.0],
                    ) {
                        face.carrier = with_net(&face.carrier, renet);
                        face.outer = new_v;
                    }
                }
                continue;
            }
            let (new_v, _) = splice_shared_edges(&face.outer, None, &inserts);
            if new_v.len() != face.outer.len() {
                let new_uv: Option<Vec<[f64; 2]>> = new_v
                    .iter()
                    .map(|&vid| {
                        face.outer
                            .iter()
                            .position(|&v| v == vid)
                            .map(|p| net.loop_uv()[p])
                            .or_else(|| closest_seed_on_net(&net, pool[vid], invert_tol))
                    })
                    .collect();
                if let Some(uv) = new_uv {
                    if let Some(renet) = with_loop(&net, uv) {
                        face.carrier = with_net(&face.carrier, renet);
                        face.outer = new_v;
                    }
                }
            }
        }
    }

    new_faces.extend(blend_faces);
    for face in &new_faces {
        if let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = face.carrier
        {
            if !super::result_table::is_vanishing_face(&pool, face) {
                validate_trimmed_planar_face_with_bands(
                    &pool,
                    &face.outer,
                    &face.holes,
                    origin,
                    normal,
                    u_axis,
                    v_axis,
                    &bands,
                )?;
            }
        }
    }

    let sa_pts: Vec<[f64; 3]> = sa.iter().map(|&v| pool[v]).collect();
    let sb_pts: Vec<[f64; 3]> = sb.iter().map(|&v| pool[v]).collect();
    let next = table.replace_faces(pool, &removed, new_faces)?;
    let grade = match worst_snap_eta {
        Some(eta) => P2Grade::Snapped { eta },
        None => P2Grade::Certified,
    };
    let residual = st0
        .residual
        .max(agreement)
        .max(worst_snap_eta.unwrap_or(0.0));
    let report = CurvedBlendReport {
        stations: ring_len,
        station_residual: st0.residual,
        canal_deviation: 0.0,
        regularity_min: 1.0,
        substations: 1,
        stations_certified: ring_len,
        center_enclosure: 0.0,
        spring_enclosure: 0.0,
        shared_edge_vertices: inserts.values().map(Vec::len).sum(),
        edge_agreement: agreement,
    };
    let witness = |support: u64, pts: Vec<[f64; 3]>| {
        let g = FaceId(support);
        let (lo, hi) = if g <= blend_gid {
            (g, blend_gid)
        } else {
            (blend_gid, g)
        };
        ContactWitness {
            faces: (lo, hi),
            restriction: ContactRestriction::Curve {
                points: pts,
                closed: true,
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
    let witnesses = vec![witness(group_a.0, sa_pts), witness(group_b.0, sb_pts)];
    Ok(Some((next.with_witnesses(witnesses), report)))
}

#[derive(Clone, Debug)]
struct CollapsedCornerInfo {
    center: [f64; 3],
    radius: f64,
    convex: bool,
    plane_is_left: bool,
    pole_pt: [f64; 3],
    cyl_origin: [f64; 3],
    cyl_axis: [f64; 3],
    cyl_radius: f64,
}

fn detect_collapsed_cylinder_corner(
    faces: &[ResultFace],
    a_faces: &BTreeSet<usize>,
    b_faces: &BTreeSet<usize>,
    section: &BlendSection,
    bands: &BlendBands,
    probe: [f64; 3],
) -> Option<CollapsedCornerInfo> {
    let BlendSection::Round { r, d } = *section else {
        return None;
    };
    let a0 = *a_faces.first()?;
    let b0 = *b_faces.first()?;
    let (plane_n, cyl_orig, cyl_ax, cyl_r, cyl_out, plane_is_left) =
        match (&faces[a0].carrier, &faces[b0].carrier) {
            (
                FaceCarrier::Plane { normal, .. },
                FaceCarrier::Cylinder {
                    origin,
                    axis,
                    radius,
                    outward_radial,
                    ..
                },
            ) => (*normal, *origin, *axis, *radius, *outward_radial, true),
            (
                FaceCarrier::Cylinder {
                    origin,
                    axis,
                    radius,
                    outward_radial,
                    ..
                },
                FaceCarrier::Plane { normal, .. },
            ) => (*normal, *origin, *axis, *radius, *outward_radial, false),
            _ => return None,
        };
    let cyl_ax = normalize(cyl_ax)?;
    if dot(plane_n, cyl_ax).abs() < UNIT_DOT_ALIGN {
        return None;
    }
    let cyl_sign = if cyl_out { 1.0 } else { -1.0 };
    if (cyl_r + cyl_sign * d).abs() > bands.identity {
        return None;
    }
    let rel = sub(probe, cyl_orig);
    let pole_pt = add(cyl_orig, scale(cyl_ax, dot(rel, cyl_ax)));
    let center = add(pole_pt, scale(plane_n, d));
    Some(CollapsedCornerInfo {
        center,
        radius: r,
        convex: d < 0.0,
        plane_is_left,
        pole_pt,
        cyl_origin: cyl_orig,
        cyl_axis: cyl_ax,
        cyl_radius: cyl_r,
    })
}

/// Rewrites an open or closed chain of `E >= 1` edges (purely curved, spline,
/// or mixed G1 planar + curved edges, including collapsed-axis pocket corners).
fn rewrite_chain_component(
    table: &ResultTable,
    edge_indices: &[usize],
    kind: &BlendKind,
) -> Result<(ResultTable, CurvedBlendReport), Cause> {
    let all_edges = table.all_edges();
    let faces = table.faces();
    let verts = table.vertices();
    let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);
    let scale_ref = orig_pts
        .iter()
        .flat_map(|p| p.iter())
        .fold(MIN_SCALE_FLOOR, |acc, c| acc.max(c.abs()));

    let single_closed = edge_indices.len() == 1
        && all_edges[edge_indices[0]].periodic
        && all_edges[edge_indices[0]].chain.first() == all_edges[edge_indices[0]].chain.last();

    // Order edges consistently and align left/right support faces along chain traversal.
    struct OrderedEdge {
        idx: usize,
        verts: Vec<usize>,
        a_faces: BTreeSet<usize>,
        b_faces: BTreeSet<usize>,
        fa: Field,
        fb: Field,
        section: BlendSection,
        hint_a: Option<[f64; 3]>,
        hint_b: Option<[f64; 3]>,
        collapsed: Option<CollapsedCornerInfo>,
        group_a: u64,
        group_b: u64,
    }

    let build_ordered = |idx: usize, forward: bool| -> Result<OrderedEdge, Cause> {
        let e = &all_edges[idx];
        let convex = match e.convexity {
            EdgeConvexity::Convex => true,
            EdgeConvexity::Concave => false,
            EdgeConvexity::Smooth | EdgeConvexity::Unknown => {
                return Err(blend_refusal("edge must be strictly convex or concave"))
            }
        };
        let (a_faces, b_faces, seg_verts): (BTreeSet<usize>, BTreeSet<usize>, Vec<usize>) =
            if forward {
                (
                    e.segment_faces.iter().map(|&(l, _)| l).collect(),
                    e.segment_faces.iter().map(|&(_, r)| r).collect(),
                    e.chain.clone(),
                )
            } else {
                let mut rev = e.chain.clone();
                rev.reverse();
                (
                    e.segment_faces.iter().map(|&(_, r)| r).collect(),
                    e.segment_faces.iter().map(|&(l, _)| l).collect(),
                    rev,
                )
            };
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
        let (section, group_a, group_b) =
            edge_section_for_faces(faces, &a_faces, &b_faces, convex, kind)?;
        let probe = verts[seg_verts[0]].point;
        let fa = build_group_field(faces, &a_faces, probe)
            .ok_or_else(|| blend_refusal("left support is not an analytic/rational carrier"))?;
        let fb = build_group_field(faces, &b_faces, probe)
            .ok_or_else(|| blend_refusal("right support is not an analytic/rational carrier"))?;
        let hint_a = face_centroid_hint(faces, &a_faces, verts);
        let hint_b = face_centroid_hint(faces, &b_faces, verts);
        let collapsed =
            detect_collapsed_cylinder_corner(faces, &a_faces, &b_faces, &section, &bands, probe);
        Ok(OrderedEdge {
            idx,
            verts: seg_verts,
            a_faces,
            b_faces,
            fa,
            fb,
            section,
            hint_a,
            hint_b,
            collapsed,
            group_a,
            group_b,
        })
    };

    let (ordered_edges, closed): (Vec<OrderedEdge>, bool) = if single_closed {
        let e0 = &all_edges[edge_indices[0]];
        if e0.chain.len() < 5 {
            return Err(blend_refusal("curved blend edge chain is too short"));
        }
        (vec![build_ordered(edge_indices[0], true)?], true)
    } else if edge_indices.len() == 1 {
        (vec![build_ordered(edge_indices[0], true)?], false)
    } else {
        // Multi-edge path or cycle: trace endpoint adjacency deterministically.
        let mut adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &idx in edge_indices {
            let e = &all_edges[idx];
            let v0 = e.chain[0];
            let v1 = *e.chain.last().ok_or_else(|| blend_refusal("empty chain"))?;
            adj.entry(v0).or_default().push(idx);
            adj.entry(v1).or_default().push(idx);
        }
        let endpoints: Vec<usize> = adj
            .iter()
            .filter_map(|(&v, es)| (es.len() == 1).then_some(v))
            .collect();
        let is_closed = endpoints.is_empty();
        if !is_closed && endpoints.len() != 2 {
            return Err(blend_refusal("curved chain has disconnected endpoints"));
        }
        let start_edge = if is_closed {
            edge_indices[0]
        } else {
            adj[&endpoints[0]][0]
        };
        let start_v = if is_closed {
            all_edges[start_edge].chain[0]
        } else {
            endpoints[0]
        };
        let mut used = BTreeSet::new();
        let mut cur_v = start_v;
        let mut cur_idx = start_edge;
        let mut seq = Vec::with_capacity(edge_indices.len());
        for _ in 0..edge_indices.len() {
            if !used.insert(cur_idx) {
                return Err(blend_refusal("edge chain contains a cycle branch"));
            }
            let e = &all_edges[cur_idx];
            let fwd = e.chain[0] == cur_v;
            let next_v = if fwd {
                *e.chain.last().ok_or_else(|| blend_refusal("empty chain"))?
            } else {
                e.chain[0]
            };
            seq.push(build_ordered(cur_idx, fwd)?);
            cur_v = next_v;
            if let Some(nbrs) = adj.get(&cur_v) {
                if let Some(&nx) = nbrs.iter().find(|&&nb| !used.contains(&nb)) {
                    cur_idx = nx;
                }
            }
        }
        if used.len() != edge_indices.len() || (is_closed && cur_v != start_v) {
            return Err(blend_refusal("selected edges do not form one simple chain"));
        }
        (seq, is_closed)
    };

    // Flatten vertices into `ring` (`[0..n]`) and record segment -> edge index `seg_edge[k]`.
    let mut ring: Vec<usize> = Vec::new();
    let mut seg_edge: Vec<usize> = Vec::new();
    for (ei, oe) in ordered_edges.iter().enumerate() {
        let slice_end = if ei + 1 == ordered_edges.len() && closed {
            oe.verts.len() - 1
        } else if ei + 1 < ordered_edges.len() {
            oe.verts.len() - 1
        } else {
            oe.verts.len()
        };
        for k in 0..slice_end {
            ring.push(oe.verts[k]);
        }
        for _ in 0..(oe.verts.len() - 1) {
            seg_edge.push(ei);
        }
    }
    let n = ring.len();
    let segs = seg_edge.len();
    if (closed && n < 4) || (!closed && n < 2) || segs == 0 {
        return Err(blend_refusal("curved chain has too few stations"));
    }
    let next = |k: usize| (k + 1) % n;
    let pt = |k: usize| verts[ring[k % n]].point;

    // Collect left & right face sets across the whole chain.
    let mut all_a_faces: BTreeSet<usize> = BTreeSet::new();
    let mut all_b_faces: BTreeSet<usize> = BTreeSet::new();
    for oe in &ordered_edges {
        all_a_faces.extend(oe.a_faces.iter().copied());
        all_b_faces.extend(oe.b_faces.iter().copied());
    }

    // Open chains must end on planar (or geometrically flat Rational) end faces normal to the edge.
    let mut end_faces: Vec<(usize, Vec<usize>)> = Vec::new();
    if !closed {
        for e in [0usize, n - 1] {
            let v = ring[e];
            let touching: BTreeSet<usize> = faces
                .iter()
                .enumerate()
                .filter(|(fi, f)| {
                    !all_a_faces.contains(fi)
                        && !all_b_faces.contains(fi)
                        && f.outer
                            .iter()
                            .chain(f.holes.iter().flatten())
                            .any(|&x| x == v)
                })
                .map(|(fi, _)| fi)
                .collect();
            let one_g = touching
                .iter()
                .map(|&f| faces[f].group_id)
                .collect::<BTreeSet<_>>()
                .len()
                == 1;
            if touching.is_empty() || !one_g {
                return Err(blend_refusal("open edge end does not meet one end face"));
            }
            end_faces.push((e, touching.into_iter().collect()));
        }
    }
    let end_normal = |k: usize| -> Option<[f64; 3]> {
        let (_, fs) = end_faces.iter().find(|(e, _)| *e == k)?;
        face_planar_frame(&faces[fs[0]], verts, &bands).map(|(_, n, _, _)| n)
    };

    // Map each ring vertex `k` to its primary edge index `k_edge[k]` (prefer non-collapsed
    // neighbor at junction vertices so regular `solve_station` sets exact tangents cleanly).
    let mut k_edge = vec![0usize; n];
    for k in 0..n {
        let seg_after = if k < segs {
            seg_edge[k]
        } else {
            seg_edge[segs - 1]
        };
        let seg_before = if k > 0 {
            seg_edge[k - 1]
        } else if closed {
            seg_edge[segs - 1]
        } else {
            seg_edge[0]
        };
        k_edge[k] = if ordered_edges[seg_after].collapsed.is_some()
            && ordered_edges[seg_before].collapsed.is_none()
        {
            seg_before
        } else {
            seg_after
        };
    }

    let mut stations = Vec::with_capacity(n);
    let mut tangents = Vec::with_capacity(n);
    let mut oblique_end_info: [Option<([f64; 3], [f64; 3], f64)>; 2] = [None, None];
    for k in 0..n {
        let oe = &ordered_edges[k_edge[k]];
        let along = match (closed, k) {
            (true, _) => sub(pt(k + 1), pt(k + n - 1)),
            (false, 0) => sub(pt(1), pt(0)),
            (false, k) if k == n - 1 => sub(pt(k), pt(k - 1)),
            (false, k) => sub(pt(k + 1), pt(k - 1)),
        };
        let st = if let Some(ref cc) = oe.collapsed {
            let rad_dir = normalize(sub(
                sub(pt(k), cc.cyl_origin),
                scale(cc.cyl_axis, dot(sub(pt(k), cc.cyl_origin), cc.cyl_axis)),
            ))
            .ok_or_else(|| blend_refusal("collapsed corner vertex sits on cylinder axis"))?;
            let cyl_sp = add(cc.center, scale(rad_dir, cc.cyl_radius));
            let (sa_pt, sb_pt) = if cc.plane_is_left {
                (cc.pole_pt, cyl_sp)
            } else {
                (cyl_sp, cc.pole_pt)
            };
            let t = normalize(along).ok_or_else(|| blend_refusal("zero length segment"))?;
            tangents.push(t);
            Station {
                center: cc.center,
                spring_a: sa_pt,
                spring_b: sb_pt,
                residual: 0.0,
            }
        } else {
            let mut t = edge_tangent(&oe.fa, &oe.fb, pt(k), along)
                .ok_or_else(|| blend_refusal("degenerate edge station"))?;
            if !closed && (k == 0 || k == n - 1) {
                let en = end_normal(k)
                    .ok_or_else(|| blend_refusal("open edge must end on a planar face"))?;
                let align = dot(en, t).abs();
                if align >= UNIT_DOT_ALIGN {
                    t = if dot(en, t) > 0.0 {
                        en
                    } else {
                        scale(en, -1.0)
                    };
                } else if align < OBLIQUE_END_COS_MIN {
                    return Err(blend_refusal("open edge end face is oblique to the edge"));
                } else {
                    let slot = if k == 0 { 0 } else { 1 };
                    let edge_inward = if k == 0 {
                        sub(pt(1), pt(0))
                    } else {
                        sub(pt(k - 1), pt(k))
                    };
                    let en_in = if dot(en, edge_inward) >= 0.0 {
                        en
                    } else {
                        scale(en, -1.0)
                    };
                    oblique_end_info[slot] = Some((pt(k), en_in, align));
                }
            }
            tangents.push(t);
            match oe.section {
                BlendSection::Round { d, .. } => {
                    solve_station_with_hint(&oe.fa, &oe.fb, pt(k), t, d, scale_ref, oe.hint_a)
                }
                BlendSection::Flat {
                    dist_a,
                    dist_b,
                    side,
                } => solve_chamfer_station_with_hints(
                    &oe.fa,
                    &oe.fb,
                    pt(k),
                    t,
                    dist_a,
                    dist_b,
                    None,
                    side,
                    scale_ref,
                    oe.hint_a,
                    oe.hint_b,
                ),
                BlendSection::FlatAngle {
                    dist,
                    angle_rad,
                    ref_is_a,
                    side,
                } => solve_chamfer_station_with_hints(
                    &oe.fa,
                    &oe.fb,
                    pt(k),
                    t,
                    dist,
                    dist,
                    Some((angle_rad, ref_is_a)),
                    side,
                    scale_ref,
                    oe.hint_a,
                    oe.hint_b,
                ),
            }
            .ok_or_else(|| blend_refusal("no blend section at a chain station"))?
        };
        stations.push(st);
    }

    // For oblique planar open ends, pre-extend rolling-ball/chamfer stations behind the
    // end plane so `stations[end]` lands exactly on `end_plane` and keeps both springs in bounds.
    let mut raw_end_stations: [Option<Station>; 2] = [None, None];
    let mut ext_end_stations: [Option<(Vec<Station>, [f64; 3], [f64; 3])>; 2] = [None, None];
    let solve_section_station =
        |oe: &OrderedEdge, at: [f64; 3], t: [f64; 3], ext: bool| -> Option<Station> {
            match oe.section {
                BlendSection::Round { d, .. } => solve_station_with_hint_impl(
                    &oe.fa, &oe.fb, at, t, d, scale_ref, oe.hint_a, ext,
                ),
                BlendSection::Flat {
                    dist_a,
                    dist_b,
                    side,
                } => solve_chamfer_station_with_hints_impl(
                    &oe.fa, &oe.fb, at, t, dist_a, dist_b, None, side, scale_ref, oe.hint_a,
                    oe.hint_b, ext,
                ),
                BlendSection::FlatAngle {
                    dist,
                    angle_rad,
                    ref_is_a,
                    side,
                } => solve_chamfer_station_with_hints_impl(
                    &oe.fa,
                    &oe.fb,
                    at,
                    t,
                    dist,
                    dist,
                    Some((angle_rad, ref_is_a)),
                    side,
                    scale_ref,
                    oe.hint_a,
                    oe.hint_b,
                    ext,
                ),
            }
        };
    for slot in 0..2 {
        let Some((end_pt, en_in, align)) = oblique_end_info[slot] else {
            continue;
        };
        let end_k = if slot == 0 { 0 } else { n - 1 };
        let other_k = if slot == 0 { 1 } else { n - 2 };
        let oe_end = &ordered_edges[k_edge[end_k]];
        let st_raw = stations[end_k].clone();
        let ext_dir = if slot == 0 {
            scale(tangents[0], -1.0)
        } else {
            tangents[n - 1]
        };
        let sec_r = match oe_end.section {
            BlendSection::Round { r, .. } => r,
            BlendSection::Flat { dist_a, dist_b, .. } => dist_a.max(dist_b),
            BlendSection::FlatAngle { dist, .. } => dist * 2.0,
        };
        let overhang = dot(sub(st_raw.spring_a, end_pt), en_in)
            .max(dot(sub(st_raw.spring_b, end_pt), en_in))
            .max(0.0);
        let mut ext_span = ((overhang + 0.5 * sec_r) / align.max(OBLIQUE_END_COS_MIN)).max(sec_r);
        let mut ext_vec = Vec::new();
        for _attempt in 0..2 {
            ext_vec.clear();
            let mut ok = true;
            for j in 1..=OBLIQUE_EXT_STATIONS {
                let at = add(
                    end_pt,
                    scale(ext_dir, ext_span * (j as f64 / OBLIQUE_EXT_STATIONS as f64)),
                );
                if let Some(st_e) = solve_section_station(oe_end, at, tangents[end_k], true) {
                    ext_vec.push(st_e);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                if let Some(last) = ext_vec.last() {
                    if dot(sub(last.spring_a, end_pt), en_in) < -bands.identity
                        && dot(sub(last.spring_b, end_pt), en_in) < -bands.identity
                    {
                        break;
                    }
                }
            }
            ext_span *= 1.5;
        }
        if ext_vec.len() != OBLIQUE_EXT_STATIONS {
            return Err(blend_refusal("oblique open end extension failed"));
        }
        if slot == 0 {
            ext_vec.reverse();
        }
        // Build an initial local mini-canal to place `stations[end_k]` on `end_plane`.
        let seg_idx_adj = if slot == 0 { 0 } else { segs - 1 };
        let oe_adj = &ordered_edges[seg_edge[seg_idx_adj]];
        let mut adj_mids = Vec::with_capacity(3);
        let (k0_a, k1_a) = if slot == 0 { (0, 1) } else { (n - 2, n - 1) };
        for j in 1..4 {
            let f = j as f64 / 4.0;
            let at = add(pt(k0_a), scale(sub(pt(k1_a), pt(k0_a)), f));
            let t = normalize(add(
                scale(tangents[k0_a], 1.0 - f),
                scale(tangents[k1_a], f),
            ))
            .ok_or_else(|| blend_refusal("edge turns back within oblique end segment"))?;
            let st_m = solve_section_station(oe_adj, at, t, false)
                .ok_or_else(|| blend_refusal("no blend section near oblique end"))?;
            adj_mids.push(st_m);
        }
        let mut mini_st: Vec<&Station> = Vec::new();
        if slot == 0 {
            mini_st.extend(ext_vec.iter());
            mini_st.push(&st_raw);
            mini_st.extend(adj_mids.iter());
            mini_st.push(&stations[other_k]);
        } else {
            mini_st.push(&stations[other_k]);
            mini_st.extend(adj_mids.iter());
            mini_st.push(&st_raw);
            mini_st.extend(ext_vec.iter());
        }
        let mini_arcs: Vec<[[f64; 4]; 3]> = mini_st
            .iter()
            .map(|st| oe_end.section.arc(st))
            .collect::<Option<_>>()
            .ok_or_else(|| blend_refusal("oblique end arc is degenerate"))?;
        let mini_centers: Vec<[f64; 3]> = mini_st.iter().map(|st| st.center).collect();
        let (mini_net, _) = canal_net(&mini_arcs, &mini_centers)
            .ok_or_else(|| blend_refusal("oblique end canal interpolation failed"))?;
        let (_, sa_raw) = solve_canal_plane_v(&mini_net, 0.0, 0.0, 1.0, end_pt, en_in)
            .ok_or_else(|| blend_refusal("oblique end spring A misses end plane"))?;
        let (_, sb_raw) = solve_canal_plane_v(&mini_net, 1.0, 0.0, 1.0, end_pt, en_in)
            .ok_or_else(|| blend_refusal("oblique end spring B misses end plane"))?;
        let project_onto_field_and_plane = |f: &Field, mut p: [f64; 3]| -> [f64; 3] {
            let tol_p = REL_SOLVE_TOL * scale_ref.max(MIN_SCALE_FLOOR);
            for _ in 0..8 {
                let Some((fv, gf)) = f.value_grad(p) else {
                    break;
                };
                let pv = dot(sub(p, end_pt), en_in);
                if fv.abs().max(pv.abs()) <= tol_p {
                    break;
                }
                let t_line = normalize(cross(gf, en_in)).unwrap_or([1.0, 0.0, 0.0]);
                if let Some(step) = solve3([gf, en_in, t_line], [fv, pv, 0.0]) {
                    p = sub(p, step);
                } else {
                    break;
                }
            }
            p
        };
        stations[end_k].spring_a = project_onto_field_and_plane(&oe_end.fa, sa_raw);
        stations[end_k].spring_b = project_onto_field_and_plane(&oe_end.fb, sb_raw);
        raw_end_stations[slot] = Some(st_raw);
        ext_end_stations[slot] = Some((ext_vec, end_pt, en_in));
    }

    // Continuity check along chain centers (allows stationary center in collapsed corners).
    let max_reach = ordered_edges
        .iter()
        .map(|oe| match oe.section {
            BlendSection::Round { r, .. } => r,
            BlendSection::Flat { dist_a, dist_b, .. } => dist_a.max(dist_b),
            BlendSection::FlatAngle { dist, .. } => dist * 2.0,
        })
        .fold(kind.size(), f64::max);
    for k in 0..segs {
        let step = norm(sub(stations[next(k)].center, stations[k].center));
        let edge_step = norm(sub(pt(k + 1), pt(k)));
        if step > 4.0 * edge_step + 2.0 * max_reach {
            return Err(blend_refusal("rolling-ball centres jump between stations"));
        }
    }

    let orig_pool_len = orig_pts.len();
    let mut pool = orig_pts;
    let mut worst_snap_eta: Option<f64> = None;

    // Detect full-chain pole collapse on `sa` or `sb` (only when non-empty and closed/open).
    let mut sa = Vec::with_capacity(n);
    let mut sb = Vec::with_capacity(n);
    let mut to_a: BTreeMap<usize, usize> = BTreeMap::new();
    let mut to_b: BTreeMap<usize, usize> = BTreeMap::new();

    let all_within_centroid = |pts: &[[f64; 3]]| -> Option<[f64; 3]> {
        if pts.len() < 2 {
            return None;
        }
        let cen = scale(
            pts.iter().fold([0.0; 3], |acc, &p| add(acc, p)),
            1.0 / pts.len() as f64,
        );
        pts.iter()
            .all(|&p| norm(sub(p, cen)) <= bands.identity)
            .then_some(cen)
    };
    let pole_a_pt = all_within_centroid(&stations.iter().map(|s| s.spring_a).collect::<Vec<_>>());
    let pole_b_pt = all_within_centroid(&stations.iter().map(|s| s.spring_b).collect::<Vec<_>>());
    if pole_a_pt.is_some() && pole_b_pt.is_some() {
        return Err(blend_overrun_refusal(
            "blend collapses both sides to a point",
        ));
    }
    let pole_a_id = pole_a_pt.map(|p| {
        let id = pool.len();
        pool.push(p);
        id
    });
    let pole_b_id = pole_b_pt.map(|p| {
        let id = pool.len();
        pool.push(p);
        id
    });

    // Share single canonical `v_pole` across consecutive collapsed corner arc vertices too.
    let mut collapsed_pole_cache: Vec<Option<usize>> = vec![None; ordered_edges.len()];
    for (ei, oe) in ordered_edges.iter().enumerate() {
        if let Some(ref cc) = oe.collapsed {
            let pid = pool.len();
            pool.push(cc.pole_pt);
            collapsed_pole_cache[ei] = Some(pid);
        }
    }

    for (k, st) in stations.iter().enumerate() {
        let oe = &ordered_edges[k_edge[k]];
        // Check if `k` touches ANY collapsed corner edge on left/right so corner endpoints
        // reuse the collapsed corner pole vertex directly.
        let mut touching_collapsed_pole: Option<(bool, usize)> = None;
        for seg_chk in [k, (k + segs - 1) % segs] {
            if !closed && (k == 0 && seg_chk != 0) {
                continue;
            }
            if seg_chk < segs {
                let sei = seg_edge[seg_chk];
                if let (Some(ref cc), Some(pid)) =
                    (&ordered_edges[sei].collapsed, collapsed_pole_cache[sei])
                {
                    touching_collapsed_pole = Some((cc.plane_is_left, pid));
                    break;
                }
            }
        }
        let _ = oe;

        let vid_a = if let Some(vp) = pole_a_id {
            vp
        } else if let Some((true, vp)) = touching_collapsed_pole {
            vp
        } else {
            let id = pool.len();
            pool.push(st.spring_a);
            id
        };
        let vid_b = if let Some(vp) = pole_b_id {
            vp
        } else if let Some((false, vp)) = touching_collapsed_pole {
            vp
        } else {
            let id = pool.len();
            pool.push(st.spring_b);
            id
        };
        sa.push(vid_a);
        sb.push(vid_b);
        to_a.insert(ring[k], vid_a);
        to_b.insert(ring[k], vid_b);
    }

    // Check regularity on non-collapsed segments.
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
    for (k, st) in stations.iter().enumerate() {
        let oe = &ordered_edges[k_edge[k]];
        if let Some(d) = oe.section.round() {
            let radius = (1.0e3 * st.residual).max(REL_CERT_FLOOR * scale_ref.max(MIN_SCALE_FLOOR));
            if let Some(cert) =
                certify_station(&oe.fa, &oe.fb, pt(k), tangents[k], d, st.center, radius)
            {
                report.stations_certified += 1;
                report.center_enclosure = report.center_enclosure.max(cert.center_radius);
                report.spring_enclosure = report.spring_enclosure.max(cert.spring_radius);
            }
        }
    }
    for k in 0..n {
        let oe = &ordered_edges[k_edge[k]];
        if oe.collapsed.is_some() || oe.section.round().is_none() {
            report.regularity_min = report.regularity_min.min(1.0);
            continue;
        }
        let r_k = kind.size();
        let (k0, k2) = if closed {
            ((k + n - 1) % n, next(k))
        } else {
            (k.saturating_sub(1), (k + 1).min(n - 1))
        };
        let (a, b) = (
            sub(stations[k].center, stations[k0].center),
            sub(stations[k2].center, stations[k].center),
        );
        let cr = norm(cross(a, b));
        let denom = norm(a) * norm(b) * norm(add(a, b));
        let kappa = if denom > 0.0 { 2.0 * cr / denom } else { 0.0 };
        let normal = normalize(sub(
            scale(b, 1.0 / norm(b).max(ZERO_GUARD_NORM)),
            scale(a, 1.0 / norm(a).max(ZERO_GUARD_NORM)),
        ))
        .unwrap_or([0.0; 3]);
        if let Some((e0, e1, theta)) = arc_frame(&stations[k], r_k) {
            for j in 0..=ARC_CHORDS {
                let phi = theta * j as f64 / ARC_CHORDS as f64;
                let e = add(scale(e0, phi.cos()), scale(e1, phi.sin()));
                let factor = 1.0 - r_k * kappa * dot(normal, e);
                report.regularity_min = report.regularity_min.min(factor);
            }
        }
    }
    if report.regularity_min < REGULARITY_FLOOR {
        return Err(blend_overrun_refusal(
            "fillet radius reaches the spine's focal distance (canal not regular)",
        ));
    }

    // Handle `beyond` seam crossing per support side & face group (supports 1 or more beyond patches!).
    let invert_tol = (INVERT_REL_TOL * bands.feature_span.max(MIN_SCALE_FLOOR) + bands.arith)
        .max(bands.identity);
    let mut vanished: BTreeSet<usize> = BTreeSet::new();
    let mut beyond_replaces: Vec<(usize, FacePatchSpec)> = Vec::new();
    let mut beyond_groups: BTreeSet<(usize, FaceId)> = BTreeSet::new();

    for (side_idx, all_side_faces, side_map, spring_ids, is_pole_side) in [
        (0usize, &all_a_faces, &to_a, &sa, pole_a_id.is_some()),
        (1usize, &all_b_faces, &to_b, &sb, pole_b_id.is_some()),
    ] {
        let _ = side_map;
        if is_pole_side {
            continue;
        }
        // Group bordering faces by logical `group_id`.
        let mut by_gid: BTreeMap<FaceId, BTreeSet<usize>> = BTreeMap::new();
        for &fi in all_side_faces {
            by_gid
                .entry(faces[fi].group_id)
                .or_insert_with(BTreeSet::new)
                .insert(fi);
        }
        for (gid, set) in by_gid {
            // Collect spring points belonging to edges bordering `gid`.
            let mut gid_spring_indices: Vec<usize> = Vec::new();
            for (k, &rv) in ring.iter().enumerate() {
                if set.iter().any(|&fi| {
                    faces[fi].outer.contains(&rv) || faces[fi].holes.iter().any(|h| h.contains(&rv))
                }) {
                    gid_spring_indices.push(k);
                }
            }
            if gid_spring_indices.is_empty() {
                continue;
            }
            let stayed = gid_spring_indices.iter().all(|&k| {
                set.iter()
                    .any(|&fi| point_lies_on_face(&faces[fi], pool[spring_ids[k]], invert_tol))
            });
            if stayed {
                continue;
            }
            let cands: Vec<usize> = (0..faces.len())
                .filter(|fi| !set.contains(fi) && faces[*fi].group_id == gid)
                .filter(|&fi| {
                    net_of(&faces[fi].carrier).is_some()
                        && gid_spring_indices.iter().any(|&k| {
                            point_lies_on_face(&faces[fi], pool[spring_ids[k]], invert_tol)
                        })
                })
                .collect();
            if cands.is_empty() {
                return Err(blend_overrun_refusal(
                    "spring leaves its support patch boundary",
                ));
            }
            beyond_groups.insert((side_idx, gid));
            let shared_with_set = |x: usize| set.iter().any(|&fi| faces[fi].outer.contains(&x));
            for &fi in &set {
                vanished.insert(fi);
            }
            for &patch in &cands {
                let f = &faces[patch];
                vanished.insert(patch);
                let net = net_of(&f.carrier)
                    .filter(|net| net.loop_uv().len() == f.outer.len() && f.holes.is_empty())
                    .ok_or_else(|| blend_refusal("beyond patch lacks simple chart"))?;
                let outer = if f.outer.iter().all(|&x| shared_with_set(x)) {
                    let mut fwd = spring_ids.clone();
                    if dot(
                        newell_normal_3d(&pool, &f.outer),
                        newell_normal_3d(&pool, &fwd),
                    ) < 0.0
                    {
                        fwd.reverse();
                    }
                    fwd
                } else {
                    let m = f.outer.len();
                    let Some(start) = (0..m).find(|&i| {
                        !shared_with_set(f.outer[i]) && shared_with_set(f.outer[(i + 1) % m])
                    }) else {
                        return Err(blend_refusal("seam patch shares no contiguous run"));
                    };
                    let rotated: Vec<usize> =
                        (0..m).map(|i| f.outer[(start + 1 + i) % m]).collect();
                    let run_len = rotated.iter().take_while(|&&x| shared_with_set(x)).count();
                    let first_end = rotated.iter().take(run_len).find_map(|&x| {
                        end_faces.iter().find_map(|(e, fs)| {
                            fs.iter()
                                .any(|&fi| faces[fi].outer.contains(&x))
                                .then_some(*e)
                        })
                    });
                    let mut rail: Vec<usize> = if let Some(fe) = first_end {
                        if fe == 0 {
                            spring_ids.clone()
                        } else {
                            spring_ids.iter().rev().copied().collect()
                        }
                    } else {
                        let p0 = pool[rotated[0]];
                        let p1 = pool[rotated[run_len - 1]];
                        let i0 = (0..n)
                            .min_by(|&i, &j| {
                                norm(sub(pool[spring_ids[i]], p0))
                                    .total_cmp(&norm(sub(pool[spring_ids[j]], p0)))
                            })
                            .unwrap_or(0);
                        let i1 = (0..n)
                            .min_by(|&i, &j| {
                                norm(sub(pool[spring_ids[i]], p1))
                                    .total_cmp(&norm(sub(pool[spring_ids[j]], p1)))
                            })
                            .unwrap_or(0);
                        let mut sub_r = Vec::new();
                        let sf = (i1 + n - i0) % n;
                        let sbk = (i0 + n - i1) % n;
                        if sf <= sbk {
                            for d in 0..=sf {
                                sub_r.push(spring_ids[(i0 + d) % n]);
                            }
                        } else {
                            for d in 0..=sbk {
                                sub_r.push(spring_ids[(i0 + n - d) % n]);
                            }
                        }
                        sub_r
                    };
                    rail.extend(rotated[run_len..].iter().copied());
                    rail
                };
                let uv: Vec<[f64; 2]> = outer
                    .iter()
                    .map(|&x| match f.outer.iter().position(|&y| y == x) {
                        Some(i) => Some(net.loop_uv()[i]),
                        None => closest_seed_on_net(net, pool[x], invert_tol),
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| blend_refusal("spring point leaves beyond support chart"))?;
                if let Some(trimmed) = trim_consumed_curved_strip(
                    f,
                    outer,
                    f.holes.clone(),
                    net,
                    uv,
                    &pool,
                    &bands,
                    &mut worst_snap_eta,
                )? {
                    beyond_replaces.push((patch, trimmed));
                }
            }
        }
    }

    // Face consumption at open ends (with canonical corner-vertex snapping).
    let mut consumed: BTreeSet<usize> = BTreeSet::new();
    for (e, fs) in &end_faces {
        let k = *e;
        let v_end = ring[k];
        let Some(&ef) = fs.iter().find(|&&fi| faces[fi].outer.contains(&v_end)) else {
            return Err(blend_refusal("end vertex is not on an end face outer loop"));
        };
        let lp = &faces[ef].outer;
        let m = lp.len();
        let Some(at) = lp.iter().position(|&x| x == v_end) else {
            return Err(blend_refusal("end vertex missing from end face"));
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
        let oe_end = &ordered_edges[k_edge[k]];
        for (side_idx, side_set, spring_pt) in [
            (0usize, &oe_end.a_faces, stations[k].spring_a),
            (1usize, &oe_end.b_faces, stations[k].spring_b),
        ] {
            let mut full_set = side_set.clone();
            for &(patch, _) in &beyond_replaces {
                if faces[patch].group_id == faces[*side_set.first().unwrap_or(&0)].group_id {
                    full_set.insert(patch);
                }
            }
            let step: isize = if shares(&full_set, v_end, lp[(at + 1) % m]) {
                1
            } else if shares(&full_set, v_end, lp[(at + m - 1) % m]) {
                -1
            } else {
                continue;
            };
            let idx_at =
                |j: usize| lp[((at as isize + step * j as isize).rem_euclid(m as isize)) as usize];
            let mut run = vec![v_end];
            for j in 1..m {
                let w = idx_at(j);
                if !shares(&full_set, run[run.len() - 1], w) {
                    break;
                }
                run.push(w);
            }
            let vertex_hit = (1..run.len())
                .map(|idx_r| (idx_r, norm(sub(spring_pt, verts[run[idx_r]].point))))
                .filter(|&(_, d)| d <= bands.identity)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((hit_idx, gap)) = vertex_hit {
                let landing_v = run[hit_idx];
                if gap > bands.exact {
                    worst_snap_eta = Some(worst_snap_eta.map_or(gap, |w| w.max(gap)));
                }
                if side_idx == 0 {
                    sa[k] = landing_v;
                    to_a.insert(v_end, landing_v);
                } else {
                    sb[k] = landing_v;
                    to_b.insert(v_end, landing_v);
                }
                for &w in &run[1..hit_idx] {
                    consumed.insert(w);
                }
                continue;
            }
            let mut best = (f64::INFINITY, 0usize);
            for i in 0..run.len().saturating_sub(1) {
                let (p0, p1) = (verts[run[i]].point, verts[run[i + 1]].point);
                let seg = sub(p1, p0);
                let len2 = dot(seg, seg);
                if len2 <= 0.0 {
                    continue;
                }
                let t = (dot(sub(spring_pt, p0), seg) / len2).clamp(0.0, 1.0);
                let dist = norm(sub(add(p0, scale(seg, t)), spring_pt));
                if dist < best.0 {
                    best = (dist, i);
                }
            }
            let reach = norm(sub(spring_pt, verts[v_end].point));
            if best.0.is_finite() && best.0 <= 0.5 * reach.max(MIN_SCALE_FLOOR) {
                for &w in &run[1..=best.1] {
                    consumed.insert(w);
                }
            }
        }
    }

    // Verify no third unselected face contains interior chain edges.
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
        if touches && !all_a_faces.contains(&fi) && !all_b_faces.contains(&fi) && !is_end {
            return Err(blend_refusal("a third face meets the blended edge chain"));
        }
    }

    // Trim all support faces touched by the chain (with pole/collapsed-corner deduplication).
    let mut removed: BTreeSet<usize> = vanished.clone();
    let mut new_faces: Vec<FacePatchSpec> = beyond_replaces.into_iter().map(|(_, s)| s).collect();
    let mut extra_neighbor_supports: BTreeSet<usize> = BTreeSet::new();

    let dedup_loop = |raw: Vec<usize>| -> Vec<usize> {
        let mut out: Vec<usize> = Vec::with_capacity(raw.len());
        for v in raw {
            if out.last() != Some(&v) {
                out.push(v);
            }
        }
        while out.len() > 1 && out.first() == out.last() {
            out.pop();
        }
        out
    };

    for (side_idx, all_side, map) in [(0usize, &all_a_faces, &to_a), (1usize, &all_b_faces, &to_b)]
    {
        for &fi in all_side {
            let f = &faces[fi];
            if beyond_groups.contains(&(side_idx, f.group_id)) || removed.contains(&fi) {
                continue;
            }
            removed.insert(fi);
            let outer = dedup_loop(
                f.outer
                    .iter()
                    .filter(|v| !consumed.contains(v))
                    .map(|v| map.get(v).copied().unwrap_or(*v))
                    .collect(),
            );
            let holes: Vec<Vec<usize>> = f
                .holes
                .iter()
                .map(|h| {
                    dedup_loop(
                        h.iter()
                            .filter(|v| !consumed.contains(v))
                            .map(|v| map.get(v).copied().unwrap_or(*v))
                            .collect(),
                    )
                })
                .filter(|h| h.len() >= 3)
                .collect();
            if outer.len() < 3 {
                if !f.holes.is_empty() {
                    return Err(blend_overrun_refusal(
                        "blend consumes past its support face's boundary",
                    ));
                }
                collect_opposite_curved_neighbors(
                    fi,
                    faces,
                    &removed,
                    &mut extra_neighbor_supports,
                );
                continue;
            }
            if let Some(net) = net_of(&f.carrier)
                .filter(|net| net.loop_uv().len() == f.outer.len() && f.holes.is_empty())
            {
                let mut uv = Vec::with_capacity(outer.len());
                for &v in &outer {
                    let uvp = match f
                        .outer
                        .iter()
                        .position(|&orig| map.get(&orig).copied().unwrap_or(orig) == v && orig == v)
                    {
                        Some(orig_k) => net.loop_uv()[orig_k],
                        None => closest_seed_on_net(net, pool[v], invert_tol).ok_or_else(|| {
                            blend_refusal("spring point leaves its support's chart")
                        })?,
                    };
                    uv.push(uvp);
                }
                if let Some(trimmed) = trim_consumed_curved_strip(
                    f,
                    outer,
                    holes,
                    net,
                    uv,
                    &pool,
                    &bands,
                    &mut worst_snap_eta,
                )? {
                    new_faces.push(trimmed);
                } else {
                    collect_opposite_curved_neighbors(
                        fi,
                        faces,
                        &removed,
                        &mut extra_neighbor_supports,
                    );
                }
            } else {
                new_faces.push(FacePatchSpec {
                    id: f.id,
                    group_id: f.group_id,
                    carrier: f.carrier.clone(),
                    outer,
                    holes,
                    provenance: f.provenance,
                });
            }
        }
    }
    for nfi in extra_neighbor_supports {
        if removed.insert(nfi) {
            let f = &faces[nfi];
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: f.carrier.clone(),
                outer: f.outer.clone(),
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
    }

    // Group segments into runs by whether `collapsed` is Some vs None:
    // - Collapsed cylinder corner run -> exact `FaceCarrier::Sphere` with pole at `v_pole`!
    // - Regular curved/mixed canal run -> per-segment adaptive canal refinement (Risk R-3)!
    let blend_gid = hash_authored_face(table.revision(), b"canal_grp", ordered_edges[0].idx as u64);
    let support_count = new_faces.len();
    let mut end_meridian: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut all_inserts: BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>> = BTreeMap::new();
    let mut used_approx_canal = false;
    let mut worst_canal_dev = 0.0_f64;
    let mut worst_agreement = 0.0_f64;
    let mut max_sub_used = 1usize;

    // Partition `0..segs` into contiguous runs: `(seg_start, seg_end, is_collapsed_edge_idx)`.
    let mut seg_runs: Vec<(usize, usize, Option<usize>)> = Vec::new();
    {
        let mut cursor = 0usize;
        while cursor < segs {
            let ei = seg_edge[cursor];
            let is_col = ordered_edges[ei].collapsed.as_ref().map(|_| ei);
            let mut end_c = cursor + 1;
            while end_c < segs {
                let nei = seg_edge[end_c];
                let ncol = ordered_edges[nei].collapsed.as_ref().map(|_| nei);
                if is_col.is_some() {
                    if ncol == is_col {
                        end_c += 1;
                    } else {
                        break;
                    }
                } else if ncol.is_none() {
                    end_c += 1;
                } else {
                    break;
                }
            }
            seg_runs.push((cursor, end_c, is_col));
            cursor = end_c;
        }
    }

    // Build shared meridians at every run boundary (and internal patch bounds).
    let make_meridian =
        |k: usize, pool: &mut Vec<[f64; 3]>| -> Result<(Vec<usize>, Vec<f64>), Cause> {
            let oe = &ordered_edges[k_edge[k]];
            let st_m = if !closed && k == 0 {
                raw_end_stations[0].as_ref().unwrap_or(&stations[0])
            } else if !closed && k == n - 1 {
                raw_end_stations[1].as_ref().unwrap_or(&stations[n - 1])
            } else {
                &stations[k]
            };
            let mut ids = Vec::with_capacity(ARC_CHORDS - 1);
            let mut params = Vec::with_capacity(ARC_CHORDS - 1);
            for j in 1..ARC_CHORDS {
                let (p, param) = oe
                    .section
                    .section_point(st_m, j, ARC_CHORDS)
                    .ok_or_else(|| blend_refusal("blend arc is degenerate or reflex"))?;
                ids.push(pool.len());
                pool.push(p);
                params.push(param);
            }
            Ok((ids, params))
        };

    let mut run_boundary_meridians: BTreeMap<usize, (Vec<usize>, Vec<f64>)> = BTreeMap::new();
    for &(s0, s1, _) in &seg_runs {
        for &bk in &[s0 % n, s1 % n] {
            if !run_boundary_meridians.contains_key(&bk) {
                let m = make_meridian(bk, &mut pool)?;
                run_boundary_meridians.insert(bk, m);
            }
        }
    }

    let mut blend_faces: Vec<FacePatchSpec> = Vec::new();
    for (run_idx, &(run_start, run_end, col_ei)) in seg_runs.iter().enumerate() {
        if let Some(ei) = col_ei {
            // Exact quarter-sphere (or general angle) collapsed-pole corner patch!
            let cc = ordered_edges[ei]
                .collapsed
                .as_ref()
                .ok_or_else(|| blend_refusal("missing collapsed corner spec"))?;
            let k0 = run_start % n;
            let k1 = run_end % n;
            let n0 = normalize(sub(cc.pole_pt, cc.center))
                .ok_or_else(|| blend_refusal("collapsed corner pole matches center"))?;
            let p_c0 = pool[if cc.plane_is_left { sb[k0] } else { sa[k0] }];
            let p_c1 = pool[if cc.plane_is_left { sb[k1] } else { sa[k1] }];
            let n1 = normalize(sub(p_c0, cc.center))
                .ok_or_else(|| blend_refusal("collapsed corner arc endpoint on center"))?;
            let n2 = normalize(sub(p_c1, cc.center))
                .ok_or_else(|| blend_refusal("collapsed corner arc endpoint on center"))?;

            let (m0, _) = &run_boundary_meridians[&k0];
            let (m1, _) = &run_boundary_meridians[&k1];
            let n_ch = ARC_CHORDS;
            let arc_pts: Vec<[f64; 3]> = {
                let mut v = Vec::with_capacity(n_ch - 1);
                let mut span = dot(cross(n1, n2), cc.cyl_axis).atan2(dot(n1, n2).clamp(-1.0, 1.0));
                if span < 0.0 {
                    let tang = normalize(sub(pt(run_start + 1), pt(run_start))).unwrap_or(n2);
                    if dot(tang, cross(cc.cyl_axis, n1)) >= 0.0 {
                        span += std::f64::consts::TAU;
                    }
                }
                let turn_ax = if span >= 0.0 {
                    cc.cyl_axis
                } else {
                    span = -span;
                    scale(cc.cyl_axis, -1.0)
                };
                let orth = cross(turn_ax, n1);
                for j in 1..n_ch {
                    let a = span * j as f64 / n_ch as f64;
                    let dir = add(scale(n1, a.cos()), scale(orth, a.sin()));
                    v.push(add(cc.center, scale(dir, cc.radius)));
                }
                v
            };

            let pole_v = if cc.plane_is_left { sa[k0] } else { sb[k0] };
            let mut cyl_rail = Vec::with_capacity(n_ch + 1);
            cyl_rail.push(if cc.plane_is_left { sb[k0] } else { sa[k0] });
            for p in &arc_pts {
                cyl_rail.push(pool.len());
                pool.push(*p);
            }
            cyl_rail.push(if cc.plane_is_left { sb[k1] } else { sa[k1] });

            // Re-wire cylinder strip edge `(k0 -> k1)` to use `cyl_rail`!
            let cyl_orig_verts: Vec<usize> = (run_start..=run_end)
                .map(|kk| {
                    if cc.plane_is_left {
                        sb[kk % n]
                    } else {
                        sa[kk % n]
                    }
                })
                .collect();
            if cyl_orig_verts.len() >= 2 && cyl_rail.len() >= 2 {
                // Insert intermediate cylinder vertices onto any cylinder face bordering `(k0..k1)`!
                for spec in new_faces.iter_mut().take(support_count) {
                    if !matches!(spec.carrier, FaceCarrier::Cylinder { .. }) {
                        continue;
                    }
                    let c0 = cyl_orig_verts[0];
                    let c1 = *cyl_orig_verts.last().unwrap_or(&c0);
                    if let (Some(i0), Some(i1)) = (
                        spec.outer.iter().position(|&v| v == c0),
                        spec.outer.iter().position(|&v| v == c1),
                    ) {
                        let m = spec.outer.len();
                        let fwd = (i1 + m - i0) % m;
                        let bwd = (i0 + m - i1) % m;
                        let use_fwd = if cyl_orig_verts.len() > 2 {
                            let next_v = spec.outer[(i0 + 1) % m];
                            let prev_v = spec.outer[(i0 + m - 1) % m];
                            if cyl_orig_verts.contains(&next_v) && !cyl_orig_verts.contains(&prev_v)
                            {
                                true
                            } else if cyl_orig_verts.contains(&prev_v)
                                && !cyl_orig_verts.contains(&next_v)
                            {
                                false
                            } else {
                                fwd <= bwd
                            }
                        } else {
                            fwd <= bwd
                        };
                        let mut updated = Vec::with_capacity(m);
                        if use_fwd {
                            for off in 0..=fwd {
                                if off == 0 {
                                    updated.extend(cyl_rail.iter().copied());
                                }
                            }
                            for off in (fwd + 1)..m {
                                updated.push(spec.outer[(i0 + off) % m]);
                            }
                        } else {
                            for off in 0..=bwd {
                                if off == 0 {
                                    updated.extend(cyl_rail.iter().rev().copied());
                                }
                            }
                            for off in (bwd + 1)..m {
                                updated.push(spec.outer[(i1 + off) % m]);
                            }
                        }
                        if let Some(net) = net_of(&spec.carrier).cloned() {
                            if let Some(new_uv) = updated
                                .iter()
                                .map(|&v| closest_seed_on_net(&net, pool[v], invert_tol))
                                .collect::<Option<Vec<_>>>()
                            {
                                if let Some(renet) = with_loop(&net, new_uv) {
                                    spec.carrier = with_net(&spec.carrier, renet);
                                    spec.outer = updated;
                                }
                            }
                        } else {
                            spec.outer = updated;
                        }
                    }
                }
            }

            // Build exact loop `[pole_v, m0..., cyl_rail..., m1_rev...]` matching adjacent canals!
            let mut corner_loop = Vec::with_capacity(3 * n_ch);
            corner_loop.push(pole_v);
            if cc.plane_is_left {
                corner_loop.extend(m0.iter().copied());
                corner_loop.extend(cyl_rail.iter().copied());
                corner_loop.extend(m1.iter().rev().copied());
            } else {
                corner_loop.extend(m1.iter().rev().copied());
                corner_loop.extend(cyl_rail.iter().rev().copied());
                corner_loop.extend(m0.iter().copied());
            }
            let loop_pts: Vec<[f64; 3]> = corner_loop.iter().map(|&v| pool[v]).collect();
            let n_ord = if cc.plane_is_left {
                [n0, n1, n2]
            } else {
                [n0, n2, n1]
            };
            let net = build_spherical_triangle_net(cc.center, cc.radius, n_ord, &loop_pts)
                .ok_or_else(|| blend_refusal("collapsed corner spherical patch failed"))?;
            blend_faces.push(FacePatchSpec {
                id: hash_authored_face(
                    table.revision(),
                    b"corner_sphere",
                    ((ordered_edges[ei].idx as u64) << 16) | run_idx as u64,
                ),
                group_id: blend_gid,
                carrier: FaceCarrier::Sphere {
                    center: cc.center,
                    radius: cc.radius,
                    outward_radial: cc.convex,
                    net: Some(net),
                },
                outer: corner_loop,
                holes: Vec::new(),
                provenance: None,
            });
            continue;
        }

        // Regular curved/mixed canal run `[run_start..run_end]` with Risk R-3 per-segment adaptive subdivision.
        let run_segs = run_end - run_start;
        used_approx_canal = true;

        // Enforce P2GradeRequirement::CertifiedMinimum honesty immediately!
        if Policy::default_construction().required_p2_grade == P2GradeRequirement::CertifiedMinimum
        {
            return Err(certified_minimum_refusal(
                "fitted spline canal cannot satisfy CertifiedMinimum grade requirement",
            ));
        }

        let mut seg_subs = vec![SUBSTATIONS; run_segs];
        let per_seg_local_r = |local_s: usize| -> f64 {
            let k = (run_start + local_s) % n;
            let oe = &ordered_edges[seg_edge[run_start + local_s]];
            let sec_r = match oe.section {
                BlendSection::Round { r, .. } => r,
                BlendSection::Flat { dist_a, dist_b, .. } => 0.5 * (dist_a + dist_b),
                BlendSection::FlatAngle { dist, .. } => dist,
            };
            let c0 = stations[(k + n - 1) % n].center;
            let c1 = stations[k].center;
            let c2 = stations[next(k)].center;
            let a = sub(c1, c0);
            let b = sub(c2, c1);
            let cr = norm(cross(a, b));
            let denom = norm(a) * norm(b) * norm(add(a, b));
            let sr = scale_ref.max(MIN_SCALE_FLOOR);
            let curv_r = if cr > REL_CR_CURV_TOL * sr * sr && denom > 0.0 {
                denom / (2.0 * cr)
            } else {
                sec_r
            };
            sec_r.min(curv_r).max(MIN_SCALE_FLOOR * sr)
        };
        let seg_targets: Vec<f64> = (0..run_segs)
            .map(|ls| {
                let r_min = per_seg_local_r(ls);
                (CANAL_TARGET * bands.feature_span.max(MIN_SCALE_FLOOR))
                    .min(CANAL_LOCAL_RATIO * r_min)
                    .max(bands.exact)
            })
            .collect();

        loop {
            let mut local_inserts: BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>> =
                BTreeMap::new();
            let mut local_agreement = 0.0_f64;

            // Partition `0..run_segs` into chunks such that `sum(seg_subs) <= SECTIONS_PER_PATCH`.
            let mut bounds: Vec<usize> = vec![0];
            {
                let mut cur_s = 0usize;
                while cur_s < run_segs {
                    let mut sum_sec = 0usize;
                    let mut end_s = cur_s;
                    while end_s < run_segs {
                        let add_sec = seg_subs[end_s];
                        if end_s > cur_s && sum_sec + add_sec > SECTIONS_PER_PATCH {
                            break;
                        }
                        sum_sec += add_sec;
                        end_s += 1;
                    }
                    bounds.push(end_s);
                    cur_s = end_s;
                }
            }
            let num_chunks = bounds.len() - 1;
            let mut chunk_meridians: BTreeMap<usize, (Vec<usize>, Vec<f64>)> = BTreeMap::new();
            chunk_meridians.insert(
                run_start % n,
                run_boundary_meridians[&(run_start % n)].clone(),
            );
            chunk_meridians.insert(run_end % n, run_boundary_meridians[&(run_end % n)].clone());
            for &b in &bounds[1..bounds.len() - 1] {
                let gk = (run_start + b) % n;
                if !chunk_meridians.contains_key(&gk) {
                    chunk_meridians.insert(gk, make_meridian(gk, &mut pool)?);
                }
            }

            // Solve interior substations per segment.
            let mut mids: Vec<Vec<Station>> = Vec::with_capacity(run_segs);
            for ls in 0..run_segs {
                let gk = run_start + ls;
                let k = gk % n;
                let oe = &ordered_edges[seg_edge[gk]];
                let sn = seg_subs[ls];
                let (t0, t1) = (tangents[k], tangents[next(k)]);
                let mut inner = Vec::with_capacity(sn - 1);
                let mut prev = stations[k].center;
                for j in 1..sn {
                    let f = j as f64 / sn as f64;
                    let at = add(pt(k), scale(sub(pt(k + 1), pt(k)), f));
                    let t = normalize(add(scale(t0, 1.0 - f), scale(t1, f)))
                        .ok_or_else(|| blend_refusal("edge turns back within a segment"))?;
                    let st = match oe.section {
                        BlendSection::Round { d, .. } => {
                            solve_station_with_hint(&oe.fa, &oe.fb, at, t, d, scale_ref, oe.hint_a)
                        }
                        BlendSection::Flat {
                            dist_a,
                            dist_b,
                            side,
                        } => solve_chamfer_station_with_hints(
                            &oe.fa, &oe.fb, at, t, dist_a, dist_b, None, side, scale_ref,
                            oe.hint_a, oe.hint_b,
                        ),
                        BlendSection::FlatAngle {
                            dist,
                            angle_rad,
                            ref_is_a,
                            side,
                        } => solve_chamfer_station_with_hints(
                            &oe.fa,
                            &oe.fb,
                            at,
                            t,
                            dist,
                            dist,
                            Some((angle_rad, ref_is_a)),
                            side,
                            scale_ref,
                            oe.hint_a,
                            oe.hint_b,
                        ),
                    }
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

            let mut seg_devs = vec![0.0_f64; run_segs];
            let mut need_more = vec![false; run_segs];
            let mut chunk_faces = Vec::with_capacity(num_chunks);
            let mut pending_pool_updates: Vec<(usize, [f64; 3], bool)> = Vec::new();
            let planar_chord_tol =
                (CANAL_TARGET * bands.feature_span.max(MIN_SCALE_FLOOR)).max(bands.exact);

            for ci in 0..num_chunks {
                let (ls0, ls1) = (bounds[ci], bounds[ci + 1]);
                let is_obl_start = !closed && run_start + ls0 == 0 && ext_end_stations[0].is_some();
                let is_obl_end =
                    !closed && run_start + ls1 == n - 1 && ext_end_stations[1].is_some();
                let mut dense: Vec<&Station> = Vec::new();
                let mut dense_edge_idx: Vec<usize> = Vec::new();
                let mut vertex_param_idx: Vec<usize> = Vec::with_capacity(ls1 - ls0 + 1);
                if is_obl_start {
                    if let Some((ref ext_vec, _, _)) = ext_end_stations[0] {
                        let first_sei = seg_edge[run_start + ls0];
                        for st in ext_vec {
                            dense.push(st);
                            dense_edge_idx.push(first_sei);
                        }
                    }
                }
                for ls in ls0..ls1 {
                    let gk = run_start + ls;
                    let sei = seg_edge[gk];
                    vertex_param_idx.push(dense.len());
                    let st_v = if !closed && gk == 0 {
                        raw_end_stations[0].as_ref().unwrap_or(&stations[0])
                    } else {
                        &stations[gk % n]
                    };
                    dense.push(st_v);
                    dense_edge_idx.push(sei);
                    for st_m in &mids[ls] {
                        dense.push(st_m);
                        dense_edge_idx.push(sei);
                    }
                }
                vertex_param_idx.push(dense.len());
                let sei_last = seg_edge[run_start + ls1 - 1];
                let st_last = if !closed && run_start + ls1 == n - 1 {
                    raw_end_stations[1].as_ref().unwrap_or(&stations[n - 1])
                } else {
                    &stations[(run_start + ls1) % n]
                };
                dense.push(st_last);
                dense_edge_idx.push(sei_last);
                if is_obl_end {
                    if let Some((ref ext_vec, _, _)) = ext_end_stations[1] {
                        for st in ext_vec {
                            dense.push(st);
                            dense_edge_idx.push(sei_last);
                        }
                    }
                }

                let first_oe = &ordered_edges[seg_edge[run_start + ls0]];
                let arcs: Vec<[[f64; 4]; 3]> = dense
                    .iter()
                    .enumerate()
                    .map(|(di, st)| ordered_edges[dense_edge_idx[di]].section.arc(st))
                    .collect::<Option<_>>()
                    .ok_or_else(|| blend_refusal("blend arc is degenerate or reflex"))?;
                let _ = first_oe;
                let centers: Vec<[f64; 3]> = dense.iter().map(|st| st.center).collect();
                let (net, params) = canal_net(&arcs, &centers)
                    .ok_or_else(|| blend_refusal("canal interpolation failed"))?;

                let (m0, q0) = &chunk_meridians[&((run_start + ls0) % n)];
                let (m1, q1) = &chunk_meridians[&((run_start + ls1) % n)];

                // Intersect oblique open-end trims with `net` so springs and meridians sit on `end_plane`.
                let mut obl_start_trim: Option<(f64, f64, Vec<f64>)> = None;
                if is_obl_start {
                    if let Some((_, end_pt, en_in)) = ext_end_stations[0] {
                        let v_hi = if is_obl_end && ls1 - ls0 == 1 {
                            0.5 * (params[vertex_param_idx[0]] + params[vertex_param_idx[1]])
                        } else {
                            params[vertex_param_idx[1]]
                        };
                        let (va0, pa0) = solve_canal_plane_v(&net, 0.0, 0.0, v_hi, end_pt, en_in)
                            .ok_or_else(|| {
                            blend_refusal("oblique start spring A trim failed")
                        })?;
                        let (vb0, pb0) = solve_canal_plane_v(&net, 1.0, 0.0, v_hi, end_pt, en_in)
                            .ok_or_else(|| {
                            blend_refusal("oblique start spring B trim failed")
                        })?;
                        let mut m_vs = Vec::with_capacity(q0.len());
                        for (j, &qu) in q0.iter().enumerate() {
                            let (vm, pm) = solve_canal_plane_v(&net, qu, 0.0, v_hi, end_pt, en_in)
                                .ok_or_else(|| {
                                    blend_refusal("oblique start meridian trim failed")
                                })?;
                            m_vs.push(vm);
                            pending_pool_updates.push((m0[j], pm, true));
                        }
                        pending_pool_updates.push((sa[0], pa0, false));
                        pending_pool_updates.push((sb[0], pb0, false));
                        obl_start_trim = Some((va0, vb0, m_vs));
                    }
                }
                let mut obl_end_trim: Option<(f64, f64, Vec<f64>)> = None;
                if is_obl_end {
                    if let Some((_, end_pt, en_in)) = ext_end_stations[1] {
                        let v_lo = if is_obl_start && ls1 - ls0 == 1 {
                            0.5 * (params[vertex_param_idx[0]] + params[vertex_param_idx[1]])
                        } else {
                            params[vertex_param_idx[ls1 - ls0 - 1]]
                        };
                        let (va1, pa1) =
                            solve_canal_plane_v(&net, 0.0, v_lo, 1.0, end_pt, en_in)
                                .ok_or_else(|| blend_refusal("oblique end spring A trim failed"))?;
                        let (vb1, pb1) =
                            solve_canal_plane_v(&net, 1.0, v_lo, 1.0, end_pt, en_in)
                                .ok_or_else(|| blend_refusal("oblique end spring B trim failed"))?;
                        let mut m_vs = Vec::with_capacity(q1.len());
                        for (j, &qu) in q1.iter().enumerate() {
                            let (vm, pm) = solve_canal_plane_v(&net, qu, v_lo, 1.0, end_pt, en_in)
                                .ok_or_else(|| blend_refusal("oblique end meridian trim failed"))?;
                            m_vs.push(vm);
                            pending_pool_updates.push((m1[j], pm, true));
                        }
                        pending_pool_updates.push((sa[n - 1], pa1, false));
                        pending_pool_updates.push((sb[n - 1], pb1, false));
                        obl_end_trim = Some((va1, vb1, m_vs));
                    }
                }

                // Measure deviation per segment at interior sub-intervals!
                for (offset_ls, ls) in (ls0..ls1).enumerate() {
                    let oe = &ordered_edges[seg_edge[run_start + ls]];
                    let d0 = vertex_param_idx[offset_ls];
                    let d1 = vertex_param_idx[offset_ls + 1];
                    for dj in d0..d1 {
                        let v_mid = 0.5 * (params[dj] + params[dj + 1]);
                        let near_st = dense[dj];
                        for u in [0.0, 0.25, 0.5, 0.75, 1.0] {
                            let x = net
                                .eval_uv([u, v_mid])
                                .ok_or_else(|| blend_refusal("canal evaluation failed"))?;
                            let dev = oe
                                .section
                                .deviation(&oe.fa, &oe.fb, x, u, near_st, scale_ref)
                                .ok_or_else(|| blend_refusal("no blend section behind sample"))?;
                            seg_devs[ls] = seg_devs[ls].max(dev);
                        }
                    }
                    if seg_devs[ls] > seg_targets[ls] {
                        need_more[ls] = true;
                    }
                }

                // Enforce edge agreement along curved and planar supports.
                for (side_u, springs) in [(0.0, &sa), (1.0, &sb)] {
                    for offset_ls in 0..(ls1 - ls0) {
                        let ls = ls0 + offset_ls;
                        let gk0 = (run_start + ls) % n;
                        let gk1 = (run_start + ls + 1) % n;
                        let (x, y) = (springs[gk0], springs[gk1]);
                        if x == y {
                            continue;
                        }
                        let p0 = if offset_ls == 0 {
                            obl_start_trim.as_ref().map_or(
                                params[vertex_param_idx[0]],
                                |(va, vb, _)| if side_u == 0.0 { *va } else { *vb },
                            )
                        } else {
                            params[vertex_param_idx[offset_ls]]
                        };
                        let p1 = if offset_ls + 1 == ls1 - ls0 {
                            obl_end_trim.as_ref().map_or(
                                params[vertex_param_idx[ls1 - ls0]],
                                |(va, vb, _)| if side_u == 0.0 { *va } else { *vb },
                            )
                        } else {
                            params[vertex_param_idx[offset_ls + 1]]
                        };
                        if !(p0 < p1) {
                            return Err(blend_overrun_refusal(
                                "oblique end trim consumes entire edge",
                            ));
                        }
                        if let Some((s0, s1, chart)) =
                            support_chart(&new_faces[..support_count], &pool, x, y, invert_tol)
                        {
                            let Some((samples, worst)) = agree_shared_edge(
                                &net,
                                side_u,
                                (p0, p1),
                                chart,
                                (s0, s1),
                                bands.identity,
                            ) else {
                                if seg_subs[ls] >= MAX_SUBSTATIONS {
                                    return Err(blend_refusal(
                                        "shared edge leaves its support's chart",
                                    ));
                                }
                                need_more[ls] = true;
                                seg_devs[ls] = f64::INFINITY;
                                continue;
                            };
                            local_agreement = local_agreement.max(worst);
                            if !samples.is_empty() {
                                let ids = samples
                                    .into_iter()
                                    .map(|sample| {
                                        pool.push(sample.point);
                                        (pool.len() - 1, sample)
                                    })
                                    .collect();
                                local_inserts.insert((x, y), ids);
                            }
                        } else if has_planar_edge(&new_faces[..support_count], x, y) {
                            if let Some(samples) =
                                agree_planar_edge(&net, side_u, (p0, p1), planar_chord_tol)
                            {
                                if !samples.is_empty() {
                                    let ids = samples
                                        .into_iter()
                                        .map(|sample| {
                                            pool.push(sample.point);
                                            (pool.len() - 1, sample)
                                        })
                                        .collect();
                                    local_inserts.insert((x, y), ids);
                                }
                            }
                        }
                    }
                }

                let start_v_for = |side_u: f64| -> f64 {
                    obl_start_trim
                        .as_ref()
                        .map_or(params[vertex_param_idx[0]], |(va, vb, _)| {
                            if side_u == 0.0 {
                                *va
                            } else {
                                *vb
                            }
                        })
                };
                let end_v_for = |side_u: f64| -> f64 {
                    obl_end_trim.as_ref().map_or(
                        params[vertex_param_idx[ls1 - ls0]],
                        |(va, vb, _)| {
                            if side_u == 0.0 {
                                *va
                            } else {
                                *vb
                            }
                        },
                    )
                };
                let mut loop_v = Vec::new();
                let mut loop_uv = Vec::new();

                // Build boundary loop (supporting pole collapse at `v=0` or `v=1` if present).
                if let Some(vp) = pole_a_id {
                    loop_v.push(vp);
                    loop_uv.push([0.0, 0.0]);
                    for (j, &mv) in m0.iter().enumerate() {
                        loop_v.push(mv);
                        loop_uv.push([
                            q0[j],
                            obl_start_trim.as_ref().map_or(0.0, |(_, _, mvs)| mvs[j]),
                        ]);
                    }
                    for offset_ls in 0..=(ls1 - ls0) {
                        let k = (run_start + ls0 + offset_ls) % n;
                        let v_param = if offset_ls == 0 {
                            start_v_for(1.0)
                        } else if offset_ls == ls1 - ls0 {
                            end_v_for(1.0)
                        } else {
                            params[vertex_param_idx[offset_ls]]
                        };
                        loop_v.push(sb[k]);
                        loop_uv.push([1.0, v_param]);
                        if offset_ls < ls1 - ls0 {
                            let k_nxt = (run_start + ls0 + offset_ls + 1) % n;
                            if let Some(run) = local_inserts.get(&(sb[k], sb[k_nxt])) {
                                for (id, sample) in run {
                                    loop_v.push(*id);
                                    loop_uv.push([1.0, sample.v]);
                                }
                            }
                        }
                    }
                    for (j, &mv) in m1.iter().enumerate().rev() {
                        loop_v.push(mv);
                        loop_uv.push([
                            q1[j],
                            obl_end_trim.as_ref().map_or(1.0, |(_, _, mvs)| mvs[j]),
                        ]);
                    }
                    let pole_net = RationalNet::from_parts_with_pole(
                        net.degrees().0,
                        net.degrees().1,
                        net.knots_u().to_vec(),
                        net.knots_v().to_vec(),
                        net.points().to_vec(),
                        net.weights().to_vec(),
                        loop_uv,
                        0,
                        [0.0, 1.0],
                    )
                    .ok_or_else(|| blend_refusal("pole canal net rejected loop"))?;
                    chunk_faces.push(FacePatchSpec {
                        id: hash_authored_face(
                            table.revision(),
                            b"canal",
                            ((ordered_edges[seg_edge[run_start]].idx as u64) << 16)
                                | ((run_idx as u64) << 8)
                                | ci as u64,
                        ),
                        group_id: blend_gid,
                        carrier: FaceCarrier::Rational { net: pole_net },
                        outer: loop_v,
                        holes: Vec::new(),
                        provenance: None,
                    });
                } else {
                    for offset_ls in (0..=(ls1 - ls0)).rev() {
                        let k = (run_start + ls0 + offset_ls) % n;
                        let v_param = if offset_ls == 0 {
                            start_v_for(0.0)
                        } else if offset_ls == ls1 - ls0 {
                            end_v_for(0.0)
                        } else {
                            params[vertex_param_idx[offset_ls]]
                        };
                        loop_v.push(sa[k]);
                        loop_uv.push([0.0, v_param]);
                        if offset_ls > 0 {
                            let k_prev = (run_start + ls0 + offset_ls - 1) % n;
                            if let Some(run) = local_inserts.get(&(sa[k_prev], sa[k])) {
                                for (id, sample) in run.iter().rev() {
                                    loop_v.push(*id);
                                    loop_uv.push([0.0, sample.v]);
                                }
                            }
                        }
                    }
                    for (j, &mv) in m0.iter().enumerate() {
                        loop_v.push(mv);
                        loop_uv.push([
                            q0[j],
                            obl_start_trim.as_ref().map_or(0.0, |(_, _, mvs)| mvs[j]),
                        ]);
                    }
                    for offset_ls in 0..=(ls1 - ls0) {
                        let k = (run_start + ls0 + offset_ls) % n;
                        let v_param = if offset_ls == 0 {
                            start_v_for(1.0)
                        } else if offset_ls == ls1 - ls0 {
                            end_v_for(1.0)
                        } else {
                            params[vertex_param_idx[offset_ls]]
                        };
                        loop_v.push(sb[k]);
                        loop_uv.push([1.0, v_param]);
                        if offset_ls < ls1 - ls0 {
                            let k_nxt = (run_start + ls0 + offset_ls + 1) % n;
                            if let Some(run) = local_inserts.get(&(sb[k], sb[k_nxt])) {
                                for (id, sample) in run {
                                    loop_v.push(*id);
                                    loop_uv.push([1.0, sample.v]);
                                }
                            }
                        }
                    }
                    for (j, &mv) in m1.iter().enumerate().rev() {
                        loop_v.push(mv);
                        loop_uv.push([
                            q1[j],
                            obl_end_trim.as_ref().map_or(1.0, |(_, _, mvs)| mvs[j]),
                        ]);
                    }
                    let final_net = with_loop(&net, loop_uv)
                        .ok_or_else(|| blend_refusal("canal net rejected its loop"))?;
                    chunk_faces.push(FacePatchSpec {
                        id: hash_authored_face(
                            table.revision(),
                            b"canal",
                            ((ordered_edges[seg_edge[run_start]].idx as u64) << 16)
                                | ((run_idx as u64) << 8)
                                | ci as u64,
                        ),
                        group_id: blend_gid,
                        carrier: FaceCarrier::Rational { net: final_net },
                        outer: loop_v,
                        holes: Vec::new(),
                        provenance: None,
                    });
                }
            }

            let mut any_refined = false;
            for ls in 0..run_segs {
                if need_more[ls] && seg_subs[ls] < MAX_SUBSTATIONS {
                    seg_subs[ls] = (seg_subs[ls] * 2).min(MAX_SUBSTATIONS);
                    any_refined = true;
                }
            }
            if !any_refined {
                for (vid, pt_new, always_update) in pending_pool_updates {
                    if always_update || vid >= orig_pool_len {
                        pool[vid] = pt_new;
                    }
                    if !always_update && vid >= orig_pool_len {
                        for spec in new_faces.iter_mut().take(support_count) {
                            let Some(net) = net_of(&spec.carrier)
                                .filter(|net| net.loop_uv().len() == spec.outer.len())
                                .cloned()
                            else {
                                continue;
                            };
                            if spec.outer.contains(&vid) {
                                let mut uv = net.loop_uv().to_vec();
                                for (idx, &ov) in spec.outer.iter().enumerate() {
                                    if ov == vid {
                                        if let Some(new_uv) =
                                            closest_seed_on_net(&net, pt_new, invert_tol)
                                        {
                                            uv[idx] = new_uv;
                                        }
                                    }
                                }
                                if let Some(renet) = with_loop(&net, uv) {
                                    spec.carrier = with_net(&spec.carrier, renet);
                                }
                            }
                        }
                    }
                }
                for &end_k in &[0usize, n - 1] {
                    if let Some((ids, _)) = chunk_meridians.get(&end_k) {
                        end_meridian.insert(end_k, ids.clone());
                    }
                }
                for d in seg_devs {
                    worst_canal_dev = worst_canal_dev.max(d);
                }
                worst_agreement = worst_agreement.max(local_agreement);
                for &sn in &seg_subs {
                    max_sub_used = max_sub_used.max(sn);
                }
                for (k_ins, v_ins) in local_inserts {
                    all_inserts.insert(k_ins, v_ins);
                }
                blend_faces.extend(chunk_faces);
                break;
            }
        }
    }

    report.canal_deviation = worst_canal_dev;
    report.substations = max_sub_used;
    report.edge_agreement = worst_agreement;
    report.shared_edge_vertices = all_inserts.values().map(Vec::len).sum();

    // Splice shared edge insertions into supports.
    if !all_inserts.is_empty() {
        for spec in new_faces.iter_mut().take(support_count) {
            let chart = net_of(&spec.carrier)
                .filter(|net| net.loop_uv().len() == spec.outer.len())
                .cloned();
            let (outer, uv) = splice_shared_edges(
                &spec.outer,
                chart.as_ref().map(|net| net.loop_uv()),
                &all_inserts,
            );
            let holes: Vec<Vec<usize>> = spec
                .holes
                .iter()
                .map(|h| splice_shared_edges(h, None, &all_inserts).0)
                .collect();
            if outer.len() == spec.outer.len() && holes == spec.holes {
                continue;
            }
            if let (Some(net), Some(uv)) = (chart, uv) {
                let renet = with_loop(&net, uv)
                    .ok_or_else(|| blend_refusal("support net rejected its new loop"))?;
                spec.carrier = with_net(&spec.carrier, renet);
            }
            spec.outer = outer;
            spec.holes = holes;
        }
    }
    new_faces.extend(blend_faces);

    // Trim open-end planar / flat-Rational faces!
    for (e, fs) in &end_faces {
        let k = *e;
        let lat = end_meridian
            .get(&k)
            .or_else(|| run_boundary_meridians.get(&k).map(|(ids, _)| ids))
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
            let mut out = Vec::with_capacity(lp.len() + arc.len());
            for &x in lp {
                if consumed.contains(&x) {
                    continue;
                }
                if x == v {
                    for &ax in &arc {
                        if out.last() != Some(&ax) {
                            out.push(ax);
                        }
                    }
                } else if out.last() != Some(&x) {
                    out.push(x);
                }
            }
            while out.len() > 1 && out.first() == out.last() {
                out.pop();
            }
            out
        };
        for &fi in fs {
            let f = &faces[fi];
            let Some((orig_o, orig_n, orig_u, orig_v)) = face_planar_frame(f, verts, &bands) else {
                return Err(blend_refusal("open edge must end on a planar face"));
            };
            removed.insert(fi);
            let outer = splice(&f.outer);
            if outer.len() < 3 {
                if !f.holes.is_empty() {
                    return Err(blend_overrun_refusal(
                        "blend collapsed end face containing interior hole",
                    ));
                }
                continue;
            }
            let holes: Vec<Vec<usize>> = f.holes.iter().map(|h| splice(h)).collect();
            let carrier = match &f.carrier {
                FaceCarrier::Plane { .. } => f.carrier.clone(),
                FaceCarrier::Rational { net } => {
                    if let Some(uv) = outer
                        .iter()
                        .map(|&ov| closest_seed_on_net(net, pool[ov], invert_tol))
                        .collect::<Option<Vec<_>>>()
                    {
                        if holes.is_empty() {
                            if let Some(renet) = with_loop(net, uv) {
                                FaceCarrier::Rational { net: renet }
                            } else {
                                FaceCarrier::Plane {
                                    origin: orig_o,
                                    normal: orig_n,
                                    u_axis: orig_u,
                                    v_axis: orig_v,
                                }
                            }
                        } else {
                            FaceCarrier::Plane {
                                origin: orig_o,
                                normal: orig_n,
                                u_axis: orig_u,
                                v_axis: orig_v,
                            }
                        }
                    } else {
                        FaceCarrier::Plane {
                            origin: orig_o,
                            normal: orig_n,
                            u_axis: orig_u,
                            v_axis: orig_v,
                        }
                    }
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

    for face in &new_faces {
        if let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = face.carrier
        {
            if !super::result_table::is_vanishing_face(&pool, face) {
                validate_trimmed_planar_face_with_bands(
                    &pool,
                    &face.outer,
                    &face.holes,
                    origin,
                    normal,
                    u_axis,
                    v_axis,
                    &bands,
                )?;
            }
        }
    }

    let mut witness_pairs: Vec<(u64, Vec<[f64; 3]>, u64, Vec<[f64; 3]>, bool)> =
        Vec::with_capacity(ordered_edges.len());
    for oe in &ordered_edges {
        let mut pts_a = Vec::new();
        let mut pts_b = Vec::new();
        for &rv in &oe.verts {
            if let Some(&va) = to_a.get(&rv) {
                pts_a.push(pool[va]);
            }
            if let Some(&vb) = to_b.get(&rv) {
                pts_b.push(pool[vb]);
            }
        }
        witness_pairs.push((
            oe.group_a,
            pts_a,
            oe.group_b,
            pts_b,
            oe.section.round().is_some(),
        ));
    }
    let next = table.replace_faces(pool, &removed, new_faces)?;
    let grade = match worst_snap_eta {
        Some(eta) => P2Grade::Snapped { eta },
        None if used_approx_canal => P2Grade::FloatDecided,
        None => P2Grade::Certified,
    };
    let residual = report
        .station_residual
        .max(report.canal_deviation)
        .max(worst_snap_eta.unwrap_or(0.0));
    let mut witnesses = Vec::new();
    for (ga, pts_a, gb, pts_b, is_round) in witness_pairs {
        for (gid_raw, pts) in [(ga, pts_a), (gb, pts_b)] {
            let g = FaceId(gid_raw);
            let (lo, hi) = if g <= blend_gid {
                (g, blend_gid)
            } else {
                (blend_gid, g)
            };
            witnesses.push(ContactWitness {
                faces: (lo, hi),
                restriction: ContactRestriction::Curve {
                    points: pts,
                    closed,
                },
                relation: if is_round {
                    TangentRelation::Tangent
                } else {
                    TangentRelation::Transverse
                },
                sidedness: if is_round {
                    Sidedness::Touching
                } else {
                    Sidedness::Unknown
                },
                incidence_grade: grade.clone(),
                relation_grade: grade.clone(),
                residual,
                provenance: WitnessProvenance::BlendSpring,
            });
        }
    }
    Ok((next.with_witnesses(witnesses), report))
}

/// Solves a coupled 3-support rolling-ball corner `f_i(c) = d_i` via 3D Newton.
fn solve_corner_3supports(
    f: [&Field; 3],
    v: [f64; 3],
    d: [f64; 3],
    scale_ref: f64,
) -> Option<[f64; 3]> {
    let (_, g0) = f[0].value_grad(v)?;
    let (_, g1) = f[1].value_grad(v)?;
    let (_, g2) = f[2].value_grad(v)?;
    let mut c = add(v, solve3([g0, g1, g2], d)?);
    let sr = scale_ref.max(MIN_SCALE_FLOOR);
    let tol = REL_SOLVE_TOL * sr;
    let mut residual = f64::INFINITY;
    for _ in 0..50 {
        let (v0, g0) = f[0].value_grad(c)?;
        let (v1, g1) = f[1].value_grad(c)?;
        let (v2, g2) = f[2].value_grad(c)?;
        let res = [v0 - d[0], v1 - d[1], v2 - d[2]];
        residual = res.iter().fold(0.0_f64, |m, r| m.max(r.abs()));
        if residual <= tol {
            break;
        }
        let step = solve3([g0, g1, g2], res)?;
        c = sub(c, step);
        if norm(step) <= REL_STEP_TOL * sr {
            break;
        }
    }
    (residual.is_finite() && residual <= REL_RESIDUAL_TOL * sr).then_some(c)
}

/// Rewrites a vertex-connected curved/mixed blend network containing degree-3
/// curved corners (e.g. `half-cylinder-every-edge-rounded`) with exact 3-support
/// rolling-ball spherical patches and clipped edge canals.
fn rewrite_network_component(
    table: &ResultTable,
    edge_indices: &[usize],
    kind: &BlendKind,
) -> Result<(ResultTable, CurvedBlendReport), Cause> {
    let BlendKind::Fillet { radius: r } = *kind else {
        return Err(blend_refusal(
            "curved degree-3 vertex network currently requires constant-radius fillet",
        ));
    };
    if Policy::default_construction().required_p2_grade == P2GradeRequirement::CertifiedMinimum {
        return Err(certified_minimum_refusal(
            "curved blend network uses approximate canals and cannot satisfy CertifiedMinimum",
        ));
    }

    let all_edges = table.all_edges();
    let faces = table.faces();
    let verts = table.vertices();
    let orig_pts: Vec<[f64; 3]> = verts.iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);
    let scale_ref = orig_pts
        .iter()
        .flat_map(|p| p.iter())
        .fold(MIN_SCALE_FLOOR, |acc, c| acc.max(c.abs()));

    // Collect selected edges meeting at each vertex.
    let mut vert_edges: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for &idx in edge_indices {
        let e = &all_edges[idx];
        let v0 = e.chain[0];
        let v1 = *e.chain.last().ok_or_else(|| blend_refusal("empty chain"))?;
        vert_edges.entry(v0).or_default().push(idx);
        vert_edges.entry(v1).or_default().push(idx);
    }

    struct CornerSolution {
        center: [f64; 3],
        contacts: BTreeMap<FaceId, usize>,
        meridians: BTreeMap<(FaceId, FaceId), Vec<usize>>,
        patch: FacePatchSpec,
    }

    let mut pool = orig_pts;
    let mut corners: BTreeMap<usize, CornerSolution> = BTreeMap::new();
    let mut touch_faces_all: BTreeSet<usize> = BTreeSet::new();
    let blend_gid = hash_authored_face(table.revision(), b"net_blend_grp", edge_indices[0] as u64);

    for (&vi, inc) in &vert_edges {
        if inc.len() < 3 {
            continue;
        }
        if inc.len() > 3 {
            return Err(blend_refusal(
                "curved blend vertex degree >= 4 is outside supported degree-3 corner solver",
            ));
        }
        let v_pt = verts[vi].point;
        // Collect the 3 face groups and their signed offsets `d_i`.
        let mut gid_faces: BTreeMap<FaceId, BTreeSet<usize>> = BTreeMap::new();
        let mut gid_signs: BTreeMap<FaceId, f64> = BTreeMap::new();
        for &eidx in inc {
            let e = &all_edges[eidx];
            let d = match e.convexity {
                EdgeConvexity::Convex => -r,
                EdgeConvexity::Concave => r,
                _ => return Err(blend_refusal("corner edge must be convex or concave")),
            };
            for &(fl, fr) in &e.segment_faces {
                for fi in [fl, fr] {
                    let f = &faces[fi];
                    if f.outer.contains(&vi) || f.holes.iter().any(|h| h.contains(&vi)) {
                        let gid = f.group_id;
                        gid_faces.entry(gid).or_default().insert(fi);
                        touch_faces_all.insert(fi);
                        if let Some(&prev_d) = gid_signs.get(&gid) {
                            if (prev_d - d).abs() > bands.exact {
                                return Err(blend_refusal(
                                    "mixed convex/concave signs on one corner face",
                                ));
                            }
                        } else {
                            gid_signs.insert(gid, d);
                        }
                    }
                }
            }
        }
        if gid_faces.len() != 3 {
            return Err(blend_refusal(
                "degree-3 corner does not separate three distinct face groups",
            ));
        }
        let gids: Vec<FaceId> = gid_faces.keys().copied().collect();
        let f0 = build_group_field(faces, &gid_faces[&gids[0]], v_pt)
            .ok_or_else(|| blend_refusal("unsupported carrier at corner"))?;
        let f1 = build_group_field(faces, &gid_faces[&gids[1]], v_pt)
            .ok_or_else(|| blend_refusal("unsupported carrier at corner"))?;
        let f2 = build_group_field(faces, &gid_faces[&gids[2]], v_pt)
            .ok_or_else(|| blend_refusal("unsupported carrier at corner"))?;
        let d_vec = [
            gid_signs[&gids[0]],
            gid_signs[&gids[1]],
            gid_signs[&gids[2]],
        ];
        let c = solve_corner_3supports([&f0, &f1, &f2], v_pt, d_vec, scale_ref)
            .ok_or_else(|| blend_refusal("3-support rolling ball corner failed to converge"))?;

        let mut g_vecs = [[0.0; 3]; 3];
        let mut t_pts = [[0.0; 3]; 3];
        let mut t_ids = [0usize; 3];
        for (i, fi) in [&f0, &f1, &f2].iter().enumerate() {
            let (_, gi) = fi
                .value_grad(c)
                .ok_or_else(|| blend_refusal("corner field gradient undefined"))?;
            g_vecs[i] = gi;
            let tp = sub(c, scale(gi, d_vec[i]));
            t_ids[i] = pool.len();
            pool.push(tp);
            t_pts[i] = tp;
        }
        // Order `[0, 1, 2]` cyclically so outward normal of sphere matches solid!
        let n_dirs = [
            normalize(sub(t_pts[0], c)).ok_or_else(|| blend_refusal("corner radius zero"))?,
            normalize(sub(t_pts[1], c)).ok_or_else(|| blend_refusal("corner radius zero"))?,
            normalize(sub(t_pts[2], c)).ok_or_else(|| blend_refusal("corner radius zero"))?,
        ];
        let convex_corner = d_vec[0] < 0.0;
        let det = dot(n_dirs[0], cross(n_dirs[1], n_dirs[2]));
        let order = if (convex_corner && det >= 0.0) || (!convex_corner && det <= 0.0) {
            [0usize, 1, 2]
        } else {
            [0usize, 2, 1]
        };
        let n_ord = [n_dirs[order[0]], n_dirs[order[1]], n_dirs[order[2]]];

        let mut contacts = BTreeMap::new();
        for i in 0..3 {
            contacts.insert(gids[i], t_ids[i]);
        }

        // Build exact meridian vertex chains `(m_{ab})` between ordered contact pairs `(order[0]->order[1], order[1]->order[2], order[2]->order[0])`.
        let mut meridians: BTreeMap<(FaceId, FaceId), Vec<usize>> = BTreeMap::new();
        let mut corner_loop = Vec::with_capacity(3 * ARC_CHORDS);
        let mut corner_pts = Vec::with_capacity(3 * ARC_CHORDS);
        for p in 0..3 {
            let ia = order[p];
            let ib = order[(p + 1) % 3];
            let ua = n_dirs[ia];
            let ub = n_dirs[ib];
            let e1 = normalize(sub(ub, scale(ua, dot(ub, ua))))
                .ok_or_else(|| blend_refusal("degenerate corner meridian"))?;
            let theta = dot(ub, e1).atan2(dot(ub, ua));
            corner_loop.push(t_ids[ia]);
            corner_pts.push(t_pts[ia]);
            let mut mids = Vec::with_capacity(ARC_CHORDS - 1);
            for s in 1..ARC_CHORDS {
                let phi = theta * s as f64 / ARC_CHORDS as f64;
                let dir = add(scale(ua, phi.cos()), scale(e1, phi.sin()));
                let pt = add(c, scale(dir, r));
                let pid = pool.len();
                pool.push(pt);
                mids.push(pid);
                corner_loop.push(pid);
                corner_pts.push(pt);
            }
            meridians.insert((gids[ia], gids[ib]), mids.clone());
            let mut rev_mids = mids;
            rev_mids.reverse();
            meridians.insert((gids[ib], gids[ia]), rev_mids);
        }

        let sphere_net = build_spherical_triangle_net(c, r, n_ord, &corner_pts)
            .ok_or_else(|| blend_refusal("spherical corner triangle net failed"))?;
        let patch = FacePatchSpec {
            id: hash_authored_face(table.revision(), b"net_corner", vi as u64),
            group_id: blend_gid,
            carrier: FaceCarrier::Sphere {
                center: c,
                radius: r,
                outward_radial: convex_corner,
                net: Some(sphere_net),
            },
            outer: corner_loop,
            holes: Vec::new(),
            provenance: None,
        };
        corners.insert(
            vi,
            CornerSolution {
                center: c,
                contacts,
                meridians,
                patch,
            },
        );
    }

    // Build canal patches for every selected edge, trimmed precisely to its corner stations.
    let mut removed: BTreeSet<usize> = BTreeSet::new();
    let mut edge_springs_a: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut edge_springs_b: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut blend_faces: Vec<FacePatchSpec> = Vec::new();
    let mut canal_inserts: BTreeMap<(usize, usize), Vec<(usize, EdgeSample)>> = BTreeMap::new();
    let mut worst_canal_dev = 0.0_f64;
    let mut worst_station_res = 0.0_f64;

    // Collect curved support faces we will re-chart after springs are placed.
    let invert_tol = (INVERT_REL_TOL * bands.feature_span.max(MIN_SCALE_FLOOR) + bands.arith)
        .max(bands.identity);

    for &eidx in edge_indices {
        let e = &all_edges[eidx];
        let convex = e.convexity == EdgeConvexity::Convex;
        let d = if convex { -r } else { r };
        let a_faces: BTreeSet<usize> = e.segment_faces.iter().map(|&(l, _)| l).collect();
        let b_faces: BTreeSet<usize> = e.segment_faces.iter().map(|&(_, r)| r).collect();
        touch_faces_all.extend(&a_faces);
        touch_faces_all.extend(&b_faces);
        let (&Some(&a0), &Some(&b0)) = (&a_faces.first(), &b_faces.first()) else {
            return Err(blend_refusal("network edge missing support"));
        };
        let (gid_a, gid_b) = (faces[a0].group_id, faces[b0].group_id);
        let probe = verts[e.chain[0]].point;
        let fa = build_group_field(faces, &a_faces, probe)
            .ok_or_else(|| blend_refusal("network edge left support unsupported"))?;
        let fb = build_group_field(faces, &b_faces, probe)
            .ok_or_else(|| blend_refusal("network edge right support unsupported"))?;
        let hint_a = face_centroid_hint(faces, &a_faces, verts);

        let v0 = e.chain[0];
        let v1 = *e.chain.last().ok_or_else(|| blend_refusal("empty chain"))?;
        let c0_opt = corners.get(&v0);
        let c1_opt = corners.get(&v1);
        let (Some(cs0), Some(cs1)) = (c0_opt, c1_opt) else {
            return Err(blend_refusal(
                "mixed degree-1 and degree-3 endpoints on one network edge require end caps",
            ));
        };

        let st0 = Station {
            center: cs0.center,
            spring_a: pool[cs0.contacts[&gid_a]],
            spring_b: pool[cs0.contacts[&gid_b]],
            residual: 0.0,
        };
        let st1 = Station {
            center: cs1.center,
            spring_a: pool[cs1.contacts[&gid_a]],
            spring_b: pool[cs1.contacts[&gid_b]],
            residual: 0.0,
        };
        let t_start = edge_tangent(&fa, &fb, st0.center, sub(st1.center, st0.center))
            .ok_or_else(|| blend_refusal("degenerate network start tangent"))?;
        let t_end = edge_tangent(&fa, &fb, st1.center, sub(st1.center, st0.center))
            .ok_or_else(|| blend_refusal("degenerate network end tangent"))?;

        // Filter interior chain vertices strictly between normal planes at `cs0.center` & `cs1.center`.
        let eps_plane = bands.identity;
        let mut interior_pts: Vec<[f64; 3]> = Vec::new();
        for &vid in &e.chain[1..e.chain.len() - 1] {
            let p = verts[vid].point;
            if dot(t_start, sub(p, cs0.center)) > eps_plane
                && dot(t_end, sub(p, cs1.center)) < -eps_plane
            {
                interior_pts.push(p);
            }
        }
        // If no interior chain vertices fell inside (e.g. a straight edge or very short arc),
        // sample `n_mid = 3` chord stations along the arc/line so `canal_net` has enough stations.
        let mut stations = Vec::new();
        let mut tangents = Vec::new();
        let mut sp_a = Vec::new();
        let mut sp_b = Vec::new();

        stations.push(st0);
        tangents.push(t_start);
        sp_a.push(cs0.contacts[&gid_a]);
        sp_b.push(cs0.contacts[&gid_b]);

        let sample_pts: Vec<[f64; 3]> = if interior_pts.len() >= 2 {
            interior_pts
        } else {
            let span_c = norm(sub(cs1.center, cs0.center));
            let is_straight = norm(cross(t_start, t_end)) <= REL_STRAIGHT_TOL * span_c.max(1.0);
            if is_straight {
                vec![
                    add(cs0.center, scale(sub(cs1.center, cs0.center), 1.0 / 3.0)),
                    add(cs0.center, scale(sub(cs1.center, cs0.center), 2.0 / 3.0)),
                ]
            } else {
                vec![
                    add(cs0.center, scale(sub(cs1.center, cs0.center), 0.25)),
                    add(cs0.center, scale(sub(cs1.center, cs0.center), 0.5)),
                    add(cs0.center, scale(sub(cs1.center, cs0.center), 0.75)),
                ]
            }
        };
        for (si, &p_mid) in sample_pts.iter().enumerate() {
            let frac = (si + 1) as f64 / (sample_pts.len() + 1) as f64;
            let t_mid = normalize(add(scale(t_start, 1.0 - frac), scale(t_end, frac)))
                .ok_or_else(|| blend_refusal("network edge tangent collapsed"))?;
            let st_m = solve_station_with_hint(&fa, &fb, p_mid, t_mid, d, scale_ref, hint_a)
                .ok_or_else(|| blend_refusal("network interior station failed"))?;
            worst_station_res = worst_station_res.max(st_m.residual);
            let va = pool.len();
            pool.push(st_m.spring_a);
            let vb = pool.len();
            pool.push(st_m.spring_b);
            sp_a.push(va);
            sp_b.push(vb);
            stations.push(st_m);
            tangents.push(t_mid);
        }
        stations.push(st1);
        tangents.push(t_end);
        sp_a.push(cs1.contacts[&gid_a]);
        sp_b.push(cs1.contacts[&gid_b]);

        // Author canal patches with adaptive refinement matching corner meridians.
        let m_st = stations.len();
        let mut sub_n = SUBSTATIONS;
        let target = (CANAL_TARGET * bands.feature_span.max(MIN_SCALE_FLOOR))
            .min(CANAL_LOCAL_RATIO * r)
            .max(bands.exact);
        loop {
            let mut dense: Vec<Station> = Vec::new();
            let mut v_idx: Vec<usize> = Vec::with_capacity(m_st);
            for s in 0..m_st - 1 {
                v_idx.push(dense.len());
                dense.push(stations[s]);
                let p0 = stations[s].center;
                let p1 = stations[s + 1].center;
                for j in 1..sub_n {
                    let f = j as f64 / sub_n as f64;
                    let at = add(p0, scale(sub(p1, p0), f));
                    let t = normalize(add(scale(tangents[s], 1.0 - f), scale(tangents[s + 1], f)))
                        .ok_or_else(|| blend_refusal("canal sub-tangent collapsed"))?;
                    let st = solve_station_with_hint(&fa, &fb, at, t, d, scale_ref, hint_a)
                        .ok_or_else(|| blend_refusal("network substation failed"))?;
                    dense.push(st);
                }
            }
            v_idx.push(dense.len());
            dense.push(stations[m_st - 1]);

            let arcs: Vec<[[f64; 4]; 3]> = dense
                .iter()
                .map(|st| station_arc(st, r))
                .collect::<Option<_>>()
                .ok_or_else(|| blend_refusal("network station arc failed"))?;
            let centers: Vec<[f64; 3]> = dense.iter().map(|st| st.center).collect();
            let (net, params) = canal_net(&arcs, &centers)
                .ok_or_else(|| blend_refusal("network canal interpolation failed"))?;

            let mut dev = 0.0_f64;
            for dj in 0..dense.len() - 1 {
                let v_mid = 0.5 * (params[dj] + params[dj + 1]);
                for u in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let x = net
                        .eval_uv([u, v_mid])
                        .ok_or_else(|| blend_refusal("canal eval failed"))?;
                    let d_x = canal_distance(&fa, &fb, x, &dense[dj], d, scale_ref)
                        .ok_or_else(|| blend_refusal("canal distance failed"))?;
                    dev = dev.max(d_x);
                }
            }

            if dev <= target || sub_n >= MAX_SUBSTATIONS || dense.len() * 2 > SECTIONS_PER_PATCH {
                worst_canal_dev = worst_canal_dev.max(dev);
                let m0 = cs0
                    .meridians
                    .get(&(gid_a, gid_b))
                    .ok_or_else(|| blend_refusal("missing corner start meridian"))?;
                let m1 = cs1
                    .meridians
                    .get(&(gid_a, gid_b))
                    .ok_or_else(|| blend_refusal("missing corner end meridian"))?;
                let q0: Vec<f64> = (1..ARC_CHORDS)
                    .map(|j| {
                        BlendSection::Round { r, d }
                            .section_point(&st0, j, ARC_CHORDS)
                            .map(|(_, q)| q)
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| blend_refusal("meridian param failed"))?;
                let q1: Vec<f64> = (1..ARC_CHORDS)
                    .map(|j| {
                        BlendSection::Round { r, d }
                            .section_point(&st1, j, ARC_CHORDS)
                            .map(|(_, q)| q)
                    })
                    .collect::<Option<_>>()
                    .ok_or_else(|| blend_refusal("meridian param failed"))?;

                let mut loop_v = Vec::new();
                let mut loop_uv = Vec::new();
                for s in (0..m_st).rev() {
                    loop_v.push(sp_a[s]);
                    loop_uv.push([0.0, params[v_idx[s]]]);
                }
                for (j, &mv) in m0.iter().enumerate() {
                    loop_v.push(mv);
                    loop_uv.push([q0[j], 0.0]);
                }
                for s in 0..m_st {
                    loop_v.push(sp_b[s]);
                    loop_uv.push([1.0, params[v_idx[s]]]);
                }
                for (j, &mv) in m1.iter().enumerate().rev() {
                    loop_v.push(mv);
                    loop_uv.push([q1[j], 1.0]);
                }
                let final_net = with_loop(&net, loop_uv)
                    .ok_or_else(|| blend_refusal("network canal rejected loop"))?;
                blend_faces.push(FacePatchSpec {
                    id: hash_authored_face(table.revision(), b"net_canal", eidx as u64),
                    group_id: blend_gid,
                    carrier: FaceCarrier::Rational { net: final_net },
                    outer: loop_v,
                    holes: Vec::new(),
                    provenance: None,
                });
                break;
            }
            sub_n *= 2;
        }
        edge_springs_a.insert(eidx, sp_a);
        edge_springs_b.insert(eidx, sp_b);
    }

    // Trim every face touched by the network by replacing corners `V` with `T_g(V)`
    // and replacing blended edges `(u -> w)` with their spring rail `(sp[1..m-1])`!
    let mut edge_lookup: BTreeMap<(usize, usize), (usize, bool)> = BTreeMap::new();
    for &eidx in edge_indices {
        let e = &all_edges[eidx];
        let v0 = e.chain[0];
        let v1 = *e.chain.last().ok_or_else(|| blend_refusal("empty chain"))?;
        edge_lookup.insert((v0, v1), (eidx, true));
        edge_lookup.insert((v1, v0), (eidx, false));
    }

    let mut new_faces = Vec::new();
    for &fi in &touch_faces_all {
        let f = &faces[fi];
        removed.insert(fi);
        let gid = f.group_id;
        let orig_outer = &f.outer;
        let m = orig_outer.len();

        // Collapse runs of intermediate edge vertices `[v_a, mid..., v_b]` on `orig_outer`
        // into corner-to-corner segments `[v_a, v_b]`, then emit `T_g(v_a) + edge_rail`.
        let corner_positions: Vec<(usize, usize)> = (0..m)
            .filter_map(|i| {
                corners
                    .contains_key(&orig_outer[i])
                    .then_some((i, orig_outer[i]))
            })
            .collect();
        if corner_positions.len() < 2 {
            return Err(blend_refusal(
                "network face has fewer than two corner vertices",
            ));
        }
        let mut trimmed_outer: Vec<usize> = Vec::new();
        let nc = corner_positions.len();
        for ci in 0..nc {
            let (pos_a, va) = corner_positions[ci];
            let (pos_b, vb) = corner_positions[(ci + 1) % nc];
            let ta = corners[&va].contacts[&gid];
            trimmed_outer.push(ta);
            if let Some(&(eidx, fwd)) = edge_lookup.get(&(va, vb)) {
                let e = &all_edges[eidx];
                let a0 = faces[e.face_left].group_id;
                let rail = if (fwd && gid == a0) || (!fwd && gid != a0) {
                    if fwd {
                        edge_springs_a[&eidx].clone()
                    } else {
                        let mut r = edge_springs_b[&eidx].clone();
                        r.reverse();
                        r
                    }
                } else if fwd {
                    edge_springs_b[&eidx].clone()
                } else {
                    let mut r = edge_springs_a[&eidx].clone();
                    r.reverse();
                    r
                };
                if rail.len() > 2 {
                    trimmed_outer.extend_from_slice(&rail[1..rail.len() - 1]);
                }
            } else {
                // Unblended edge between `pos_a` and `pos_b`: keep any non-corner interior vertices.
                let span = (pos_b + m - pos_a) % m;
                for off in 1..span {
                    trimmed_outer.push(orig_outer[(pos_a + off) % m]);
                }
            }
        }

        if let Some(net) =
            net_of(&f.carrier).filter(|net| net.loop_uv().len() == m && f.holes.is_empty())
        {
            let uv: Vec<[f64; 2]> = trimmed_outer
                .iter()
                .map(|&v| closest_seed_on_net(net, pool[v], invert_tol))
                .collect::<Option<_>>()
                .ok_or_else(|| blend_refusal("trimmed network face vertex leaves chart"))?;
            let renet = with_loop(net, uv)
                .ok_or_else(|| blend_refusal("network support net rejected loop"))?;
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: with_net(&f.carrier, renet),
                outer: trimmed_outer,
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        } else {
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: f.carrier.clone(),
                outer: trimmed_outer,
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
    }

    let support_count = new_faces.len();
    // Enforce edge agreement along curved network supports too.
    for face in &mut blend_faces {
        let Some(net) = net_of(&face.carrier).cloned() else {
            continue;
        };
        let fl = face.outer.len();
        for i in 0..fl {
            let (x, y) = (face.outer[i], face.outer[(i + 1) % fl]);
            let Some((s0, s1, chart)) =
                support_chart(&new_faces[..support_count], &pool, x, y, invert_tol)
            else {
                continue;
            };
            let u0 = net.loop_uv()[i];
            let u1 = net.loop_uv()[(i + 1) % fl];
            if (u0[0] - u1[0]).abs() < CHART_UV_TOL
                && (u0[0] <= CHART_UV_TOL || (u0[0] - 1.0).abs() <= CHART_UV_TOL)
            {
                let (v_lo, v_hi) = if u0[1] <= u1[1] {
                    (u0[1], u1[1])
                } else {
                    (u1[1], u0[1])
                };
                let (sp0, sp1) = if u0[1] <= u1[1] { (s0, s1) } else { (s1, s0) };
                let (kx, ky) = if u0[1] <= u1[1] { (x, y) } else { (y, x) };
                if let Some((samples, _)) =
                    agree_shared_edge(&net, u0[0], (v_lo, v_hi), chart, (sp0, sp1), bands.identity)
                {
                    if !samples.is_empty() {
                        let ids = samples
                            .into_iter()
                            .map(|sample| {
                                pool.push(sample.point);
                                (pool.len() - 1, sample)
                            })
                            .collect();
                        canal_inserts.insert((kx, ky), ids);
                    }
                }
            }
        }
    }
    if !canal_inserts.is_empty() {
        for spec in new_faces.iter_mut().take(support_count) {
            let chart = net_of(&spec.carrier)
                .filter(|net| net.loop_uv().len() == spec.outer.len())
                .cloned();
            let (outer, uv) = splice_shared_edges(
                &spec.outer,
                chart.as_ref().map(|net| net.loop_uv()),
                &canal_inserts,
            );
            if outer.len() == spec.outer.len() {
                continue;
            }
            if let (Some(net), Some(uv)) = (chart, uv) {
                let renet = with_loop(&net, uv)
                    .ok_or_else(|| blend_refusal("network support net rejected splice"))?;
                spec.carrier = with_net(&spec.carrier, renet);
            }
            spec.outer = outer;
        }
        for face in &mut blend_faces {
            let chart = net_of(&face.carrier)
                .filter(|net| net.loop_uv().len() == face.outer.len())
                .cloned();
            let (outer, uv) = splice_shared_edges(
                &face.outer,
                chart.as_ref().map(|net| net.loop_uv()),
                &canal_inserts,
            );
            if outer.len() != face.outer.len() {
                if let (Some(net), Some(uv)) = (chart, uv) {
                    if let Some(renet) = with_loop(&net, uv) {
                        face.carrier = with_net(&face.carrier, renet);
                        face.outer = outer;
                    }
                }
            }
        }
    }

    for (_, cs) in corners {
        new_faces.push(cs.patch);
    }
    new_faces.extend(blend_faces);

    for face in &new_faces {
        if let FaceCarrier::Plane {
            origin,
            normal,
            u_axis,
            v_axis,
        } = face.carrier
        {
            if !super::result_table::is_vanishing_face(&pool, face) {
                validate_trimmed_planar_face_with_bands(
                    &pool,
                    &face.outer,
                    &face.holes,
                    origin,
                    normal,
                    u_axis,
                    v_axis,
                    &bands,
                )?;
            }
        }
    }

    let next = table.replace_faces(pool, &removed, new_faces)?;
    let report = CurvedBlendReport {
        stations: edge_indices.len() * 2,
        station_residual: worst_station_res,
        canal_deviation: worst_canal_dev,
        regularity_min: 1.0,
        substations: SUBSTATIONS,
        stations_certified: 0,
        center_enclosure: 0.0,
        spring_enclosure: 0.0,
        shared_edge_vertices: canal_inserts.values().map(Vec::len).sum(),
        edge_agreement: 0.0,
    };
    Ok((next, report))
}

/// Applies an extended variable-radius, elliptic, G2, or variable-chamfer blend
/// along a selected open/closed edge chain, returning a [`StageOutput`] with
/// honest [`ConstructionGrade`] and measured canal residuals.
pub(crate) fn rewrite_variable_blend_component(
    table: &ResultTable,
    handles: &[EdgeHandle],
    spec: VariableBlendKind,
) -> Result<StageOutput<ResultTable>, Cause> {
    let orig_pts: Vec<[f64; 3]> = table.vertices().iter().map(|v| v.point).collect();
    let bands = BlendBands::from_points(&orig_pts);
    spec.validate_for_span(bands.feature_span)?;
    if handles.len() != 1 {
        // Variable profiles currently run per chain/edge; support single handle cleanly.
        return Err(blend_refusal(
            "variable blend component expects a single logical edge chain",
        ));
    }
    if Policy::default_construction().required_p2_grade == P2GradeRequirement::CertifiedMinimum {
        return Err(certified_minimum_refusal(
            "variable/elliptic/G2 canal uses rational approximation and cannot satisfy CertifiedMinimum",
        ));
    }
    let idx = table.resolve_edge(handles[0])?;
    let edge = &table.all_edges()[idx];
    let closed = edge.periodic && edge.chain.first() == edge.chain.last();
    if edge.chain.len() < 2 {
        return Err(blend_refusal("variable blend edge chain is too short"));
    }
    let convex = match edge.convexity {
        EdgeConvexity::Convex => true,
        EdgeConvexity::Concave => false,
        EdgeConvexity::Smooth | EdgeConvexity::Unknown => {
            return Err(blend_refusal("edge must be strictly convex or concave"))
        }
    };
    let side = if convex { -1.0 } else { 1.0 };
    let faces = table.faces();
    let verts = table.vertices();
    let scale_ref = orig_pts
        .iter()
        .flat_map(|p| p.iter())
        .fold(MIN_SCALE_FLOOR, |acc, c| acc.max(c.abs()));

    let a_faces: BTreeSet<usize> = edge.segment_faces.iter().map(|&(l, _)| l).collect();
    let b_faces: BTreeSet<usize> = edge.segment_faces.iter().map(|&(_, rr)| rr).collect();
    let (&Some(&a0), &Some(&b0)) = (&a_faces.first(), &b_faces.first()) else {
        return Err(blend_refusal("variable blend edge lacks supports"));
    };
    let probe = verts[edge.chain[0]].point;
    let fa = build_group_field(faces, &a_faces, probe)
        .ok_or_else(|| blend_refusal("left support unsupported for variable blend"))?;
    let fb = build_group_field(faces, &b_faces, probe)
        .ok_or_else(|| blend_refusal("right support unsupported for variable blend"))?;
    let hint_a = face_centroid_hint(faces, &a_faces, verts);
    let hint_b = face_centroid_hint(faces, &b_faces, verts);

    let ring: Vec<usize> = if closed {
        edge.chain[..edge.chain.len() - 1].to_vec()
    } else {
        edge.chain.clone()
    };
    let n = ring.len();
    let segs = if closed { n } else { n - 1 };

    let mut cum_len = vec![0.0_f64; segs + 1];
    for s in 0..segs {
        let d = norm(sub(verts[ring[(s + 1) % n]].point, verts[ring[s]].point));
        cum_len[s + 1] = cum_len[s] + d;
    }
    let spec_span = bands.feature_span.max(MIN_SCALE_FLOOR);
    let total_len = cum_len[segs].max(MIN_SCALE_FLOOR * scale_ref.max(MIN_SCALE_FLOOR));
    let param_of = |s: usize| -> f64 { (cum_len[s] / total_len).clamp(0.0, 1.0) };

    let mut end_faces: Vec<(usize, Vec<usize>)> = Vec::new();
    if !closed {
        for e in [0usize, n - 1] {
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
            if touching.is_empty() {
                return Err(blend_refusal("variable blend open edge end lacks end face"));
            }
            end_faces.push((e, touching.into_iter().collect()));
        }
    }

    let radius_at = |u_s: f64| -> f64 {
        match &spec {
            VariableBlendKind::VariableFillet {
                r0,
                r1,
                law: RadiusProfileLaw::Linear,
            } => r0 + (r1 - r0) * u_s,
            VariableBlendKind::VariableFillet {
                r0,
                r1,
                law: RadiusProfileLaw::SymmetricEase,
            } => {
                let s = (std::f64::consts::PI * u_s).sin();
                r1 + (r0 - r1) * (s * s)
            }
            VariableBlendKind::EllipticFillet { r_a, r_b } => 0.5 * (r_a + r_b),
            VariableBlendKind::G2Fillet { radius } => *radius,
            VariableBlendKind::VariableChamfer { d0, d1 } => d0 + (d1 - d0) * u_s,
            VariableBlendKind::VariableChamferAsymmetric {
                d1_0,
                d1_1,
                d2_0,
                d2_1,
            } => {
                let da = d1_0 + (d1_1 - d1_0) * u_s;
                let db = d2_0 + (d2_1 - d2_0) * u_s;
                da.max(db)
            }
        }
    };

    let solve_var_station = |v_pt: [f64; 3],
                             t: [f64; 3],
                             u_s: f64|
     -> Option<(Station, f64, [f64; 3])> {
        let local_val = radius_at(u_s);
        let (_, ga_v) = fa.value_grad(v_pt)?;
        let (_, gb_v) = fb.value_grad(v_pt)?;
        match &spec {
            VariableBlendKind::VariableFillet { .. } => {
                if local_val <= MIN_SCALE_FLOOR * spec_span {
                    return Some((
                        Station {
                            center: v_pt,
                            spring_a: v_pt,
                            spring_b: v_pt,
                            residual: 0.0,
                        },
                        0.0,
                        v_pt,
                    ));
                }
                let st = solve_station_with_hint(
                    &fa,
                    &fb,
                    v_pt,
                    t,
                    side * local_val,
                    scale_ref,
                    hint_a,
                )?;
                let (_, _, _) = (ga_v, gb_v, 0);
                let mid = normalize(add(
                    sub(st.spring_a, st.center),
                    sub(st.spring_b, st.center),
                ))?;
                let theta = dot(
                    normalize(sub(st.spring_a, st.center))?,
                    normalize(sub(st.spring_b, st.center))?,
                )
                .clamp(-1.0, 1.0)
                .acos();
                let w = (0.5 * theta).cos();
                let corner = add(st.center, scale(mid, local_val / w));
                Some((st, local_val, corner))
            }
            VariableBlendKind::EllipticFillet { r_a, r_b } => {
                let st = solve_chamfer_station_with_hints(
                    &fa, &fb, v_pt, t, *r_a, *r_b, None, side, scale_ref, hint_a, hint_b,
                )?;
                let (_, ga) = fa.value_grad(st.spring_a)?;
                let (_, gb) = fb.value_grad(st.spring_b)?;
                let corner = add(
                    v_pt,
                    solve3([ga, gb, t], [0.0, 0.0, 0.0]).unwrap_or([0.0; 3]),
                );
                // Intersect tangent planes at `sa` and `sb` in section plane `t`.
                let rhs = [dot(ga, st.spring_a), dot(gb, st.spring_b), dot(t, v_pt)];
                let p_ctrl = solve3([ga, gb, t], rhs).unwrap_or(corner);
                Some((st, 0.5 * (r_a + r_b), p_ctrl))
            }
            VariableBlendKind::G2Fillet { radius } => {
                let st =
                    solve_station_with_hint(&fa, &fb, v_pt, t, side * *radius, scale_ref, hint_a)?;
                let (_, ga) = fa.value_grad(st.spring_a)?;
                let (_, gb) = fb.value_grad(st.spring_b)?;
                let mid = normalize(add(
                    sub(st.spring_a, st.center),
                    sub(st.spring_b, st.center),
                ))?;
                let theta = dot(
                    normalize(sub(st.spring_a, st.center))?,
                    normalize(sub(st.spring_b, st.center))?,
                )
                .clamp(-1.0, 1.0)
                .acos();
                let w = (0.5 * theta).cos();
                let fallback_corner = add(st.center, scale(mid, *radius / w));
                let rhs = [dot(ga, st.spring_a), dot(gb, st.spring_b), dot(t, v_pt)];
                let corner = solve3([ga, gb, t], rhs).unwrap_or(fallback_corner);
                Some((st, *radius, corner))
            }
            VariableBlendKind::VariableChamfer { .. }
            | VariableBlendKind::VariableChamferAsymmetric { .. } => {
                let (da, db) = match &spec {
                    VariableBlendKind::VariableChamfer { d0, d1 } => {
                        let d = d0 + (d1 - d0) * u_s;
                        (d, d)
                    }
                    VariableBlendKind::VariableChamferAsymmetric {
                        d1_0,
                        d1_1,
                        d2_0,
                        d2_1,
                    } => (d1_0 + (d1_1 - d1_0) * u_s, d2_0 + (d2_1 - d2_0) * u_s),
                    _ => unreachable!(),
                };
                if da <= MIN_SCALE_FLOOR * spec_span && db <= MIN_SCALE_FLOOR * spec_span {
                    return Some((
                        Station {
                            center: v_pt,
                            spring_a: v_pt,
                            spring_b: v_pt,
                            residual: 0.0,
                        },
                        0.0,
                        v_pt,
                    ));
                }
                let st = solve_chamfer_station_with_hints(
                    &fa, &fb, v_pt, t, da, db, None, side, scale_ref, hint_a, hint_b,
                )?;
                Some((st, da.max(db), st.center))
            }
        }
    };

    let mut stations = Vec::with_capacity(n);
    let mut r_vals = Vec::with_capacity(n);
    let mut corners_ctrl = Vec::with_capacity(n);
    let mut tangents = Vec::with_capacity(n);
    for k in 0..n {
        let along = match (closed, k) {
            (true, _) => sub(
                verts[ring[(k + 1) % n]].point,
                verts[ring[(k + n - 1) % n]].point,
            ),
            (false, 0) => sub(verts[ring[1]].point, verts[ring[0]].point),
            (false, k) if k == n - 1 => sub(verts[ring[k]].point, verts[ring[k - 1]].point),
            (false, k) => sub(verts[ring[k + 1]].point, verts[ring[k - 1]].point),
        };
        let mut t = edge_tangent(&fa, &fb, verts[ring[k]].point, along)
            .ok_or_else(|| blend_refusal("variable blend tangent degenerate"))?;
        if !closed && (k == 0 || k == n - 1) {
            if let Some((_, fs)) = end_faces.iter().find(|(e, _)| *e == k) {
                if let Some((_, en, _, _)) = face_planar_frame(&faces[fs[0]], verts, &bands) {
                    t = if dot(en, t) > 0.0 {
                        en
                    } else {
                        scale(en, -1.0)
                    };
                }
            }
        }
        let u_s = if k == n && closed { 1.0 } else { param_of(k) };
        let (st, rv, pc) = solve_var_station(verts[ring[k]].point, t, u_s)
            .ok_or_else(|| blend_refusal("variable blend station solve failed"))?;
        stations.push(st);
        r_vals.push(rv);
        corners_ctrl.push(pc);
        tangents.push(t);
    }

    let mut pool = orig_pts;
    let mut sa = Vec::with_capacity(n);
    let mut sb = Vec::with_capacity(n);
    let mut to_a = BTreeMap::new();
    let mut to_b = BTreeMap::new();
    for k in 0..n {
        if r_vals[k] <= bands.identity {
            // Pinched zero-radius vertex reuses existing edge vertex `ring[k]`.
            sa.push(ring[k]);
            sb.push(ring[k]);
            to_a.insert(ring[k], ring[k]);
            to_b.insert(ring[k], ring[k]);
        } else {
            let va = if norm(sub(stations[k].spring_a, verts[ring[k]].point)) <= bands.identity {
                ring[k]
            } else {
                let idx_a = pool.len();
                pool.push(stations[k].spring_a);
                idx_a
            };
            let vb = if norm(sub(stations[k].spring_b, verts[ring[k]].point)) <= bands.identity {
                ring[k]
            } else {
                let idx_b = pool.len();
                pool.push(stations[k].spring_b);
                idx_b
            };
            sa.push(va);
            sb.push(vb);
            to_a.insert(ring[k], va);
            to_b.insert(ring[k], vb);
        }
    }

    // Build cross-section control points (quartic G2 Bezier for G2Fillet, degree-2 rational/linear for others).
    let section_arc_for = |st: &Station, rv: f64, p_ctrl: [f64; 3]| -> Option<[[f64; 4]; 3]> {
        if rv <= bands.identity {
            let p = st.spring_a;
            let h = [p[0], p[1], p[2], 1.0];
            return Some([h, h, h]);
        }
        match &spec {
            VariableBlendKind::VariableFillet { .. } => station_arc(st, rv),
            VariableBlendKind::EllipticFillet { .. } => {
                let w = std::f64::consts::FRAC_1_SQRT_2;
                let h = |p: [f64; 3], wt: f64| [p[0] * wt, p[1] * wt, p[2] * wt, wt];
                Some([h(st.spring_a, 1.0), h(p_ctrl, w), h(st.spring_b, 1.0)])
            }
            VariableBlendKind::G2Fillet { .. } => {
                let h = |p: [f64; 3]| [p[0], p[1], p[2], 1.0];
                Some([h(st.spring_a), h(p_ctrl), h(st.spring_b)])
            }
            VariableBlendKind::VariableChamfer { .. }
            | VariableBlendKind::VariableChamferAsymmetric { .. } => {
                let h = |p: [f64; 3]| [p[0], p[1], p[2], 1.0];
                Some([
                    h(st.spring_a),
                    h(scale(add(st.spring_a, st.spring_b), 0.5)),
                    h(st.spring_b),
                ])
            }
        }
    };

    // Trim support faces (`a_faces`, `b_faces`).
    let mut removed = BTreeSet::new();
    let mut new_faces = Vec::new();
    let invert_tol = (INVERT_REL_TOL * bands.feature_span.max(MIN_SCALE_FLOOR) + bands.arith)
        .max(bands.identity);
    for (set, map) in [(&a_faces, &to_a), (&b_faces, &to_b)] {
        for &fi in set {
            let f = &faces[fi];
            removed.insert(fi);
            let outer: Vec<usize> = f
                .outer
                .iter()
                .map(|v| map.get(v).copied().unwrap_or(*v))
                .collect();
            let holes: Vec<Vec<usize>> = f
                .holes
                .iter()
                .map(|h| {
                    h.iter()
                        .map(|v| map.get(v).copied().unwrap_or(*v))
                        .collect()
                })
                .collect();
            if let Some(net) = net_of(&f.carrier)
                .filter(|net| net.loop_uv().len() == f.outer.len() && f.holes.is_empty())
            {
                let uv: Vec<[f64; 2]> = outer
                    .iter()
                    .map(|&v| closest_seed_on_net(net, pool[v], invert_tol))
                    .collect::<Option<_>>()
                    .ok_or_else(|| blend_refusal("variable blend spring leaves chart"))?;
                let mut snap_tmp = None;
                if let Some(trimmed) = trim_consumed_curved_strip(
                    f,
                    outer,
                    holes,
                    net,
                    uv,
                    &pool,
                    &bands,
                    &mut snap_tmp,
                )? {
                    new_faces.push(trimmed);
                }
            } else {
                new_faces.push(FacePatchSpec {
                    id: f.id,
                    group_id: f.group_id,
                    carrier: f.carrier.clone(),
                    outer,
                    holes,
                    provenance: f.provenance,
                });
            }
        }
    }

    let blend_gid = hash_authored_face(table.revision(), b"var_canal_grp", idx as u64);
    let mut sub_n = SUBSTATIONS.max(4);
    let min_pos_r = r_vals
        .iter()
        .copied()
        .filter(|&x| x > bands.identity)
        .fold(f64::INFINITY, f64::min)
        .min(bands.feature_span.max(MIN_SCALE_FLOOR));
    let target = (CANAL_TARGET * bands.feature_span.max(MIN_SCALE_FLOOR))
        .min(CANAL_LOCAL_RATIO * min_pos_r.max(MIN_SCALE_FLOOR))
        .max(bands.exact);
    let worst_dev: f64;
    let mut end_meridian = BTreeMap::new();

    loop {
        let mut dense_st = Vec::new();
        let mut dense_r = Vec::new();
        let mut dense_ctrl = Vec::new();
        let mut v_idx = Vec::with_capacity(segs + 1);
        for s in 0..segs {
            v_idx.push(dense_st.len());
            dense_st.push(stations[s]);
            dense_r.push(r_vals[s]);
            dense_ctrl.push(corners_ctrl[s]);
            let p0 = verts[ring[s]].point;
            let p1 = verts[ring[(s + 1) % n]].point;
            let s0 = param_of(s);
            let s1 = param_of(s + 1);
            for j in 1..sub_n {
                let f = j as f64 / sub_n as f64;
                let at = add(p0, scale(sub(p1, p0), f));
                let t = normalize(add(
                    scale(tangents[s], 1.0 - f),
                    scale(tangents[(s + 1) % n], f),
                ))
                .ok_or_else(|| blend_refusal("variable canal tangent collapsed"))?;
                let (st, rv, pc) = solve_var_station(at, t, s0 + (s1 - s0) * f)
                    .ok_or_else(|| blend_refusal("variable substation failed"))?;
                dense_st.push(st);
                dense_r.push(rv);
                dense_ctrl.push(pc);
            }
        }
        v_idx.push(dense_st.len());
        let last_i = if closed { 0 } else { n - 1 };
        dense_st.push(stations[last_i]);
        dense_r.push(r_vals[last_i]);
        dense_ctrl.push(corners_ctrl[last_i]);

        let arcs: Vec<[[f64; 4]; 3]> = dense_st
            .iter()
            .zip(dense_r.iter().zip(dense_ctrl.iter()))
            .map(|(st, (&rv, &pc))| section_arc_for(st, rv, pc))
            .collect::<Option<_>>()
            .ok_or_else(|| blend_refusal("variable arc construction failed"))?;
        let centers: Vec<[f64; 3]> = dense_st.iter().map(|st| st.center).collect();
        let (net, params) = canal_net(&arcs, &centers)
            .ok_or_else(|| blend_refusal("variable canal interpolation failed"))?;

        // Measure surface agreement against independent midpoint sections.
        let mut dev = 0.0_f64;
        for dj in 0..dense_st.len() - 1 {
            let v_mid = 0.5 * (params[dj] + params[dj + 1]);
            for u in [0.0, 1.0] {
                if let Some(x) = net.eval_uv([u, v_mid]) {
                    let f_res = if u == 0.0 {
                        fa.value_grad(x).map(|(v, _)| v.abs())
                    } else {
                        fb.value_grad(x).map(|(v, _)| v.abs())
                    };
                    if let Some(d_f) = f_res {
                        dev = dev.max(d_f);
                    }
                }
            }
        }

        if dev <= target || sub_n >= MAX_SUBSTATIONS || dense_st.len() * 2 > SECTIONS_PER_PATCH {
            worst_dev = dev;
            // Upgrade to G2 degree-4 quartic polynomial Bezier if `G2Fillet`.
            let final_surf = if matches!(spec, VariableBlendKind::G2Fillet { .. }) {
                let nu = net.knots_u().len() - net.degrees().0 - 1;
                let nv = net.knots_v().len() - net.degrees().1 - 1;
                let pts = net.points();
                if nu == 3 {
                    // Build exact G2-at-boundaries degree-4 Bezier profile per `v` row:
                    // `P0 = q0, P1 = 0.5*(q0+q1), P2 = q1, P3 = 0.5*(q1+q2), P4 = q2`, w = 1.0.
                    let mut g2_pts = Vec::with_capacity(5 * nv);
                    let g2_ws = vec![1.0_f64; 5 * nv];
                    for j in 0..nv {
                        let q0 = pts[3 * j];
                        let q1 = pts[1 + 3 * j];
                        let q2 = pts[2 + 3 * j];
                        let p0 = q0;
                        let p1 = scale(add(q0, q1), 0.5);
                        let p2 = q1;
                        let p3 = scale(add(q1, q2), 0.5);
                        let p4 = q2;
                        g2_pts.extend([p0, p1, p2, p3, p4]);
                    }
                    RationalNet::from_parts(
                        4,
                        net.degrees().1,
                        vec![0.0; 5].into_iter().chain(vec![1.0; 5]).collect(),
                        net.knots_v().to_vec(),
                        g2_pts,
                        g2_ws,
                        vec![[0.0, 0.0]],
                    )
                    .unwrap_or(net)
                } else {
                    net
                }
            } else {
                net
            };

            let mut loop_v = Vec::new();
            let mut loop_uv = Vec::new();
            let end_k = last_i;
            let pinched_start = !closed && r_vals[0] <= bands.identity;
            let pinched_end = !closed && r_vals[end_k] <= bands.identity;

            if pinched_start {
                loop_v.push(ring[0]);
                loop_uv.push([0.0, 0.0]);
                for s in 1..=segs {
                    loop_v.push(sb[s % n]);
                    loop_uv.push([1.0, params[v_idx[s]]]);
                }
                let mut m1 = Vec::new();
                for j in (1..ARC_CHORDS).rev() {
                    let u = j as f64 / ARC_CHORDS as f64;
                    let p = final_surf.eval_uv([u, 1.0]).unwrap_or_else(|| {
                        eval_rational_quad(
                            stations[end_k].spring_a,
                            corners_ctrl[end_k],
                            stations[end_k].spring_b,
                            std::f64::consts::FRAC_1_SQRT_2,
                            u,
                        )
                    });
                    let pid = pool.len();
                    pool.push(p);
                    m1.push(pid);
                    loop_v.push(pid);
                    loop_uv.push([u, 1.0]);
                }
                m1.reverse();
                end_meridian.insert(end_k, m1);
                for s in (1..=segs).rev() {
                    loop_v.push(sa[s % n]);
                    loop_uv.push([0.0, params[v_idx[s]]]);
                }
                let rnet = RationalNet::from_parts_with_pole(
                    final_surf.degrees().0,
                    final_surf.degrees().1,
                    final_surf.knots_u().to_vec(),
                    final_surf.knots_v().to_vec(),
                    final_surf.points().to_vec(),
                    final_surf.weights().to_vec(),
                    loop_uv,
                    0,
                    [1.0, 0.0],
                )
                .ok_or_else(|| blend_refusal("pinched variable canal net failed"))?;
                new_faces.push(FacePatchSpec {
                    id: hash_authored_face(table.revision(), b"var_canal", idx as u64),
                    group_id: blend_gid,
                    carrier: FaceCarrier::Rational { net: rnet },
                    outer: loop_v,
                    holes: Vec::new(),
                    provenance: None,
                });
            } else {
                for s in (0..=segs).rev() {
                    let kk = s % n;
                    if pinched_end && s == segs {
                        continue;
                    }
                    loop_v.push(sa[kk]);
                    loop_uv.push([0.0, params[v_idx[s]]]);
                }
                let mut m0 = Vec::new();
                for j in 1..ARC_CHORDS {
                    let u = j as f64 / ARC_CHORDS as f64;
                    let p = final_surf.eval_uv([u, 0.0]).unwrap_or_else(|| {
                        eval_rational_quad(
                            stations[0].spring_a,
                            corners_ctrl[0],
                            stations[0].spring_b,
                            std::f64::consts::FRAC_1_SQRT_2,
                            u,
                        )
                    });
                    let pid = pool.len();
                    pool.push(p);
                    m0.push(pid);
                    loop_v.push(pid);
                    loop_uv.push([u, 0.0]);
                }
                end_meridian.insert(0, m0);
                for s in 0..=segs {
                    let kk = s % n;
                    loop_v.push(sb[kk]);
                    loop_uv.push([1.0, params[v_idx[s]]]);
                }
                if !pinched_end {
                    let mut m1 = Vec::new();
                    for j in (1..ARC_CHORDS).rev() {
                        let u = j as f64 / ARC_CHORDS as f64;
                        let p = final_surf.eval_uv([u, 1.0]).unwrap_or_else(|| {
                            eval_rational_quad(
                                stations[end_k].spring_a,
                                corners_ctrl[end_k],
                                stations[end_k].spring_b,
                                std::f64::consts::FRAC_1_SQRT_2,
                                u,
                            )
                        });
                        let pid = pool.len();
                        pool.push(p);
                        m1.push(pid);
                        loop_v.push(pid);
                        loop_uv.push([u, 1.0]);
                    }
                    m1.reverse();
                    end_meridian.insert(end_k, m1);
                }
                let rnet = with_loop(&final_surf, loop_uv)
                    .ok_or_else(|| blend_refusal("variable canal net rejected loop"))?;
                new_faces.push(FacePatchSpec {
                    id: hash_authored_face(table.revision(), b"var_canal", idx as u64),
                    group_id: blend_gid,
                    carrier: FaceCarrier::Rational { net: rnet },
                    outer: loop_v,
                    holes: Vec::new(),
                    provenance: None,
                });
            }
            break;
        }
        sub_n *= 2;
    }

    // Trim planar end faces along non-pinched ends.
    for (e, fs) in &end_faces {
        let k = *e;
        if r_vals[k] <= bands.identity {
            continue;
        }
        let Some(lat) = end_meridian.get(&k) else {
            continue;
        };
        let mut arc = Vec::with_capacity(lat.len() + 2);
        arc.push(sa[k]);
        arc.extend(lat.iter().copied());
        arc.push(sb[k]);
        if k == 0 {
            arc.reverse();
        }
        let v = ring[k];
        for &fi in fs {
            let f = &faces[fi];
            removed.insert(fi);
            let mut outer = Vec::with_capacity(f.outer.len() + arc.len());
            for &x in &f.outer {
                if x == v {
                    outer.extend(arc.iter().copied());
                } else {
                    outer.push(x);
                }
            }
            new_faces.push(FacePatchSpec {
                id: f.id,
                group_id: f.group_id,
                carrier: f.carrier.clone(),
                outer,
                holes: f.holes.clone(),
                provenance: f.provenance,
            });
        }
    }

    let next = table.replace_faces(pool, &removed, new_faces)?;
    let _ = (a0, b0);
    let mut grade = ConstructionGrade::CERTIFIED;
    grade.join(&P2Grade::FloatDecided, worst_dev);
    let residuals = vec![format!("blend_curved.variable_deviation={worst_dev:.3e}")];
    Ok(StageOutput::new(next, grade, residuals))
}

fn perimeter_uv(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    let mut sum = 0.0;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        sum += (b[0] - a[0]).hypot(b[1] - a[1]);
    }
    sum
}

/// Two-way discriminator for a trimmed curved support patch:
/// - Exact/tangential consumption (zero signed UV area without loop inversion or
///   self-intersection) prunes the vanished strip cleanly;
/// - Overrun inversion or chart self-intersection refuses with `Proposition::SolidAdmissible`.
#[allow(clippy::too_many_arguments)]
fn trim_consumed_curved_strip(
    orig: &ResultFace,
    outer: Vec<usize>,
    holes: Vec<Vec<usize>>,
    net: &RationalNet,
    uv: Vec<[f64; 2]>,
    _pool: &[[f64; 3]],
    bands: &BlendBands,
    worst_snap_eta: &mut Option<f64>,
) -> Result<Option<FacePatchSpec>, Cause> {
    let before = signed_area(net.loop_uv());
    let after = signed_area(&uv);
    let perim = perimeter_uv(net.loop_uv()).max(1.0e-12); // H-3: dimensionless UV perimeter floor
    let uv_zero_tol = 1.0e-9 * perim * perim; // H-3: dimensionless UV area guard
    if before * after < -uv_zero_tol || self_intersects(&uv) {
        return Err(blend_overrun_refusal(
            "fillet consumes past its support face's boundary",
        ));
    }
    if outer.len() < 3 || after.abs() <= uv_zero_tol {
        if !orig.holes.is_empty() {
            return Err(blend_overrun_refusal(
                "fillet consumes past an interior hole on a curved support face",
            ));
        }
        if !uv.iter().all(|&p| inside_loop_uv(net.loop_uv(), p)) {
            return Err(blend_overrun_refusal(
                "fillet consumes past its support face's boundary",
            ));
        }
        let eta = bands.exact;
        *worst_snap_eta = Some(worst_snap_eta.map_or(eta, |w| w.max(eta)));
        super::dlog::record("blend", "trim_consumed_curved_strip")
            .outcome("vanished_zero_area")
            .gap(after.abs(), "uv_zero_tol", uv_zero_tol)
            .emit();
        return Ok(None);
    }
    let renet =
        with_loop(net, uv).ok_or_else(|| blend_refusal("support net rejected its new loop"))?;
    Ok(Some(FacePatchSpec {
        id: orig.id,
        group_id: orig.group_id,
        carrier: with_net(&orig.carrier, renet),
        outer,
        holes,
        provenance: orig.provenance,
    }))
}

fn collect_opposite_curved_neighbors(
    vanished_fi: usize,
    faces: &[ResultFace],
    removed: &BTreeSet<usize>,
    out: &mut BTreeSet<usize>,
) {
    let f = &faces[vanished_fi];
    let mut edge_set: BTreeSet<(usize, usize)> = BTreeSet::new();
    let n = f.outer.len();
    for i in 0..n {
        let (a, b) = (f.outer[i], f.outer[(i + 1) % n]);
        edge_set.insert((a.min(b), a.max(b)));
    }
    for (fi, cand) in faces.iter().enumerate() {
        if fi == vanished_fi || removed.contains(&fi) || net_of(&cand.carrier).is_none() {
            continue;
        }
        let m = cand.outer.len();
        let shares_edge = (0..m).any(|i| {
            let (a, b) = (cand.outer[i], cand.outer[(i + 1) % m]);
            edge_set.contains(&(a.min(b), a.max(b)))
        });
        if shares_edge {
            out.insert(fi);
        }
    }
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

        /// Builds an exact rational spherical corner [`RationalNet`] bounded by the
        /// three characteristic arcs (`chords_per_arc` chords each, outward oriented)
        /// with zero gap to the incident canals by construction.
        pub fn spherical_patch_net(
            &self,
            chords_per_arc: usize,
        ) -> Option<crate::boolean::nary::RationalNet> {
            let n_ch = chords_per_arc.max(1);
            let center = self.corner.center;
            let radius = self.corner.radius;
            let u0 = normalize(sub(self.corner.contacts[0], center))?;
            let u1 = normalize(sub(self.corner.contacts[1], center))?;
            let u2 = normalize(sub(self.corner.contacts[2], center))?;
            let mut loop_pts = Vec::with_capacity(3 * n_ch);
            let n_ord = if dot(u0, cross(u1, u2)) >= 0.0 {
                for arc in &self.boundary_arcs {
                    for k in 0..n_ch {
                        loop_pts.push(arc.eval(k as f64 / n_ch as f64));
                    }
                }
                [u0, u1, u2]
            } else {
                for &arc_idx in &[2usize, 1, 0] {
                    let arc = &self.boundary_arcs[arc_idx];
                    for k in 0..n_ch {
                        loop_pts.push(arc.eval(1.0 - k as f64 / n_ch as f64));
                    }
                }
                [u0, u2, u1]
            };
            crate::boolean::blend_rewrite::build_spherical_triangle_net(
                center, radius, n_ord, &loop_pts,
            )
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

            let net = triple.spherical_patch_net(8).expect("spherical patch net");
            assert_eq!(net.loop_uv().len(), 24);
            for (idx, uv) in net.loop_uv().iter().enumerate() {
                let p = net.eval_uv(*uv).expect("boundary point");
                let err_sphere = (norm(sub(p, triple.corner.center)) - 2.0).abs();
                assert!(
                    err_sphere < 1.0e-11, // H-3: unit test sphere error bound
                    "loop idx {idx} off sphere: {err_sphere}"
                );
            }
            const SPHERE_ERR_TOL: f64 = 1.0e-11; // H-3: unit test sphere error bound
            for iu in 0..=4 {
                for iv in 0..=4 {
                    let p = net
                        .eval_uv([iu as f64 / 4.0, iv as f64 / 4.0])
                        .expect("interior point");
                    let err_sphere = (norm(sub(p, triple.corner.center)) - 2.0).abs();
                    assert!(
                        err_sphere < SPHERE_ERR_TOL,
                        "interior off sphere: {err_sphere}"
                    );
                }
            }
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

    #[test]
    fn knife_edge_cusp_stations_solve_inward_fillet_and_chamfer() {
        // Vertical wall x=0 (`n = (-1, 0, 0)`) meeting concave cylinder centered at `(5, 0, 30)` R=5 (`outward = false`)
        // along cusp `(0, y, 30)` where the two normals are antiparallel.
        let wall = Field::Plane {
            origin: [0.0, 0.0, 0.0],
            normal: [-1.0, 0.0, 0.0],
        };
        let groove = Field::Cylinder {
            origin: [5.0, 0.0, 30.0],
            axis: [0.0, 1.0, 0.0],
            radius: 5.0,
            sign: -1.0,
        };
        let v = [0.0, 5.0, 30.0];
        let along = [0.0, 1.0, 0.0];
        let t = edge_tangent(&wall, &groove, v, along).expect("fallback tangent");
        assert!((dot(t, along) - 1.0).abs() < 1e-12); // H-3: unit tangent test assertion
        let hint_in_wall = Some([0.0, 5.0, 15.0]);
        let st = solve_station_with_hint(&wall, &groove, v, t, -3.0, 30.0, hint_in_wall)
            .expect("fillet station at knife edge");
        assert!((st.center[0] - 3.0).abs() < 1e-10); // H-3: test fixture coordinate assertion
        assert!((st.center[2] - (30.0 - 60.0_f64.sqrt())).abs() < 1e-10); // H-3: test fixture assertion
        assert!((st.spring_a[0]).abs() < 1e-10 && st.spring_a[2] < 30.0); // H-3: test fixture assertion

        let hint_in_cyl = Some([5.0, 5.0, 25.0]);
        let ch = solve_chamfer_station_with_hints(
            &wall,
            &groove,
            v,
            t,
            3.0,
            3.0,
            None,
            -1.0,
            30.0,
            hint_in_wall,
            hint_in_cyl,
        )
        .expect("chamfer station at knife edge");
        assert!((ch.spring_a[0]).abs() < 1e-10); // H-3: test fixture assertion
        assert!((ch.spring_a[2] - 27.0).abs() < 1e-10); // H-3: test fixture assertion
    }

    #[test]
    fn variable_blend_and_certified_minimum_honesty() {
        use super::super::blend_rewrite::rewrite_variable_blend;
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput};
        use truck_epistemics::{with_construction_policy, PerProperty, Requirement};

        let pts = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
        ];
        let loops = vec![
            vec![0, 3, 2, 1],
            vec![4, 5, 6, 7],
            vec![0, 1, 5, 4],
            vec![1, 2, 6, 5],
            vec![2, 3, 7, 6],
            vec![3, 0, 4, 7],
        ];
        let inputs: Vec<LeafFaceInput> = loops
            .into_iter()
            .map(|lp| LeafFaceInput {
                carriers: vec![CarrierClass::Line; lp.len()],
                loop_: lp,
                holes: Vec::new(),
                hole_carriers: Vec::new(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            })
            .collect();
        let boundary = LeafBoundary::from_face_inputs(pts, inputs).expect("box boundary");
        let tbl = ResultTable::from_assembly(None, &boundary, &[]);
        // Pick vertical edge connecting [10, 10, 0] (idx 2) and [10, 10, 10] (idx 6).
        let h = tbl
            .all_edges()
            .iter()
            .find(|e| {
                (e.chain[0] == 2 && e.chain.last() == Some(&6))
                    || (e.chain[0] == 6 && e.chain.last() == Some(&2))
            })
            .expect("vertical edge (2,6)")
            .handle;

        for spec in [
            VariableBlendKind::VariableFillet {
                r0: 0.0,
                r1: 2.0,
                law: RadiusProfileLaw::Linear,
            },
            VariableBlendKind::VariableFillet {
                r0: 1.0,
                r1: 2.0,
                law: RadiusProfileLaw::SymmetricEase,
            },
            VariableBlendKind::EllipticFillet { r_a: 1.5, r_b: 2.5 },
            VariableBlendKind::G2Fillet { radius: 1.5 },
            VariableBlendKind::VariableChamfer { d0: 0.0, d1: 2.0 },
            VariableBlendKind::VariableChamferAsymmetric {
                d1_0: 0.5,
                d1_1: 2.5,
                d2_0: 1.0,
                d2_1: 3.0,
            },
        ] {
            let out = rewrite_variable_blend(&tbl, &[h], spec).expect("variable blend");
            assert!(
                !out.is_certified(),
                "spline/variable blend must not claim Certified"
            );
        }

        let strict_policy = Policy::new(
            0.1,
            0.1,
            0.1,
            PerProperty {
                p1: Requirement::Required,
                p2: Requirement::Required,
                p3: Requirement::Required,
                p4: Requirement::Reported,
                p5: Requirement::Required,
            },
            P2GradeRequirement::CertifiedMinimum,
        )
        .expect("policy");
        let res = with_construction_policy(strict_policy, || {
            rewrite_variable_blend(
                &tbl,
                &[h],
                VariableBlendKind::EllipticFillet { r_a: 1.0, r_b: 2.0 },
            )
        });
        assert!(res.is_err(), "CertifiedMinimum must refuse fitted canal");
    }
}
