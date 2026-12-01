#![deny(clippy::unwrap_used)]

//! G-2B: the exact intersection marcher.
//!
//! G-2's float cover seeds each arc from the upstream mesh SSI. Where the two
//! triangle meshes fail to cross cleanly the SSI polyline simply stops, so the
//! face arrangement is left with dangling ends. This module walks the exact
//! intersection away from such an end:
//!
//! * the tangent is `t = n0 × n1` (normalized, oriented to continue the arc);
//! * a predictor step of `h` model units is corrected by Newton on the 4×4
//!   system `S0(u, v) - S1(s, t) = 0` plus the plane constraint
//!   `(midpoint - P_pred)·t = 0` (the same formulation as truck-geometry's
//!   private `decorators::intersection_curve::double_projection`, via the
//!   public [`truck_base::newton::solve`]);
//! * `h` halves on a Newton failure or a turn above [`TURN_MAX`], grows on an
//!   easy step, and is bounded by [`H_MIN`] and [`H_MAX`].
//!
//! Every marched point carries its Newton residual (model units); a marched
//! arc is `FloatDecided` with `eta = max residual`. The mesh only seeds.

use truck_base::cgmath64::{EuclideanSpace, InnerSpace, Matrix4, Point3, Vector3, Vector4};
use truck_base::newton::{self, CalcOutput};
use truck_geometry::prelude::{ParametricSurface, ParametricSurface3D};

/// The initial predictor step, in model units.
pub const H_INIT: f64 = 0.05;
/// The predictor-step floor: below this a failed Newton stops `StepFloor`.
pub const H_MIN: f64 = 1.0e-6;
/// The legacy fixed predictor-step cap (also the lower bound of adaptive `h_max`).
pub const H_MAX: f64 = 0.5;
/// Upper cap on adaptive predictor step length (model units).
pub const ADAPTIVE_H_MAX_CAP: f64 = 50.0;
/// Maximum fraction of a surface's UV span crossed in a single adaptive step
/// (matches OCCT `IntWalk_PWalking` `MaxStep = 0.05`).
pub const MAX_UV_STEP: f64 = 0.05;
/// Default chordal sagitta bound (model units, 10 um — 10x tighter than
/// `tau_in = 0.1 mm`) controlling adaptive step refinement (OCCT `Fleche`).
pub const DEFAULT_SAG_TOL: f64 = 1.0e-2;
/// The largest turn angle (radians) accepted on one step before halving.
pub const TURN_MAX: f64 = 0.5;

/// Step-size control for [`march_intersection_with`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchStepConfig {
    /// Initial step size (model units).
    pub h_init: f64,
    /// Maximum step size (model units).
    pub h_max: f64,
    /// Optional chordal sagitta + chart-linearity bound (model units).
    /// `None` uses the legacy fixed-cap stepping (`H_MAX = 0.5`).
    pub sag_tol: Option<f64>,
    /// Parametric `(u_span, v_span)` of the primary surface.
    pub left_uv_span: [f64; 2],
    /// Parametric `(u_span, v_span)` of the partner surface.
    pub right_uv_span: [f64; 2],
}

impl MarchStepConfig {
    /// Legacy fixed-step configuration (`H_INIT = 0.05`, `H_MAX = 0.5`, no sagitta cap).
    pub const fn legacy() -> Self {
        Self {
            h_init: H_INIT,
            h_max: H_MAX,
            sag_tol: None,
            left_uv_span: [1.0, 1.0],
            right_uv_span: [1.0, 1.0],
        }
    }

    /// OCCT-equivalent domain-relative cap (`0.05` of smaller face diagonal and
    /// `0.05` of each surface UV span) paired with a chordal sagitta bound
    /// (`DEFAULT_SAG_TOL = 0.01 mm`, override via `LOOK_MARCH_SAG_TOL`; disable
    /// via `LOOK_NO_ADAPTIVE_MARCH=1`).
    pub fn adaptive(
        left_diag: f64,
        right_diag: f64,
        left_uv_span: [f64; 2],
        right_uv_span: [f64; 2],
    ) -> Self {
        if crate::boolean::diag::on("LOOK_NO_ADAPTIVE_MARCH") {
            return Self::legacy();
        }
        static SAG_OVERRIDE: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
        let sag_tol = (*SAG_OVERRIDE.get_or_init(|| {
            std::env::var("LOOK_MARCH_SAG_TOL")
                .ok()
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0)
        }))
        .unwrap_or(DEFAULT_SAG_TOL);
        let pair_diag = if left_diag.is_finite() && right_diag.is_finite() {
            left_diag.min(right_diag)
        } else {
            0.0
        };
        let h_max = (MAX_UV_STEP * pair_diag).clamp(H_MAX, ADAPTIVE_H_MAX_CAP);
        Self {
            h_init: H_INIT,
            h_max,
            sag_tol: Some(sag_tol),
            left_uv_span: [
                left_uv_span[0].abs().max(1.0e-12),
                left_uv_span[1].abs().max(1.0e-12),
            ],
            right_uv_span: [
                right_uv_span[0].abs().max(1.0e-12),
                right_uv_span[1].abs().max(1.0e-12),
            ],
        }
    }
}
/// The `|n0 × n1|` bound below which the contact is tangential (`Singular`).
pub const SINGULAR_SIN: f64 = 1.0e-6;
/// The Newton trials of one corrector call.
pub const NEWTON_TRIALS: usize = 20;
/// The largest number of accepted steps of one march. With the step capped
/// at [`H_MAX`] this bounds a march's length at `MAX_STEPS * H_MAX`; 2000
/// (1 m) stopped real arcs on vehicle-scale bodies (the hypercar underfloor
/// prism's 4 m plane-plane lines), so the budget is 10 m of arc. A march
/// still ends on its trim domains, a met arc or a closed loop long before.
pub const MAX_STEPS: usize = 20_000;
/// The bisection count used to clip a step at a domain boundary.
const BOUNDARY_BISECTIONS: usize = 48;

/// Why one march stopped. Every end of a march is typed; a residual is never
/// silently dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum MarchStop {
    /// The march crossed the primary face's own trim boundary; the last point
    /// is clipped to the boundary by bisection on the step.
    LeftDomain,
    /// The march left the partner face's domain; the arc continues on the
    /// neighbouring pair (G-2's cross-pair chaining handles that).
    PartnerDomain,
    /// The march came within `tau_in` of another arc's point on this face.
    MetArc,
    /// The march returned to its own start point: a closed loop.
    ClosedLoop,
    /// `|n0 × n1|` fell below [`SINGULAR_SIN`]: tangential contact (G-5).
    Singular,
    /// Newton failed after the step had halved down to [`H_MIN`].
    StepFloor,
    /// The march reached [`MAX_STEPS`] without a stop condition.
    MaxSteps,
    /// The given start was farther than `tau_in` from the intersection; it is
    /// refused, never snapped.
    OffIntersection,
}

impl MarchStop {
    /// The stable machine slug.
    pub const fn label(self) -> &'static str {
        match self {
            MarchStop::LeftDomain => "left_domain",
            MarchStop::PartnerDomain => "partner_domain",
            MarchStop::MetArc => "met_arc",
            MarchStop::ClosedLoop => "closed_loop",
            MarchStop::Singular => "singular",
            MarchStop::StepFloor => "step_floor",
            MarchStop::MaxSteps => "max_steps",
            MarchStop::OffIntersection => "off_intersection",
        }
    }
}

/// One accepted marched point, with its parameter values on both surfaces and
/// its Newton residual in model units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchPoint {
    /// The parameter on the primary (first) surface.
    pub uv0: [f64; 2],
    /// The parameter on the partner (second) surface.
    pub uv1: [f64; 2],
    /// The Newton residual at the point (model units).
    pub residual: f64,
}

/// The outcome of one march. `eta` is the largest residual of any point and
/// `length` is the consumed model-space arc length.
#[derive(Clone, Debug, PartialEq)]
pub struct MarchOutcome {
    /// The accepted points, beginning with the corrected start.
    pub points: Vec<MarchPoint>,
    /// Why the march stopped.
    pub stop: MarchStop,
    /// The largest Newton residual over the marched points.
    pub eta: f64,
    /// The marched model-space length.
    pub length: f64,
    /// The number of accepted steps.
    pub steps: usize,
}

impl MarchOutcome {
    fn refused(stop: MarchStop, eta: f64) -> Self {
        Self {
            points: Vec::new(),
            stop,
            eta,
            length: 0.0,
            steps: 0,
        }
    }
}

/// The model-space distance between two points.
fn distance(left: Point3, right: Point3) -> f64 {
    let d = left - right;
    (d.x * d.x + d.y * d.y + d.z * d.z).sqrt()
}

/// Model-space distance from `point` to the closed segment `a -> b`.
fn point_segment_distance(point: Point3, a: Point3, b: Point3) -> f64 {
    let ab = b - a;
    let len2 = ab.x * ab.x + ab.y * ab.y + ab.z * ab.z;
    if !(len2 > 0.0) {
        return distance(point, a);
    }
    let ap = point - a;
    let t = ((ap.x * ab.x + ap.y * ab.y + ap.z * ab.z) / len2).clamp(0.0, 1.0);
    let foot = a + ab * t;
    distance(point, foot)
}

/// Wraps a parameter point through a periodic surface range.
fn wrap_periodic<S: ParametricSurface>(surface: &S, uv: [f64; 2]) -> [f64; 2] {
    let mut out = uv;
    if let Some(period) = surface.u_period() {
        if period.is_finite() && period > 0.0 {
            out[0] = out[0].rem_euclid(period);
        }
    }
    if let Some(period) = surface.v_period() {
        if period.is_finite() && period > 0.0 {
            out[1] = out[1].rem_euclid(period);
        }
    }
    out
}

/// Shortest periodic parameter displacement from `a` to `b`.
fn unwrap_delta<S: ParametricSurface>(surface: &S, a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let mut d = [b[0] - a[0], b[1] - a[1]];
    if let Some(period) = surface.u_period() {
        if period.is_finite() && period > 0.0 {
            d[0] -= (d[0] / period).round() * period;
        }
    }
    if let Some(period) = surface.v_period() {
        if period.is_finite() && period > 0.0 {
            d[1] -= (d[1] / period).round() * period;
        }
    }
    d
}

/// The relative size `|S_u × S_v| / (|S_u| |S_v|)` at or below which the
/// two derivatives are parallel: the parametrization, not the surface, is
/// singular there (a quad patch with three collinear corners, a pole).
pub const DEGENERATE_CHART_SIN: f64 = 1.0e-9;
/// The parameter step toward the patch interior at which the limit normal
/// of a degenerate chart point is taken, and a Newton hint is moved off it.
const DEGENERATE_CHART_NUDGE: f64 = 1.0e-6;

/// `uv` moved `DEGENERATE_CHART_NUDGE` toward the centre of the unit chart
/// in each coordinate when the derivatives of `surface` are parallel there;
/// `None` at a regular point.
pub(crate) fn degenerate_chart_nudge<S: ParametricSurface3D>(
    surface: &S,
    uv: [f64; 2],
) -> Option<[f64; 2]> {
    let (u, v) = (surface.uder(uv[0], uv[1]), surface.vder(uv[0], uv[1]));
    let scale = u.magnitude() * v.magnitude();
    if !(scale > 0.0) || !(u.cross(v).magnitude() <= DEGENERATE_CHART_SIN * scale) {
        return None;
    }
    let toward = |x: f64| {
        if x <= 0.5 {
            x + DEGENERATE_CHART_NUDGE
        } else {
            x - DEGENERATE_CHART_NUDGE
        }
    };
    Some([toward(uv[0]), toward(uv[1])])
}

/// The (unnormalized) surface normal `S_u × S_v`. At a degenerate chart
/// point (parallel derivatives) it is the limit normal from just inside the
/// patch, scaled to `|S_u| |S_v|`: airbox m000's duct cap face 0:400 has
/// three collinear corners, so at its rim vertex `S_u × S_v` is 1e-11
/// while the lip band meets it at a transverse corner (sine 0.28).
fn surface_normal<S: ParametricSurface3D>(surface: &S, uv: [f64; 2]) -> Vector3 {
    let raw = surface.uder(uv[0], uv[1]).cross(surface.vder(uv[0], uv[1]));
    let Some(inside) = degenerate_chart_nudge(surface, uv) else {
        return raw;
    };
    let limit = surface
        .uder(inside[0], inside[1])
        .cross(surface.vder(inside[0], inside[1]));
    let scale = surface.uder(uv[0], uv[1]).magnitude() * surface.vder(uv[0], uv[1]).magnitude();
    if !(limit.magnitude() > 0.0) || !limit.magnitude().is_finite() {
        return raw;
    }
    crate::boolean::witness::event("march", "degenerate_chart_normal"); // @witness(march.degenerate_chart_normal)
    limit.normalize() * scale
}

/// Debug print (LOOK_MARCH_FLOOR): why the corrector fails at a march point.
fn floor_report<S0, S1>(
    left: &S0,
    right: &S1,
    tag: &str,
    uv0: [f64; 2],
    uv1: [f64; 2],
    plane_point: Point3,
    plane_normal: Vector3,
) where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    if !crate::boolean::diag::on("LOOK_MARCH_FLOOR") {
        return;
    }
    // The two charts' corner images: a folded chart (a corner outside the
    // face's trim, Jacobian vanishing inside) shows here.
    let corners = |f: &dyn Fn(f64, f64) -> Point3| {
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| {
            let p = f(u, v);
            [p.x, p.y, p.z]
        })
    };
    eprintln!(
        "MARCHFLOOR corners left={:?} right={:?}",
        corners(&|u, v| left.subs(u, v)),
        corners(&|u, v| right.subs(u, v))
    );
    let (u0, v0) = (left.uder(uv0[0], uv0[1]), left.vder(uv0[0], uv0[1]));
    let (u1, v1) = (right.uder(uv1[0], uv1[1]), right.vder(uv1[0], uv1[1]));
    let (n0, n1) = (u0.cross(v0), u1.cross(v1));
    let sine = if n0.magnitude() > 0.0 && n1.magnitude() > 0.0 {
        n0.normalize().cross(n1.normalize()).magnitude()
    } else {
        f64::NAN
    };
    let function = move |Vector4 { x, y, z, w }| {
        let ders0 = left.ders(1, x, y);
        let (pt0, uder0, vder0) = (ders0[0][0], ders0[1][0], ders0[0][1]);
        let ders1 = right.ders(1, z, w);
        let (pt1, uder1, vder1) = (ders1[0][0], ders1[1][0], ders1[0][1]);
        CalcOutput {
            value: (pt0 - pt1).extend(plane_normal.dot((pt0 + pt1) / 2.0 - plane_point.to_vec())),
            derivation: Matrix4::from_cols(
                uder0.extend(plane_normal.dot(uder0) / 2.0),
                vder0.extend(plane_normal.dot(vder0) / 2.0),
                (-uder1).extend(plane_normal.dot(uder1) / 2.0),
                (-vder1).extend(plane_normal.dot(vder1) / 2.0),
            ),
        }
    };
    let mut hint = Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]);
    let mut trail = Vec::new();
    for _ in 0..6 {
        let CalcOutput { value, derivation } = function(hint);
        let Some(inv) = truck_base::cgmath64::SquareMatrix::invert(&derivation) else {
            trail.push(format!(
                "degenerate det={:e}",
                truck_base::cgmath64::SquareMatrix::determinant(&derivation)
            ));
            break;
        };
        let next = hint - inv * value;
        trail.push(format!(
            "|f|={:.3e} d={:.3e}",
            value.magnitude(),
            (next - hint).magnitude()
        ));
        hint = next;
    }
    eprintln!(
        "MARCHFLOOR {tag} p={:?} uv0={uv0:?} uv1={uv1:?} u0={u0:?} v0={v0:?} u1={u1:?} v1={v1:?} |n0|={:.3e} |n1|={:.3e} |u0|={:.3e} |v0|={:.3e} |u1|={:.3e} |v1|={:.3e} |n0xn1|={:.3e} sin={:.3e} newton=[{}]",
        left.subs(uv0[0], uv0[1]),
        n0.magnitude(),
        n1.magnitude(),
        u0.magnitude(),
        v0.magnitude(),
        u1.magnitude(),
        v1.magnitude(),
        n0.cross(n1).magnitude(),
        sine,
        trail.join("; ")
    );
}

/// The model-space residual at or below which a Newton iterate that never
/// meets the `near2` parameter test (every component moving under 1e-12) is
/// on the intersection to rounding: at a shallow crossing angle the
/// ill-conditioned step amplifies 1e-13 mm of evaluation noise into ~1e-11 of
/// parameter jitter, so the iteration sits on the curve without "converging".
pub const NEWTON_NOISE_RESIDUAL: f64 = 1.0e-9;

/// Re-runs the Newton iteration that `newton::solve` gave up on and returns
/// the iterate with the smallest residual when that residual is at the
/// rounding floor (`NEWTON_NOISE_RESIDUAL`); `None` otherwise (a genuinely
/// failed or degenerate solve stays failed).
fn noise_floor_iterate(
    function: impl Fn(Vector4) -> CalcOutput<Vector4, Matrix4>,
    mut hint: Vector4,
) -> Option<Vector4> {
    let mut best: Option<(f64, Vector4)> = None;
    for _ in 0..=NEWTON_TRIALS {
        let CalcOutput { value, derivation } = function(hint);
        let size = value.magnitude();
        if size.is_finite() && best.is_none_or(|(least, _)| size < least) {
            best = Some((size, hint));
        }
        let inverse = truck_base::cgmath64::SquareMatrix::invert(&derivation)?;
        let next = hint - inverse * value;
        if ![next.x, next.y, next.z, next.w]
            .iter()
            .all(|c| c.is_finite())
        {
            break;
        }
        hint = next;
    }
    let (least, iterate) = best?;
    let accepted = least <= NEWTON_NOISE_RESIDUAL;
    crate::boolean::witness::event_if("march", "newton_noise_floor", accepted); // @witness(march.newton_noise_floor)
    accepted.then_some(iterate)
}

/// One Newton correction of a predicted point onto the intersection. Returns
/// the solved parameters and the larger of the surface gap and the plane
/// constraint residual (both model units).
fn corrector<S0, S1>(
    left: &S0,
    right: &S1,
    hint: Vector4,
    plane_point: Point3,
    plane_normal: Vector3,
) -> Option<(Vector4, f64)>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let function = move |Vector4 { x, y, z, w }| {
        let ders0 = left.ders(1, x, y);
        let (pt0, uder0, vder0) = (ders0[0][0], ders0[1][0], ders0[0][1]);
        let ders1 = right.ders(1, z, w);
        let (pt1, uder1, vder1) = (ders1[0][0], ders1[1][0], ders1[0][1]);
        CalcOutput {
            value: (pt0 - pt1).extend(plane_normal.dot((pt0 + pt1) / 2.0 - plane_point.to_vec())),
            derivation: Matrix4::from_cols(
                uder0.extend(plane_normal.dot(uder0) / 2.0),
                vder0.extend(plane_normal.dot(vder0) / 2.0),
                (-uder1).extend(plane_normal.dot(uder1) / 2.0),
                (-vder1).extend(plane_normal.dot(vder1) / 2.0),
            ),
        }
    };
    // A hint on a degenerate chart point has a singular Jacobian (two
    // parallel columns); Newton starts from just inside the patch instead.
    let mut hint = hint;
    if let Some([u, v]) = degenerate_chart_nudge(left, [hint.x, hint.y]) {
        hint.x = u;
        hint.y = v;
    }
    if let Some([u, v]) = degenerate_chart_nudge(right, [hint.z, hint.w]) {
        hint.z = u;
        hint.w = v;
    }
    let solved = match newton::solve(function, hint, NEWTON_TRIALS) {
        Ok(solved) => solved,
        Err(_) => noise_floor_iterate(function, hint)?,
    };
    let Vector4 { x, y, z, w } = solved;
    let pt0 = left.subs(x, y);
    let pt1 = right.subs(z, w);
    let gap = distance(pt0, pt1);
    let midpoint = pt0 + (pt1 - pt0) * 0.5;
    let plane = plane_normal.dot(midpoint - plane_point).abs();
    Some((solved, gap.max(plane)))
}

/// Bisects one step against a domain predicate and returns the last point that
/// is still inside. The caller uses it to clip a boundary crossing.
#[allow(clippy::too_many_arguments)]
fn clip_step<S0, S1>(
    left: &S0,
    right: &S1,
    previous_uv: ([f64; 2], [f64; 2]),
    crossed_uv: ([f64; 2], [f64; 2]),
    previous_point: Point3,
    crossed_point: Point3,
    direction: Vector3,
    inside: &dyn Fn([f64; 2]) -> bool,
    clip_left: bool,
    tau_in: f64,
) -> Option<([f64; 2], [f64; 2], f64)>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let chord = crossed_point - previous_point;
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    let mut best: Option<(Vector4, f64)> = None;
    let lerp = |a: f64, b: f64, t: f64| a + t * (b - a);
    for _ in 0..BOUNDARY_BISECTIONS {
        let middle = 0.5 * (lo + hi);
        let predicted = previous_point + chord * middle;
        let hint = Vector4::new(
            lerp(previous_uv.0[0], crossed_uv.0[0], middle),
            lerp(previous_uv.0[1], crossed_uv.0[1], middle),
            lerp(previous_uv.1[0], crossed_uv.1[0], middle),
            lerp(previous_uv.1[1], crossed_uv.1[1], middle),
        );
        let Some((solution, residual)) = corrector(left, right, hint, predicted, direction) else {
            hi = middle;
            continue;
        };
        if !residual.is_finite() || residual > tau_in {
            hi = middle;
            continue;
        }
        let mut uv0 = wrap_periodic(left, [solution.x, solution.y]);
        let mut uv1 = wrap_periodic(right, [solution.z, solution.w]);
        let side = if clip_left { uv0 } else { uv1 };
        // While riding an edge the inside test flips on rounding noise; the
        // same snap the march uses keeps the bisection on the true side.
        let previous = if clip_left {
            previous_uv.0
        } else {
            previous_uv.1
        };
        let inside_now = inside(side)
            || match ride_edge(
                left,
                right,
                uv0,
                uv1,
                clip_left,
                &inside,
                tau_in,
                Some(previous),
            ) {
                Some(snapped) => {
                    if clip_left {
                        uv0 = snapped;
                    } else {
                        uv1 = snapped;
                    }
                    true
                }
                None => false,
            };
        if inside_now {
            lo = middle;
            best = Some((Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]), residual));
        } else {
            hi = middle;
        }
    }
    best.map(|(solution, residual)| {
        (
            wrap_periodic(left, [solution.x, solution.y]),
            wrap_periodic(right, [solution.z, solution.w]),
            residual,
        )
    })
}

/// The largest unit-square overshoot `ride_edge` snaps back.
const EDGE_RIDE_EPS: f64 = 1.0e-9;

/// The unit-square snap of an out-of-domain uv on one side (`on_left`), or
/// `None` when it is not a rounding-noise straddle of a boundary edge.
fn ride_edge<S0, S1>(
    left: &S0,
    right: &S1,
    uv0: [f64; 2],
    uv1: [f64; 2],
    on_left: bool,
    inside: &impl Fn([f64; 2]) -> bool,
    tau_in: f64,
    previous: Option<[f64; 2]>,
) -> Option<[f64; 2]>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let uv = if on_left { uv0 } else { uv1 };
    let clamped = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
    let overshoot = (clamped[0] - uv[0]).abs().max((clamped[1] - uv[1]).abs());
    // A point exactly on a square side (zero overshoot), which a trim
    // polygon's strict inside test rejects, is snapped only while riding:
    // the previous point lay on the same side. A curve that merely ends on
    // a face's border is an ordinary exit.
    let on_side = |point: [f64; 2], side: usize| match side {
        0 => point[0].abs() <= EDGE_RIDE_EPS,
        1 => (point[0] - 1.0).abs() <= EDGE_RIDE_EPS,
        2 => point[1].abs() <= EDGE_RIDE_EPS,
        _ => (point[1] - 1.0).abs() <= EDGE_RIDE_EPS,
    };
    let riding = previous
        .is_some_and(|previous| (0..4).any(|side| on_side(uv, side) && on_side(previous, side)));
    let admissible = if overshoot == 0.0 {
        riding
    } else {
        overshoot <= EDGE_RIDE_EPS
    };
    if !admissible {
        return None;
    }
    // A face's inside test may exclude its boundary itself, so the snap
    // steps a hair inward of the edge it straddled (never past the overshoot
    // bound).
    let inward = |value: f64, raw: f64, offset: f64| {
        if raw >= 1.0 {
            value - offset
        } else if raw <= 0.0 {
            value + offset
        } else {
            value
        }
    };
    let snapped = [0.0, 1.0e-15, 1.0e-13, 1.0e-11]
        .into_iter()
        .map(|offset| {
            [
                inward(clamped[0], uv[0], offset),
                inward(clamped[1], uv[1], offset),
            ]
        })
        .find(|candidate| inside(*candidate))?;
    let (a, b) = if on_left {
        (snapped, uv1)
    } else {
        (uv0, snapped)
    };
    let gap = distance(left.subs(a[0], a[1]), right.subs(b[0], b[1]));
    if !(gap <= tau_in) {
        return None;
    }
    crate::boolean::witness::event("march", "edge_ridden"); // @witness(march.edge_ridden)
    Some(snapped)
}

/// Walks the exact intersection of two surfaces from `start`, continuing the/// Walks the exact intersection of two surfaces from `start`, continuing the
/// arc in `direction` (a model-space vector pointing away from the arc's
/// interior).
///
/// `inside_left`/`inside_right` name each face's authored domain; `met_arc` is
/// consulted with the model point of every accepted step and returns true when
/// the point is within `tau_in` of another arc's point on the primary face.
/// The start is refused `OffIntersection` when its raw two-surface gap exceeds
/// `tau_in`; it is never snapped onto the intersection.
pub fn march_intersection<S0, S1>(
    left: &S0,
    right: &S1,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    inside_left: impl Fn([f64; 2]) -> bool,
    inside_right: impl Fn([f64; 2]) -> bool,
    met_arc: impl Fn(Point3) -> bool,
    tau_in: f64,
) -> MarchOutcome
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    march_intersection_with(
        left,
        right,
        start,
        direction,
        inside_left,
        inside_right,
        met_arc,
        tau_in,
        MarchStepConfig::legacy(),
    )
}

/// Walks the exact intersection of two surfaces with explicit step-size and
/// sagitta control ([`MarchStepConfig`]).
#[allow(clippy::too_many_arguments)]
pub fn march_intersection_with<S0, S1>(
    left: &S0,
    right: &S1,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    inside_left: impl Fn([f64; 2]) -> bool,
    inside_right: impl Fn([f64; 2]) -> bool,
    met_arc: impl Fn(Point3) -> bool,
    tau_in: f64,
    config: MarchStepConfig,
) -> MarchOutcome
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    crate::boolean::witness::event("m0", "general_ssi_marches"); // @witness(m0.general_ssi_marches)
    let start_uv0 = wrap_periodic(left, start.0);
    let start_uv1 = wrap_periodic(right, start.1);
    let start_point0 = left.subs(start_uv0[0], start_uv0[1]);
    let start_point1 = right.subs(start_uv1[0], start_uv1[1]);
    let finite = [
        start_point0.x,
        start_point0.y,
        start_point0.z,
        start_point1.x,
        start_point1.y,
        start_point1.z,
    ]
    .iter()
    .all(|coordinate| coordinate.is_finite());
    if !finite {
        return MarchOutcome::refused(MarchStop::OffIntersection, f64::INFINITY);
    }
    let raw = distance(start_point0, start_point1);
    if raw > tau_in {
        return MarchOutcome::refused(MarchStop::OffIntersection, raw);
    }
    let normal0 = surface_normal(left, start_uv0);
    let normal1 = surface_normal(right, start_uv1);
    let cross = normal0.cross(normal1);
    if !cross.magnitude().is_finite() || cross.magnitude() < SINGULAR_SIN {
        floor_report(
            left,
            right,
            "singular",
            start_uv0,
            start_uv1,
            start_point0,
            normal0,
        );
        return MarchOutcome::refused(MarchStop::Singular, raw);
    }
    let mut tangent = cross.normalize();
    if tangent.dot(direction) < 0.0 {
        tangent = -tangent;
    }
    let start_plane = start_point0 + (start_point1 - start_point0) * 0.5;
    let hint = Vector4::new(start_uv0[0], start_uv0[1], start_uv1[0], start_uv1[1]);
    let Some((solution, start_residual)) = corrector(left, right, hint, start_plane, tangent)
    else {
        floor_report(
            left,
            right,
            "start",
            start_uv0,
            start_uv1,
            start_plane,
            tangent,
        );
        return MarchOutcome::refused(MarchStop::StepFloor, raw);
    };
    if !start_residual.is_finite() || start_residual > tau_in {
        return MarchOutcome::refused(MarchStop::OffIntersection, start_residual);
    }
    let mut uv0 = wrap_periodic(left, [solution.x, solution.y]);
    let mut uv1 = wrap_periodic(right, [solution.z, solution.w]);
    let mut point = left.subs(uv0[0], uv0[1]);
    let start_model = point;
    let mut points = vec![MarchPoint {
        uv0,
        uv1,
        residual: start_residual,
    }];
    let mut eta = start_residual;
    let mut steps = 0usize;
    let mut length = 0.0_f64;
    let mut step = config.h_init;
    let h_max = config.h_max.max(H_MIN);
    let mut left_start_ball = false;
    let stop;

    loop {
        if steps >= MAX_STEPS {
            stop = MarchStop::MaxSteps;
            break;
        }
        if step < H_MIN {
            floor_report(
                left,
                right,
                "step",
                uv0,
                uv1,
                point + tangent * H_MIN,
                tangent,
            );
            stop = MarchStop::StepFloor;
            break;
        }
        let predicted = point + tangent * step;
        let hint = Vector4::new(uv0[0], uv0[1], uv1[0], uv1[1]);
        let Some((solution, residual)) = corrector(left, right, hint, predicted, tangent) else {
            step *= 0.5;
            continue;
        };
        if !residual.is_finite() || residual > tau_in {
            step *= 0.5;
            continue;
        }
        let mut next_uv0 = wrap_periodic(left, [solution.x, solution.y]);
        let mut next_uv1 = wrap_periodic(right, [solution.z, solution.w]);
        // A curve that runs along a face's boundary edge (the edge lies on
        // the other surface) straddles the edge by rounding noise; such a
        // step is not an exit. It is ridden: snapped onto the unit square
        // when the overshoot is at most EDGE_RIDE_EPS, the snapped point is
        // inside the face, and the two surfaces still meet within tau_in.
        // A transverse exit overshoots by a whole step and is unaffected.
        if !inside_left(next_uv0) {
            if let Some(snapped) = ride_edge(
                left,
                right,
                next_uv0,
                next_uv1,
                true,
                &inside_left,
                tau_in,
                Some(uv0),
            ) {
                next_uv0 = snapped;
            }
        }
        if !inside_right(next_uv1) {
            if let Some(snapped) = ride_edge(
                left,
                right,
                next_uv0,
                next_uv1,
                false,
                &inside_right,
                tau_in,
                Some(uv1),
            ) {
                next_uv1 = snapped;
            }
        }
        let next_point = left.subs(next_uv0[0], next_uv0[1]);
        let next_normal = surface_normal(left, next_uv0).cross(surface_normal(right, next_uv1));
        if !next_normal.magnitude().is_finite() || next_normal.magnitude() < SINGULAR_SIN {
            if config.sag_tol.is_some() && step > H_MAX {
                step = (step * 0.5).max(H_MAX);
                continue;
            }
            steps += 1;
            length += distance(point, next_point);
            eta = eta.max(residual);
            points.push(MarchPoint {
                uv0: next_uv0,
                uv1: next_uv1,
                residual,
            });
            stop = MarchStop::Singular;
            break;
        }
        let mut next_tangent = next_normal.normalize();
        if next_tangent.dot(tangent) < 0.0 {
            next_tangent = -next_tangent;
        }
        let turn = next_tangent.dot(tangent).clamp(-1.0, 1.0).acos();
        if turn > TURN_MAX && step > H_MIN {
            step *= 0.5;
            continue;
        }
        let step_len = distance(point, next_point);
        let mut measured_sag: Option<f64> = None;
        if let Some(sag_tol) = config.sag_tol {
            let d0 = unwrap_delta(left, uv0, next_uv0);
            let d1 = unwrap_delta(right, uv1, next_uv1);
            if step > H_MAX {
                let uv_too_big = d0[0].abs() > MAX_UV_STEP * config.left_uv_span[0]
                    || d0[1].abs() > MAX_UV_STEP * config.left_uv_span[1]
                    || d1[0].abs() > MAX_UV_STEP * config.right_uv_span[0]
                    || d1[1].abs() > MAX_UV_STEP * config.right_uv_span[1];
                if uv_too_big {
                    step = (step * 0.5).max(H_MAX);
                    continue;
                }
            }
            const SAG_STEP_FLOOR: f64 = 1.0e-3;
            if steps >= 2 && step > SAG_STEP_FLOOR {
                let sag_arc = 0.5 * step_len * (0.25 * turn).tan();
                let mid_uv0 = [uv0[0] + 0.5 * d0[0], uv0[1] + 0.5 * d0[1]];
                let mid_uv1 = [uv1[0] + 0.5 * d1[0], uv1[1] + 0.5 * d1[1]];
                let perp0 =
                    point_segment_distance(left.subs(mid_uv0[0], mid_uv0[1]), point, next_point);
                let perp1 =
                    point_segment_distance(right.subs(mid_uv1[0], mid_uv1[1]), point, next_point);
                let sag = sag_arc.max(perp0).max(perp1);
                if !sag.is_finite() || sag > sag_tol {
                    step = (step * 0.5).max(SAG_STEP_FLOOR);
                    continue;
                }
                measured_sag = Some(sag);
            }
        }
        let left_out = !inside_left(next_uv0);
        let right_out = !inside_right(next_uv1);
        if config.sag_tol.is_some() && step > H_MAX && (left_out || right_out) {
            step = (step * 0.5).max(H_MAX);
            continue;
        }
        let dist_start = distance(next_point, start_model);
        if left_start_ball
            && step > H_MAX
            && dist_start > tau_in
            && point_segment_distance(start_model, point, next_point) <= tau_in
        {
            step = (step * 0.5).max(H_MAX);
            continue;
        }
        steps += 1;
        length += step_len;
        eta = eta.max(residual);
        points.push(MarchPoint {
            uv0: next_uv0,
            uv1: next_uv1,
            residual,
        });
        // A step that leaves both domains stops at the exit it reaches
        // first: clipping only the left exit leaves the partner side outside
        // its face (drivetrain m029: the (23, 30) march clipped on face 23's
        // edge with face 30 at u = -0.0117, past the 29|30 border it had
        // crossed first, and its end was later renamed to a seed 0.07 mm
        // away on face 29).
        let partner_first =
            left_out && right_out && !crate::boolean::diag::on("LOOK_MARCH_LEFT_EXIT_FIRST") && {
                let left_clip = clip_step(
                    left,
                    right,
                    (uv0, uv1),
                    (next_uv0, next_uv1),
                    point,
                    next_point,
                    tangent,
                    &inside_left,
                    true,
                    tau_in,
                );
                let right_clip = clip_step(
                    left,
                    right,
                    (uv0, uv1),
                    (next_uv0, next_uv1),
                    point,
                    next_point,
                    tangent,
                    &inside_right,
                    false,
                    tau_in,
                );
                match (left_clip, right_clip) {
                    (Some(l), Some(r)) => {
                        distance(point, right.subs(r.1[0], r.1[1]))
                            < distance(point, left.subs(l.0[0], l.0[1]))
                    }
                    (None, Some(_)) => true,
                    _ => false,
                }
            };
        if partner_first {
            crate::boolean::witness::event("march", "partner_exit_first"); // @witness(march.partner_exit_first)
        }
        if left_out && !partner_first {
            if let Some((clipped0, clipped1, clipped_residual)) = clip_step(
                left,
                right,
                (uv0, uv1),
                (next_uv0, next_uv1),
                point,
                next_point,
                tangent,
                &inside_left,
                true,
                tau_in,
            ) {
                if let Some(last) = points.last_mut() {
                    last.uv0 = clipped0;
                    last.uv1 = clipped1;
                    last.residual = clipped_residual;
                    eta = eta.max(clipped_residual);
                }
            }
            stop = MarchStop::LeftDomain;
            break;
        }
        if right_out {
            if crate::boolean::diag::on("LOOK_MARCH_EXIT") {
                let gap = distance(
                    left.subs(next_uv0[0], next_uv0[1]),
                    right.subs(next_uv1[0], next_uv1[1]),
                );
                eprintln!("MARCH exit partner prev_uv1={uv1:?} next_uv1={next_uv1:?} step={step:e} residual={residual:e} gap={gap:e}");
            }
            if let Some((clipped0, clipped1, clipped_residual)) = clip_step(
                left,
                right,
                (uv0, uv1),
                (next_uv0, next_uv1),
                point,
                next_point,
                tangent,
                &inside_right,
                false,
                tau_in,
            ) {
                if let Some(last) = points.last_mut() {
                    last.uv0 = clipped0;
                    last.uv1 = clipped1;
                    last.residual = clipped_residual;
                    eta = eta.max(clipped_residual);
                }
            }
            stop = MarchStop::PartnerDomain;
            break;
        }
        if met_arc(next_point) {
            stop = MarchStop::MetArc;
            break;
        }
        if (steps > 1 && dist_start <= tau_in)
            || (left_start_ball && point_segment_distance(start_model, point, next_point) <= tau_in)
        {
            stop = MarchStop::ClosedLoop;
            break;
        }
        if dist_start > 2.0 * tau_in {
            left_start_ball = true;
        }
        uv0 = next_uv0;
        uv1 = next_uv1;
        point = next_point;
        tangent = next_tangent;
        step = match (config.sag_tol, measured_sag) {
            (Some(sag_tol), Some(sag)) if sag <= 0.25 * sag_tol => (step * 1.8).min(h_max),
            (Some(sag_tol), Some(sag)) if sag <= 0.5 * sag_tol => (step * 1.25).min(h_max),
            (Some(_), Some(_)) => step.min(h_max),
            (Some(_), None) => (step * 1.5).min(H_MAX),
            (None, _) => (step * 1.5).min(h_max),
        };
    }

    MarchOutcome {
        points,
        stop,
        eta,
        length,
        steps,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI};
    use truck_geometry::prelude::{
        BSplineSurface, Cylinder, KnotVec, NurbsSurface, Plane, SearchNearestParameter, Sphere,
    };

    /// A bilinear quad whose corners (0,0), (1,0), (1,1) are collinear
    /// (airbox m000's cap face 0:400 at its rim vertex): at (1,0) the
    /// derivatives are parallel, while the patch is the plane z = 0.
    fn collinear_corner_quad() -> BSplineSurface<Point3> {
        BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 2.0, 0.0)],
                vec![Point3::new(1.0, 0.0, 0.0), Point3::new(2.0, 0.0, 0.0)],
            ],
        )
    }

    #[test]
    fn a_degenerate_chart_corner_takes_the_limit_normal() {
        let quad = collinear_corner_quad();
        let raw = quad.uder(1.0, 0.0).cross(quad.vder(1.0, 0.0));
        assert!(raw.magnitude() < 1.0e-12);
        let normal = surface_normal(&quad, [1.0, 0.0]);
        let scale = quad.uder(1.0, 0.0).magnitude() * quad.vder(1.0, 0.0).magnitude();
        assert!((normal.magnitude() - scale).abs() < 1.0e-9 * scale);
        assert!(normal.normalize().z.abs() > 1.0 - 1.0e-9);
        // A regular point keeps the raw normal bit for bit.
        let inner = [0.25, 0.5];
        assert_eq!(
            surface_normal(&quad, inner),
            quad.uder(0.25, 0.5).cross(quad.vder(0.25, 0.5))
        );
    }

    #[test]
    fn a_march_starts_at_a_degenerate_chart_corner() {
        // The plane x = 1 meets the quad along u = 1 / (1 + v), from the
        // degenerate corner (1,0) -> (1,0,0) to (0.5,1) -> (1,1,0): a
        // transverse crossing that starts exactly where S_u x S_v = 0.
        let quad = collinear_corner_quad();
        // plane uv (s, t) -> (1, t, -1 + 2 s); (1,0,0) is (0.5, 0).
        let plane = Plane::new(
            Point3::new(1.0, 0.0, -1.0),
            Point3::new(1.0, 0.0, 1.0),
            Point3::new(1.0, 1.0, -1.0),
        );
        let plane_uv = (0.5, 0.0);
        let outcome = march_intersection(
            &quad,
            &plane,
            ([1.0, 0.0], [plane_uv.0, plane_uv.1]),
            Vector3::new(0.0, 1.0, 0.0),
            unit_domain,
            |_| true,
            |_| false,
            1.0e-6,
        );
        assert_ne!(outcome.stop, MarchStop::Singular);
        assert!(outcome.points.len() > 1);
    }

    #[test]
    fn a_newton_jittering_at_the_rounding_floor_is_accepted() {
        // The iterate alternates by 1e-11 in every parameter (never meeting
        // near2) while the residual stays at 1e-12: on the curve to rounding.
        let flip = std::cell::Cell::new(false);
        let jitter = |_: Vector4| {
            flip.set(!flip.get());
            let sign = if flip.get() { 1.0 } else { -1.0 };
            CalcOutput {
                value: Vector4::new(1.0e-12, 1.0e-12, 1.0e-12, 1.0e-12) * sign,
                derivation: Matrix4::from_scale(0.1),
            }
        };
        let hint = Vector4::new(0.5, 0.5, 0.5, 0.5);
        assert!(newton::solve(jitter, hint, NEWTON_TRIALS).is_err());
        let accepted = noise_floor_iterate(jitter, hint).expect("on the curve");
        assert!((accepted - hint).magnitude() < 1.0e-9);
    }

    #[test]
    fn a_newton_stuck_off_the_curve_stays_failed() {
        let flip = std::cell::Cell::new(false);
        let stuck = |_: Vector4| {
            flip.set(!flip.get());
            let sign = if flip.get() { 1.0 } else { -1.0 };
            CalcOutput {
                value: Vector4::new(1.0e-3, 0.0, 0.0, 0.0) * sign,
                derivation: Matrix4::from_scale(0.1),
            }
        };
        assert_eq!(
            noise_floor_iterate(stuck, Vector4::new(0.5, 0.5, 0.5, 0.5)),
            None
        );
    }

    fn unit_domain(uv: [f64; 2]) -> bool {
        (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1])
    }

    fn homogeneous(point: Point3, weight: f64) -> Vector4 {
        Vector4::new(point.x * weight, point.y * weight, point.z * weight, weight)
    }

    /// A rational full-circle cylinder around the `y` axis: cross-section
    /// centred at `(center_x, ·)` in the `x`–`z` plane, height linearly mapped
    /// from `y0` to `y1`.
    fn cylinder_along_y(center_x: f64, radius: f64, y0: f64, y1: f64) -> NurbsSurface<Vector4> {
        let weights = [
            1.0,
            FRAC_1_SQRT_2,
            1.0,
            FRAC_1_SQRT_2,
            1.0,
            FRAC_1_SQRT_2,
            1.0,
            FRAC_1_SQRT_2,
            1.0,
        ];
        let mut rows = Vec::with_capacity(2);
        for y in [y0, y1] {
            let row: Vec<(Point3, f64)> = weights
                .iter()
                .enumerate()
                .map(|(index, weight)| {
                    let theta = index as f64 * PI / 4.0;
                    (
                        Point3::new(center_x + radius * theta.cos(), y, radius * theta.sin()),
                        *weight,
                    )
                })
                .collect();
            rows.push(row);
        }
        let control: Vec<Vec<Vector4>> = (0..9)
            .map(|index| {
                let (p0, w0) = rows[0][index];
                let (p1, w1) = rows[1][index];
                vec![homogeneous(p0, w0), homogeneous(p1, w1)]
            })
            .collect();
        let knots_u = KnotVec::from(vec![
            0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0,
        ]);
        let knots_v = KnotVec::from(vec![0.0, 0.0, 1.0, 1.0]);
        NurbsSurface::new(BSplineSurface::new((knots_u, knots_v), control))
    }

    fn assert_on_both<S0, S1>(left: &S0, right: &S1, outcome: &MarchOutcome)
    where
        S0: ParametricSurface3D,
        S1: ParametricSurface3D,
    {
        assert!(!outcome.points.is_empty(), "the march produced points");
        for point in &outcome.points {
            let p0 = left.subs(point.uv0[0], point.uv0[1]);
            let p1 = right.subs(point.uv1[0], point.uv1[1]);
            assert!(distance(p0, p1) <= 1.0e-9, "point is on both surfaces");
            assert!(point.residual <= 1.0e-9, "residual is below 1e-9");
        }
    }

    #[test]
    fn plane_cylinder_reaches_both_domain_boundaries() {
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        );
        let cylinder = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 0.5)
            .expect("the cylinder admits")
            .value;
        let start = ([0.5, 0.5], [FRAC_PI_2, 0.5]);
        let cylinder_domain = |uv: [f64; 2]| (0.0..2.0 * PI).contains(&uv[0]);
        let up = march_intersection(
            &plane,
            &cylinder,
            start,
            Vector3::new(0.0, 0.0, 1.0),
            unit_domain,
            cylinder_domain,
            |_| false,
            0.1,
        );
        assert_eq!(up.stop, MarchStop::LeftDomain);
        assert_on_both(&plane, &cylinder, &up);
        assert!(
            up.points.last().unwrap().uv0[1] > 1.0 - 1.0e-9,
            "the upward march reaches the plane boundary"
        );
        let down = march_intersection(
            &plane,
            &cylinder,
            start,
            Vector3::new(0.0, 0.0, -1.0),
            unit_domain,
            cylinder_domain,
            |_| false,
            0.1,
        );
        assert_eq!(down.stop, MarchStop::LeftDomain);
        assert_on_both(&plane, &cylinder, &down);
        assert!(
            down.points.last().unwrap().uv0[1] < 1.0e-9,
            "the downward march reaches the other plane boundary"
        );
        // Positive control: the truncated mesh arc only seeded the middle; the
        // two marches recover the full curve from v = 0 to v = 1.
        assert!(up.length > 0.4 && down.length > 0.4);
    }

    #[test]
    fn truncated_cylinder_cylinder_arc_is_recovered_to_the_boundary() {
        let radius = 0.5_f64;
        let offset = 0.2_f64;
        let first = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .expect("the first cylinder admits")
            .value;
        let second = cylinder_along_y(offset, radius, -0.3, 0.3);
        let x = 0.45_f64;
        let y = (radius * radius - x * x).sqrt();
        let z = (radius * radius - (x - offset) * (x - offset)).sqrt();
        let uv_first = [y.atan2(x), z];
        let model = first.subs(uv_first[0], uv_first[1]);
        let uv_second = {
            let (u, v) = second
                .search_nearest_parameter(model, None, 50)
                .expect("the start projects onto the second cylinder");
            [u, v]
        };
        let near_x = x - 1.0e-3;
        let near_y = (radius * radius - near_x * near_x).sqrt();
        let near_z = (radius * radius - (near_x - offset) * (near_x - offset)).sqrt();
        let near_model = first.subs(near_y.atan2(near_x), near_z);
        let direction = near_model - model;
        let first_domain = |uv: [f64; 2]| (0.0..2.0 * PI).contains(&uv[0]);
        let outcome = march_intersection(
            &second,
            &first,
            (uv_second, uv_first),
            direction,
            unit_domain,
            first_domain,
            |_| false,
            0.1,
        );
        assert_eq!(outcome.stop, MarchStop::LeftDomain);
        assert_on_both(&second, &first, &outcome);
        assert!(
            outcome.points.last().unwrap().uv0[1] > 1.0 - 1.0e-9,
            "the march reaches the second cylinder's height boundary"
        );
    }

    #[test]
    fn a_start_off_the_intersection_is_refused_not_snapped() {
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
            Point3::new(0.0, 0.0, 1.0),
        );
        let cylinder = Cylinder::new(Point3::new(0.0, 0.0, 0.0), 0.5)
            .expect("the cylinder admits")
            .value;
        let outcome = march_intersection(
            &plane,
            &cylinder,
            ([0.5, 0.5], [0.0, 0.0]),
            Vector3::new(0.0, 0.0, 1.0),
            unit_domain,
            |_| true,
            |_| false,
            0.1,
        );
        assert_eq!(outcome.stop, MarchStop::OffIntersection);
        assert!(outcome.points.is_empty(), "no point is fabricated");
        assert!(outcome.eta > 0.1);
    }

    #[test]
    fn a_tangent_sphere_on_a_plane_stops_singular() {
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.0),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(0.0, 1.0, 0.0),
        );
        let sphere = Sphere::new(Point3::new(0.5, 0.5, 0.5), 0.5);
        let outcome = march_intersection(
            &plane,
            &sphere,
            ([0.5, 0.5], [PI, 0.0]),
            Vector3::new(1.0, 0.0, 0.0),
            unit_domain,
            unit_domain,
            |_| false,
            0.1,
        );
        assert_eq!(outcome.stop, MarchStop::Singular);
        assert!(outcome.points.is_empty(), "no arc is fabricated");
    }

    #[test]
    fn adaptive_march_reduces_steps_on_large_panel_while_honoring_sagitta() {
        let radius = 500.0_f64;
        let cyl = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .expect("the large cylinder admits")
            .value;
        // Horizontal cut plane z = 0 over [-600, 600]^2 intersecting the cylinder
        // along a 500 mm-radius circular arc over a 90-degree quarter (length ~785 mm).
        let plane = Plane::new(
            Point3::new(-600.0, -600.0, 0.0),
            Point3::new(600.0, -600.0, 0.0),
            Point3::new(-600.0, 600.0, 0.0),
        );
        let cyl_domain =
            |uv: [f64; 2]| (0.0..=FRAC_PI_2).contains(&uv[0]) && (-100.0..=100.0).contains(&uv[1]);
        let start_uv0 = [0.0, 0.0];
        let start_uv1 = [1100.0 / 1200.0, 600.0 / 1200.0];
        let dir = Vector3::new(0.0, 1.0, 0.0);

        let legacy = march_intersection_with(
            &cyl,
            &plane,
            (start_uv0, start_uv1),
            dir,
            cyl_domain,
            unit_domain,
            |_| false,
            0.1,
            MarchStepConfig::legacy(),
        );
        let sag_tol = 1.0e-2;
        let adaptive = march_intersection_with(
            &cyl,
            &plane,
            (start_uv0, start_uv1),
            dir,
            cyl_domain,
            unit_domain,
            |_| false,
            0.1,
            MarchStepConfig {
                h_init: H_INIT,
                h_max: 50.0,
                sag_tol: Some(sag_tol),
                left_uv_span: [FRAC_PI_2, 200.0],
                right_uv_span: [1.0, 1.0],
            },
        );
        assert_eq!(legacy.stop, MarchStop::LeftDomain);
        assert_eq!(adaptive.stop, MarchStop::LeftDomain);
        assert_on_both(&cyl, &plane, &adaptive);
        assert!(
            adaptive.points.len() * 8 < legacy.points.len(),
            "expected >8x fewer points: adaptive={} vs legacy={}",
            adaptive.points.len(),
            legacy.points.len()
        );
        for pair in adaptive.points.windows(2) {
            let p0 = cyl.subs(pair[0].uv0[0], pair[0].uv0[1]);
            let p1 = cyl.subs(pair[1].uv0[0], pair[1].uv0[1]);
            let mid_uv0 = [
                0.5 * (pair[0].uv0[0] + pair[1].uv0[0]),
                0.5 * (pair[0].uv0[1] + pair[1].uv0[1]),
            ];
            let sag = point_segment_distance(cyl.subs(mid_uv0[0], mid_uv0[1]), p0, p1);
            assert!(
                sag <= sag_tol * 1.01,
                "segment sagitta {sag:.3e} exceeded {sag_tol:.3e}"
            );
        }
    }

    #[test]
    fn adaptive_march_closes_loop_when_step_exceeds_tau_in() {
        let radius = 200.0_f64;
        let cyl = Cylinder::new(Point3::new(0.0, 0.0, 0.0), radius)
            .expect("the cylinder admits")
            .value;
        let plane = Plane::new(
            Point3::new(-300.0, -300.0, 0.0),
            Point3::new(300.0, -300.0, 0.0),
            Point3::new(-300.0, 300.0, 0.0),
        );
        let outcome = march_intersection_with(
            &cyl,
            &plane,
            ([0.0, 0.0], [500.0 / 600.0, 300.0 / 600.0]),
            Vector3::new(0.0, 1.0, 0.0),
            |_| true,
            unit_domain,
            |_| false,
            0.1,
            MarchStepConfig {
                h_init: H_INIT,
                h_max: 50.0,
                sag_tol: Some(1.0e-2),
                left_uv_span: [2.0 * PI, 100.0],
                right_uv_span: [1.0, 1.0],
            },
        );
        assert_eq!(outcome.stop, MarchStop::ClosedLoop);
        assert_on_both(&cyl, &plane, &outcome);
        assert!(outcome.length > 2.0 * PI * radius * 0.95);
    }
}
