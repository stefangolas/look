#![deny(clippy::unwrap_used)]

//! G-2D: the cut from its complete start set (V2 §6, §9).
//!
//! For one face pair `(A, B)` the exact intersection
//! `Z_AB = {(u,v,s,t) : S_A(u,v) = S_B(s,t)}` is a smooth 1-manifold where the
//! tangent planes differ. Its components are arcs with both ends on
//! `∂(D_A × D_B)` or closed loops interior to both domains. This module builds
//! the boundary part of that start set as **edge–face points**: a trim edge of
//! one face against the other exact surface, a 3×3 Newton solve. Boundary
//! seeds are complete when [`loop_free`] holds (Theorem 9.1); otherwise
//! [`interior_seeds`] samples the interior.
//!
//! Seeds are glued by identity — `(leaf, undirected edge, other face, root
//! index along the edge)` — never by model-space proximity. An edge is shared
//! by exactly two authored faces, so an edge–face point is a boundary point of
//! both pairs `(A, B)` and `(A', B)`, and the two traced arcs meet there on
//! the other operand's face. The production path routes through
//! [`trace_operands`]; every end is either another seed or a typed
//! `UnmatchedExit`, never a fabricated join.
//!
//! Everything here is `FloatDecided` with a recorded residual. The sampled
//! loop-free test is not a certificate.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use truck_base::cgmath64::{InnerSpace, Matrix3, Point3, Vector3};
use truck_base::newton::{self, CalcOutput};
use truck_geometry::prelude::{ParametricSurface, ParametricSurface3D, SearchNearestParameter, D2};

use super::fast_surface::{SharedSurface, UvDomain};
use super::float_cover::{face_surface, face_trim, FaceTrim};
#[cfg(test)]
use super::float_march::{march_intersection, MarchStart};
use super::float_march::{
    march_intersection_with, MarchOutcome, MarchPoint, MarchStepConfig, MarchStop,
};

fn surf_ders1<S: ParametricSurface<Vector = Vector3>>(
    surface: &S,
    u: f64,
    v: f64,
) -> (Vector3, Vector3, Vector3) {
    let ders = surface.ders(1, u, v);
    let mut rows = ders.slice_iter();
    let r0 = rows.next().unwrap_or(&[]);
    let r1 = rows.next().unwrap_or(&[]);
    let p = r0.first().copied().unwrap_or(Vector3::new(0.0, 0.0, 0.0));
    let dv = r0.get(1).copied().unwrap_or(Vector3::new(0.0, 0.0, 0.0));
    let du = r1.first().copied().unwrap_or(Vector3::new(0.0, 0.0, 0.0));
    (p, du, dv)
}

fn surf_ders2_only<S: ParametricSurface<Vector = Vector3>>(
    surface: &S,
    u: f64,
    v: f64,
) -> (Vector3, Vector3, Vector3) {
    let ders = surface.ders(2, u, v);
    let mut rows = ders.slice_iter();
    let r0 = rows.next().unwrap_or(&[]);
    let r1 = rows.next().unwrap_or(&[]);
    let r2 = rows.next().unwrap_or(&[]);
    let dvv = r0.get(2).copied().unwrap_or(Vector3::new(0.0, 0.0, 0.0));
    let duv = r1.get(1).copied().unwrap_or(Vector3::new(0.0, 0.0, 0.0));
    let duu = r2.first().copied().unwrap_or(Vector3::new(0.0, 0.0, 0.0));
    (duu, duv, dvv)
}

fn march_step_config(left: &SharedSurface, right: &SharedSurface) -> MarchStepConfig {
    let diag = |b: [[f64; 3]; 2]| {
        let dx = b[1][0] - b[0][0];
        let dy = b[1][1] - b[0][1];
        let dz = b[1][2] - b[0][2];
        (dx * dx + dy * dy + dz * dz).sqrt()
    };
    let ld = left.domain();
    let rd = right.domain();
    MarchStepConfig::adaptive(
        diag(left.bbox()),
        diag(right.bbox()),
        [ld.u[1] - ld.u[0], ld.v[1] - ld.v[0]],
        [rd.u[1] - rd.u[0], rd.v[1] - rd.v[0]],
    )
}

/// M3 scalar SSI fast path for curved-vs-affine-planar pairs (Theorem 4.3),
/// falling back cleanly to general 4-D `march_intersection_with` on any
/// singular/ambiguous exit.
fn march_pair_with_scalar(
    left: &SharedSurface,
    right: &SharedSurface,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    inside_left: impl Fn([f64; 2]) -> bool,
    inside_right: impl Fn([f64; 2]) -> bool,
    step: (f64, MarchStepConfig),
) -> MarchOutcome {
    let (tau_in, march_cfg) = step;
    let min_len = march_cfg.h_min();
    let left_planar = affine_planar(left);
    let right_planar = affine_planar(right);
    if right_planar && !left_planar {
        if let Some((origin, normal, _)) = surface_plane(right) {
            let imp = super::scalar_ssi::ImplicitSurface::Plane { origin, normal };
            let out = super::scalar_ssi::march_scalar_ssi(
                left,
                &imp,
                (start.0, start.1),
                direction,
                (&inside_left, &inside_right, |p| right.project_planar(p)),
                (tau_in, march_cfg),
            );
            if out.points.len() >= 2
                && out.length > min_len
                && matches!(
                    out.stop,
                    MarchStop::ClosedLoop | MarchStop::LeftDomain | MarchStop::PartnerDomain
                )
            {
                return out;
            }
        }
    } else if left_planar && !right_planar {
        if let Some((origin, normal, _)) = surface_plane(left) {
            let imp = super::scalar_ssi::ImplicitSurface::Plane { origin, normal };
            let swapped_cfg = MarchStepConfig {
                left_uv_span: march_cfg.right_uv_span,
                right_uv_span: march_cfg.left_uv_span,
                ..march_cfg
            };
            let out = super::scalar_ssi::march_scalar_ssi(
                right,
                &imp,
                (start.1, start.0),
                direction,
                (&inside_right, &inside_left, |p| left.project_planar(p)),
                (tau_in, swapped_cfg),
            );
            if out.points.len() >= 2
                && out.length > min_len
                && matches!(
                    out.stop,
                    MarchStop::ClosedLoop | MarchStop::LeftDomain | MarchStop::PartnerDomain
                )
            {
                let stop = match out.stop {
                    MarchStop::LeftDomain => MarchStop::PartnerDomain,
                    MarchStop::PartnerDomain => MarchStop::LeftDomain,
                    other => other,
                };
                let points = out
                    .points
                    .into_iter()
                    .map(|pt| MarchPoint {
                        uv0: pt.uv1,
                        uv1: pt.uv0,
                        residual: pt.residual,
                    })
                    .collect();
                return MarchOutcome {
                    points,
                    stop,
                    eta: out.eta,
                    length: out.length,
                    steps: out.steps,
                };
            }
        }
    }
    march_intersection_with(
        left,
        right,
        start,
        direction,
        (inside_left, inside_right, |_| false),
        (tau_in, march_cfg),
    )
}
use super::nary::{FacePairContact, FaceRef, LeafSolid};

/// The number of parameter samples used to bracket an edge–face root.
pub const EDGE_SAMPLES: usize = 33;

/// The normal grid per axis used by [`loop_free`].
pub const LOOP_FREE_GRID: usize = 5;
/// The parameter samples per axis used by [`interior_seeds`].
pub const INTERIOR_SAMPLES: usize = 12;
/// The pieces a sample interval is cut into when both its ends lie within a
/// chord of the other surface (two crossings may hide between them).
pub const SUBSAMPLES: usize = 8;
/// The small parameter step used to pick the tracing direction at a seed.
const DIRECTION_EPS: f64 = 1.0e-4;
/// The root dedup parameter ceiling when checking whether two ultra-close
/// tangent solves lie along the same surface touch (`exact_at` is primary).
const ROOT_TAU_TOL: f64 = 1.0e-7;
/// The Newton trials of one root solve.
const ROOT_NEWTON_TRIALS: usize = 24;

/// A face key: `(leaf index, face index)`.
pub type FaceKey = (usize, u32);

/// Identity of one edge–face point. The undirected edge is named by its two
/// vertex indices (`lo < hi`) and the other face by its owning leaf/face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeedId {
    /// The leaf owning the trim edge.
    pub edge_leaf: usize,
    /// The lower vertex index of the undirected edge.
    pub edge_lo: usize,
    /// The higher vertex index of the undirected edge.
    pub edge_hi: usize,
    /// The leaf of the other face.
    pub other_leaf: usize,
    /// The face index of the other face.
    pub other_face: u32,
    /// The root index along the edge, after deduplication in `tau`.
    pub root: usize,
}

/// The machine key identifying a [`SeedId`].
pub type SeedIdKey = (usize, usize, usize, usize, u32, usize);

impl SeedId {
    /// The stable machine key of this seed.
    pub fn key(&self) -> SeedIdKey {
        (
            self.edge_leaf,
            self.edge_lo,
            self.edge_hi,
            self.other_leaf,
            self.other_face,
            self.root,
        )
    }
}

/// One boundary seed: an edge–face point.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeFaceSeed {
    /// The identity.
    pub id: SeedId,
    /// The parameter along the canonical edge direction.
    pub tau: f64,
    /// The canonical model point.
    pub model: [f64; 3],
    /// The parameter of this point on each face incident to the edge.
    pub uv_incident: Vec<(FaceKey, [f64; 2])>,
    /// The parameter of this point on the other face.
    pub uv_other: [f64; 2],
    /// The largest model gap between the canonical side and the other side.
    pub edge_side_gap: f64,
    /// Whether an incident-face pair is absent from the broadphase.
    pub broadphase_miss: bool,
    /// Whether the other face is a crossed face.
    pub other_crossed: bool,
}

impl EdgeFaceSeed {
    /// The parameter on `face`, when this seed names that face.
    pub fn uv_on(&self, face: FaceKey) -> Option<[f64; 2]> {
        if let Some((_, uv)) = self.uv_incident.iter().find(|(key, _)| *key == face) {
            return Some(*uv);
        }
        if face == (self.id.other_leaf, self.id.other_face) {
            return Some(self.uv_other);
        }
        None
    }
}

/// Identifier of a single-authority virtual computational seam event
/// (M3 `SeamEventLedger`, `docs/MULTI_SPAN_SPLINE_CARRIERS_BUILD_SPEC.md` §6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeamEventId(pub u64);

/// Decoupled endpoint classification of a traced intersection curve.
///
/// Pre-M3, open curves terminate only at [`CurveTerminal::BoundarySeed`];
/// M3's `SeamEventLedger` plugs in additively via [`CurveTerminal::SeamEvent`]
/// without changing the curve-tracing pipeline shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CurveTerminal {
    /// Physical trim-edge × face intersection seed.
    BoundarySeed(SeedId),
    /// Internal virtual computational seam event (M3 `SeamEventLedger`).
    SeamEvent(SeamEventId),
    /// Closed interior loop (no boundary terminal).
    ClosedLoop,
}

/// One traced arc between two seeds (or a closed interior loop).
#[derive(Clone, Debug, PartialEq)]
pub struct TraceArc {
    /// The pair `(left, right)` in canonical order.
    pub pair: (FaceKey, FaceKey),
    /// The polyline on the left face.
    pub left_points: Vec<[f64; 2]>,
    /// The polyline on the right face.
    pub right_points: Vec<[f64; 2]>,
    /// The seed the arc started from, when it was a boundary seed.
    pub start: Option<SeedId>,
    /// The seed the arc ended at, when the exit matched a seed.
    pub end: Option<SeedId>,
    /// Whether the arc closed on itself.
    pub closed: bool,
    /// Whether the exit did not match any seed.
    pub unmatched: bool,
    /// The typed stop label.
    pub stop: &'static str,
    /// The largest Newton residual over the arc.
    pub eta: f64,
}

impl TraceArc {
    /// Decoupled start terminal of this curve (`ClosedLoop` for closed curves,
    /// `BoundarySeed` when `start` is present).
    pub const fn start_terminal(&self) -> Option<CurveTerminal> {
        if self.closed {
            Some(CurveTerminal::ClosedLoop)
        } else if let Some(seed) = self.start {
            Some(CurveTerminal::BoundarySeed(seed))
        } else {
            None
        }
    }

    /// Decoupled end terminal of this curve (`ClosedLoop` for closed curves,
    /// `BoundarySeed` when `end` is present).
    pub const fn end_terminal(&self) -> Option<CurveTerminal> {
        if self.closed {
            Some(CurveTerminal::ClosedLoop)
        } else if let Some(seed) = self.end {
            Some(CurveTerminal::BoundarySeed(seed))
        } else {
            None
        }
    }
}

/// The cause of one typed trace residual.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TraceResidualKind {
    /// The exit did not match an edge–face point.
    UnmatchedExit,
    /// The marcher reached a near-tangent contact.
    Singular,
    /// The start was not on the intersection.
    OffIntersection,
    /// The trace produced no usable polyline.
    Degenerate,
    /// The two sides of a shared edge disagree by more than `tau_in`.
    EdgeSideGap,
}

impl TraceResidualKind {
    /// The stable machine slug.
    pub const fn label(self) -> &'static str {
        match self {
            TraceResidualKind::UnmatchedExit => "unmatched_exit",
            TraceResidualKind::Singular => "singular",
            TraceResidualKind::OffIntersection => "off_intersection",
            TraceResidualKind::Degenerate => "degenerate",
            TraceResidualKind::EdgeSideGap => "edge_side_gap",
        }
    }
}

/// One itemized residual of one face.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceResidual {
    /// The cause.
    pub kind: TraceResidualKind,
    /// The measured model-space residual, when there is one.
    pub distance: Option<f64>,
    /// The human-readable detail.
    pub detail: String,
}

/// The per-run trace counters (L2–L4).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TraceReport {
    /// Edge–face seeds found.
    pub seeds: usize,
    /// Per-seed degree histogram (`degree -> count`).
    pub degree_hist: BTreeMap<usize, usize>,
    /// Seeds whose pair is missing from the broadphase.
    pub broadphase_misses: usize,
    /// The largest canonical-vs-side model gap.
    pub edge_side_gap_max: f64,
    /// Seeds landing on a non-crossed face.
    pub seeds_on_non_crossed: usize,
    /// Pairs tested by [`loop_free`].
    pub pairs_tested: usize,
    /// Pairs that passed the sampled loop-free test.
    pub loop_free_pass: usize,
    /// Pairs that failed it.
    pub loop_free_fail: usize,
    /// Interior seeds found.
    pub interior_seeds: usize,
    /// Closed arcs.
    pub closed_curves: usize,
    /// Open arcs.
    pub open_curves: usize,
    /// Arcs whose exit did not match a seed.
    pub unmatched_exit: usize,
    /// The largest residual over all traced arcs.
    pub max_eta: f64,
    /// Near-tangent stops.
    pub singular: usize,
    /// Arcs traced.
    pub arcs: usize,
    /// The number of `tau` samples per edge–face root.
    pub edge_samples: usize,
    /// The normal-grid side used by the loop-free test.
    pub loop_free_grid: usize,
    /// The itemized unmatched exits: `(left, right, start root)`.
    pub unmatched_items: Vec<String>,
    /// The itemized singular stops: `(left, right)`.
    pub singular_items: Vec<String>,
    /// Seeds whose degree is not exactly two.
    pub degree_items: Vec<String>,
    /// Starts offered to the marcher (boundary and interior).
    pub starts: usize,
    /// Starts dropped because their seed was already consumed.
    pub starts_dropped_consumed: usize,
    /// Starts dropped as already covered (`close_to_existing`).
    pub starts_dropped_close: usize,
    /// Starts dropped because a pair's face data was absent.
    pub starts_dropped_no_surface: usize,
    /// Marches that closed on themselves.
    pub marched_closed: usize,
    /// Marches whose exit matched an edge–face seed.
    pub marched_matched: usize,
    /// Marches whose exit did not match a seed.
    pub marched_unmatched: usize,
    /// Marches that stopped singular.
    pub marched_singular: usize,
    /// Marches that stopped for any other reason.
    pub marched_other_stop: usize,
}

/// The whole result of one trace run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TraceOutcome {
    /// Boundary seeds.
    pub seeds: Vec<EdgeFaceSeed>,
    /// Traced arcs.
    pub arcs: Vec<TraceArc>,
    /// Order-two supporting contact samples from the incidence shadow pass.
    pub(crate) tangent_samples: BTreeMap<(FaceKey, FaceKey), TangentSample>,
    /// The projected polylines of every arc on each face of its pair.
    pub per_face: BTreeMap<FaceKey, Vec<Vec<[f64; 2]>>>,
    /// Faces whose trace left an unmatched or singular end.
    pub bad_faces: BTreeSet<FaceKey>,
    /// The itemized residuals of each face.
    pub per_face_residuals: BTreeMap<FaceKey, Vec<TraceResidual>>,
    /// The counters.
    pub report: TraceReport,
}

/// One order-two contact between a planar face and a ruled quadratic patch.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TangentSample {
    pub(crate) uv: [[f64; 2]; 2],
    /// Contact endpoints in each face's UV chart, in the same ruling order.
    pub(crate) interval: Option<[[[f64; 2]; 2]; 2]>,
    pub(crate) gap: f64,
    pub(crate) normal_sine: f64,
    pub(crate) grade: truck_epistemics::P2Grade,
}

fn distance(left: Point3, right: Point3) -> f64 {
    ((left.x - right.x).powi(2) + (left.y - right.y).powi(2) + (left.z - right.z).powi(2)).sqrt()
}

fn point3(model: [f64; 3]) -> Point3 {
    Point3::new(model[0], model[1], model[2])
}

// PERF census: surface evaluations made by the R3 trace (points and
// normals), read out once per `trace_operands`.
thread_local! {
    static SURFACE_EVALS: Cell<u64> = const { Cell::new(0) };
}

fn surface_evals() -> u64 {
    SURFACE_EVALS.with(Cell::get)
}

/// Whether a surface is a planar parallelogram in its own parameters: a
/// bilinear 2x2 patch with unit weights whose corners satisfy
/// p00 + p11 = p10 + p01. Its parameter map is then affine, so a straight
/// segment in the plane is straight in (u, v).
fn affine_planar(surface: &SharedSurface) -> bool {
    surface.is_affine_planar()
}

/// Whether every control point of a surface lies in one plane.
fn surface_is_planar(surface: &SharedSurface) -> bool {
    surface.is_planar()
}

/// The plane of a planar surface: a point, the unit normal and the
/// coordinate scale of its control points (`None` when not planar).
fn surface_plane(surface: &SharedSurface) -> Option<([f64; 3], [f64; 3], f64)> {
    surface.plane()
}

/// Whether two surfaces are planar and lie in one plane (to the planarity
/// test's own 1e-9 relative precision): such a pair meets in an area, not
/// a transverse curve, so there is nothing to trace; the other leaf's edges
/// in that plane are traced by its transverse pairs.
fn coplanar_planar(left: &SharedSurface, right: &SharedSurface) -> bool {
    let (Some((origin, normal, left_scale)), Some((right_origin, right_normal, right_scale))) =
        (surface_plane(left), surface_plane(right))
    else {
        return false;
    };
    let cross = [
        normal[1] * right_normal[2] - normal[2] * right_normal[1],
        normal[2] * right_normal[0] - normal[0] * right_normal[2],
        normal[0] * right_normal[1] - normal[1] * right_normal[0],
    ];
    if (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt() > 1.0e-9 {
        // H-3: dimensionless unit-normal cross-product sine
        return false;
    }
    let offset = (right_origin[0] - origin[0]) * normal[0]
        + (right_origin[1] - origin[1]) * normal[1]
        + (right_origin[2] - origin[2]) * normal[2];
    let span = super::incidence::current_model_extent().unwrap_or_else(|| {
        let lb = left.bbox();
        let rb = right.bbox();
        super::incidence::local_span(&[lb[0], lb[1], rb[0], rb[1]]).min(left_scale.max(right_scale))
    });
    let max_abs = origin
        .iter()
        .chain(&right_origin)
        .filter(|x| x.is_finite())
        .fold(0.0_f64, |acc, &x| acc.max(x.abs()));
    offset.abs()
        <= super::incidence::ExactBand::from_span(span)
            .with_arithmetic(super::incidence::ArithmeticBound::of_magnitude(max_abs))
}

fn perf_pair_class(left: &SharedSurface, right: &SharedSurface) -> &'static str {
    match (surface_is_planar(left), surface_is_planar(right)) {
        (true, true) => "planar_planar",
        (true, false) | (false, true) => "planar_curved",
        (false, false) => "curved_curved",
    }
}

fn surface_point<S: ParametricSurface3D>(surface: &S, uv: [f64; 2]) -> Option<Point3> {
    SURFACE_EVALS.with(|count| count.set(count.get() + 1));
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite()).then_some(point)
}

fn normal<S: ParametricSurface3D>(surface: &S, uv: [f64; 2]) -> Vector3 {
    SURFACE_EVALS.with(|count| count.set(count.get() + 2));
    surface.uder(uv[0], uv[1]).cross(surface.vder(uv[0], uv[1]))
}

/// Extracts the rectangular parameter domain `[u_min, u_max] x [v_min, v_max]`
/// from any `ParametricSurface3D`, falling back to `UvDomain::UNIT` if unbounded.
fn surface_domain_of<S: ParametricSurface3D>(surface: &S) -> UvDomain {
    use std::ops::Bound;
    let extract = |range: truck_geometry::prelude::ParameterRange| -> [f64; 2] {
        let lo = match range.0 {
            Bound::Included(v) | Bound::Excluded(v) => Some(v),
            Bound::Unbounded => None,
        };
        let hi = match range.1 {
            Bound::Included(v) | Bound::Excluded(v) => Some(v),
            Bound::Unbounded => None,
        };
        match (lo, hi) {
            (Some(a), Some(b)) if a.is_finite() && b.is_finite() && b > a => [a, b],
            _ => [0.0, 1.0],
        }
    };
    let (ur, vr) = surface.parameter_range();
    UvDomain {
        u: extract(ur),
        v: extract(vr),
    }
}

#[cfg(test)]
fn inside_square(uv: [f64; 2]) -> bool {
    UvDomain::UNIT.contains(uv)
}

/// A root solved onto a face's parameter boundary lands a few ulps either
/// side of it. Outside, the strict domain test drops it, so a crossing at a
/// seam shared by two faces seeds only the face whose side the rounding
/// favoured. A coordinate within `exact_uv_for_range` outside `domain` is
/// snapped onto the boundary. FloatDecided: the gap test still runs on the
/// snapped uv.
///
/// A root that would snap onto a corner of the domain is left as it is: the
/// corner is the face's own authored vertex, and a seed there is a second
/// identity for that vertex on this face only (drivetrain m020: the cone's rim
/// vertex split its seam edge on one face, r3_incidence).
fn snap_onto_domain(uv: [f64; 2], domain: UvDomain) -> [f64; 2] {
    let mut out = uv;
    let mut worst = 0.0_f64;
    let u_tol = super::incidence::exact_uv_for_range(domain.u[0], domain.u[1]);
    let v_tol = super::incidence::exact_uv_for_range(domain.v[0], domain.v[1]);
    for ((value, bounds), tol) in out.iter_mut().zip([domain.u, domain.v]).zip([u_tol, v_tol]) {
        let over = (bounds[0] - *value).max(*value - bounds[1]);
        if over > 0.0 && over <= tol {
            worst = worst.max(over);
            *value = value.clamp(bounds[0], bounds[1]);
        }
    }
    if worst == 0.0 {
        return uv;
    }
    let on_side = |value: f64, bounds: [f64; 2], tol: f64| {
        (value - bounds[0]).abs() <= tol || (value - bounds[1]).abs() <= tol
    };
    if on_side(out[0], domain.u, u_tol) && on_side(out[1], domain.v, v_tol) {
        crate::boolean::witness::event("trace", "root_uv_snap_corner_kept"); // @witness(trace.root_uv_snap_corner_kept)
        return uv;
    }
    crate::boolean::witness::margin("trace.root_uv_snap", worst, u_tol.max(v_tol)); // @witness(trace.root_uv_snap)
    out
}

#[cfg(test)]
fn snap_onto_square(uv: [f64; 2]) -> [f64; 2] {
    snap_onto_domain(uv, UvDomain::UNIT)
}

/// A root near (not on) a side of the other face's square, where the edge
/// also meets that side's curve EXACTLY, is that edge-edge point. A band
/// tangent to the edge's plane along its own authored edge E (F1 power_unit
/// m012 knot 10) gives an ill-conditioned root ~sqrt(eps) * scale off E
/// (2.6e-6 mm at |p| ~ 2300) that marches a spurious arc along E. The
/// restricted problem (edge parameter, side parameter) is solved by
/// Gauss-Newton; it is taken only when it satisfies all three equations to
/// 1e-9 of the coordinate scale (the incidence witness: the point is on both
/// curves) and lies within sqrt(eps) * (1 + |p|) of the root (ROOT_SIDE_MOVE).
/// sqrt(f64::EPSILON): the conditioning of a tangent (double) root.
const ROOT_SIDE_MOVE: f64 = 1.5e-8;

fn root_onto_side<S0, S1>(
    edge: &S0,
    edge_point: &impl Fn(f64) -> [f64; 2],
    delta: [f64; 2],
    other: &S1,
    tau: f64,
    uv: [f64; 2],
    point: Point3,
) -> Option<EdgeFaceRoot>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    const NEAR_SIDE: f64 = 1.0e-3; // H-3: dimensionless UV side proximity ratio
    let dom = surface_domain_of(other);
    let pt_arr = [point.x, point.y, point.z];
    let scale = super::incidence::current_model_extent()
        .unwrap_or_else(|| 1.0 + point.x.abs().max(point.y.abs()).max(point.z.abs()))
        .max(1.0e-12); // H-3: non-zero extent floor
    let residual_tol = super::incidence::exact_at(&[pt_arr]);
    let move_tol = (ROOT_SIDE_MOVE * scale)
        .max(super::incidence::ArithmeticBound::of_coords(&[pt_arr]).as_f64());
    let mut best: Option<(f64, EdgeFaceRoot)> = None;
    for (axis, (axis_bounds, free_bounds, (uv_ax, uv_free))) in [
        (dom.u, dom.v, (uv[0], uv[1])),
        (dom.v, dom.u, (uv[1], uv[0])),
    ]
    .into_iter()
    .enumerate()
    {
        let snap_tol = super::incidence::exact_uv_for_range(axis_bounds[0], axis_bounds[1]);
        for side in axis_bounds {
            let off = (uv_ax - side).abs();
            if off <= snap_tol || off > NEAR_SIDE {
                continue;
            }
            // unknowns: edge tau, the free coordinate w on the side
            let (mut t, mut w) = (tau, uv_free);
            let at = |w: f64| if axis == 0 { [side, w] } else { [w, side] };
            let mut ok = false;
            for _ in 0..30 {
                let e = edge_point(t);
                let (p, de_u, de_v) = surf_ders1(edge, e[0], e[1]);
                let dp = de_u * delta[0] + de_v * delta[1];
                let q = at(w);
                let (q_p, dq_u, dq_v) = surf_ders1(other, q[0], q[1]);
                let r = p - q_p;
                let dw = if axis == 0 { dq_v } else { dq_u };
                // J = [dp, -dw]; normal equations
                let (a, b, c) = (dp.dot(dp), -dp.dot(dw), dw.dot(dw));
                let (g0, g1) = (dp.dot(r), -dw.dot(r));
                let det = a * c - b * b;
                if !det.is_finite() || det.abs() <= 0.0 {
                    break;
                }
                let step_t = (c * g0 - b * g1) / det;
                let step_w = (a * g1 - b * g0) / det;
                t -= step_t;
                w -= step_w;
                // convergence only; acceptance is the residual test below
                if step_t.abs() <= 1.0e-12 && step_w.abs() <= 1.0e-12 {
                    ok = true;
                    break;
                }
            }
            if !ok || !(0.0..=1.0).contains(&t) || !(free_bounds[0]..=free_bounds[1]).contains(&w) {
                continue;
            }
            let e = edge_point(t);
            let p = surface_point(edge, e)?;
            let q = at(w);
            let o = surface_point(other, q)?;
            let residual = distance(p, o);
            let moved = distance(p, point);
            // A tangent root's error is ~sqrt(eps) * scale; a root farther
            // from the side point is a distinct root (airbox m000: 1.5e-3 mm,
            // 8.8e-7 relative, merged wrongly at a 1e-6 bound).
            // moved == 0: the root already IS the side point in 3D and only
            // its uv differs (a degenerate chart near that side, airbox
            // m000 x = -1629); there is nothing to correct.
            if residual > residual_tol || moved > move_tol || moved.is_nan() || moved <= 0.0 {
                continue;
            }
            if best.as_ref().is_none_or(|(m, _)| moved < *m) {
                best = Some((moved, (t, q, [p.x, p.y, p.z], residual)));
            }
        }
    }
    let (moved, root) = best?;
    if crate::boolean::diag::on("LOOK_ROOT_ONTO_SIDE_TRACE") {
        eprintln!(
            "ROOTSIDE moved={moved:.3e} scale={scale:.1} rel={:.3e} at={:?}",
            moved / scale,
            root.2
        );
    }
    crate::boolean::witness::event("trace", "root_onto_side"); // @witness(trace.root_onto_side)
    crate::boolean::witness::margin("trace.root_onto_side", moved, move_tol);
    Some(root)
}

/// Determinant of a 3×3 row-major matrix.
fn det3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The null direction of a 3×4 Jacobian, as the 4D cross product of its rows.
fn null4(rows: [[f64; 4]; 3]) -> [f64; 4] {
    let minor = |a: usize, b: usize, c: usize| {
        let pick = |row: &[f64; 4]| {
            [
                row.get(a).copied().unwrap_or(0.0),
                row.get(b).copied().unwrap_or(0.0),
                row.get(c).copied().unwrap_or(0.0),
            ]
        };
        det3([pick(&rows[0]), pick(&rows[1]), pick(&rows[2])])
    };
    [
        minor(1, 2, 3),
        -minor(0, 2, 3),
        minor(0, 1, 3),
        -minor(0, 1, 2),
    ]
}

/// Profiling accumulators for `edge_face_roots` (ns / counts), printed with
/// the R3.trace.seeds.root_solves timer.
pub(crate) mod roots_profile {
    use std::sync::atomic::{AtomicU64, Ordering};
    pub static PRESEARCH_NS: AtomicU64 = AtomicU64::new(0);
    pub static PROJECT_NS: AtomicU64 = AtomicU64::new(0);
    pub static SOLVE_NS: AtomicU64 = AtomicU64::new(0);
    pub static PROJECTIONS: AtomicU64 = AtomicU64::new(0);
    pub static SOLVES: AtomicU64 = AtomicU64::new(0);
    pub fn add(counter: &AtomicU64, value: u64) {
        counter.fetch_add(value, Ordering::Relaxed);
    }
    pub fn line() -> String {
        let get = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        format!(
            "presearch_s={:.3} project_s={:.3} solve_s={:.3} projections={} solves={}",
            get(&PRESEARCH_NS) as f64 * 1e-9,
            get(&PROJECT_NS) as f64 * 1e-9,
            get(&SOLVE_NS) as f64 * 1e-9,
            get(&PROJECTIONS),
            get(&SOLVES)
        )
    }
}

/// One edge–face root: `(tau, uv on the other face, model point, gap)`.
pub type EdgeFaceRoot = (f64, [f64; 2], [f64; 3], f64);

/// Solves `S_edge(lerp(from, to, tau)) = S_other(s, t)` from sampled brackets.
///
/// `inside` names the other face's trim domain. A root is accepted only when
/// `tau ∈ [0, 1]`, `(s, t)` is inside the trim, and the two-surface gap is at
/// most `tau_in`. Roots are deduplicated in `tau`.
pub fn edge_face_roots<S0, S1>(
    edge: &S0,
    from: [f64; 2],
    to: [f64; 2],
    other: &S1,
    inside: impl Fn([f64; 2]) -> bool,
    project: impl Fn(Point3) -> Option<[f64; 2]>,
    tau_in: f64,
) -> Vec<EdgeFaceRoot>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D + SearchNearestParameter<D2, Point = Point3>,
{
    edge_face_roots_inner(
        edge,
        (from, to),
        other,
        inside,
        |p, _| project(p),
        |_, _| true,
        (false, tau_in),
    )
}

type SeedHint = ([f64; 2], f64, f64);

fn edge_face_roots_inner<S0, S1>(
    edge: &S0,
    span: ([f64; 2], [f64; 2]),
    other: &S1,
    inside: impl Fn([f64; 2]) -> bool,
    project_hinted: impl Fn(Point3, Option<SeedHint>) -> Option<[f64; 2]>,
    sample_near: impl Fn(Point3, f64) -> bool,
    config: (bool, f64),
) -> Vec<EdgeFaceRoot>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D + SearchNearestParameter<D2, Point = Point3>,
{
    let (from, to) = span;
    let (gate_solves, tau_in) = config;
    let other_domain = surface_domain_of(other);
    let other_u_span = (other_domain.u[1] - other_domain.u[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
    let other_v_span = (other_domain.v[1] - other_domain.v[0]).abs().max(1.0e-12); // H-3: non-zero UV domain span floor
    let delta = [to[0] - from[0], to[1] - from[1]];
    let edge_point = |tau: f64| [from[0] + tau * delta[0], from[1] + tau * delta[1]];

    let solve = |hint_tau: f64, hint_other: [f64; 2]| -> Option<EdgeFaceRoot> {
        let function = move |q: Vector3| {
            let tau = q.x;
            let s = q.y;
            let t = q.z;
            let uv = edge_point(tau);
            let (point, edge_u, edge_v) = surf_ders1(edge, uv[0], uv[1]);
            let derivative = edge_u * delta[0] + edge_v * delta[1];
            let (other_point, other_u, other_v) = surf_ders1(other, s, t);
            CalcOutput {
                value: point - other_point,
                derivation: Matrix3::from_cols(derivative, -other_u, -other_v),
            }
        };
        // Single Newton pass matching `newton::solve`, with the same
        // rounding-floor fallback as `float_march::noise_floor_iterate`:
        // at vehicle-scale coordinates (~4,000 mm), `function(q)` has ~1e-12
        // evaluation jitter so `next.near2(&q)` can miss even when `q` sits
        // on the root to ~1e-14 mm.
        let mut q = Vector3::new(hint_tau, hint_other[0], hint_other[1]);
        let mut best: Option<(f64, Vector3)> = None;
        let mut converged = false;
        for _ in 0..=ROOT_NEWTON_TRIALS {
            let CalcOutput { value, derivation } = function(q);
            let mag = value.magnitude();
            if mag.is_finite() && best.is_none_or(|(b, _)| mag < b) {
                best = Some((mag, q));
            }
            let Some(inv) = truck_base::cgmath64::SquareMatrix::invert(&derivation) else {
                break;
            };
            let next = q - inv * value;
            if !(next.x.is_finite() && next.y.is_finite() && next.z.is_finite()) {
                break;
            }
            const ROOT_STEP_TOL: f64 = 1.0e-14; // H-3: dimensionless domain-scaled parameter convergence tolerance
            let scaled_step = (next.x - q.x)
                .abs()
                .max((next.y - q.y).abs() / other_u_span)
                .max((next.z - q.z).abs() / other_v_span);
            if scaled_step <= ROOT_STEP_TOL {
                q = next;
                let next_mag = function(q).value.magnitude();
                if next_mag.is_finite() {
                    if let Some((_, best_q)) = best.filter(|&(b, _)| b < next_mag) {
                        q = best_q;
                    }
                } else if let Some((_, best_q)) = best {
                    q = best_q;
                }
                converged = true;
                break;
            }
            q = next;
        }
        let solved = if converged {
            q
        } else {
            match best {
                Some((mag, best_q)) => {
                    let p0 = edge.subs(from[0], from[1]);
                    let p1 = edge.subs(to[0], to[1]);
                    let pb = other.subs(best_q.y, best_q.z);
                    let residual_tol = tau_in.min(super::incidence::exact_at(&[
                        [p0.x, p0.y, p0.z],
                        [p1.x, p1.y, p1.z],
                        [pb.x, pb.y, pb.z],
                    ]));
                    if mag <= residual_tol {
                        best_q
                    } else {
                        return None;
                    }
                }
                _ => return None,
            }
        };
        let tau = solved.x;
        let other_uv = [solved.y, solved.z];
        if !tau.is_finite() || !(-1.0e-9..=1.0 + 1.0e-9).contains(&tau) {
            return None;
        }
        let tau = tau.clamp(0.0, 1.0);
        let other_uv = snap_onto_domain(other_uv, other_domain);
        if !inside(other_uv) {
            return None;
        }
        let point = surface_point(edge, edge_point(tau))?;
        let other_point = surface_point(other, other_uv)?;
        let gap = distance(point, other_point);
        if !gap.is_finite() || gap > tau_in {
            return None;
        }
        if let Some(on_side) = root_onto_side(edge, &edge_point, delta, other, tau, other_uv, point)
        {
            return Some(on_side);
        }
        Some((tau, other_uv, [point.x, point.y, point.z], gap))
    };

    let timing = crate::boolean::diag::on("LOOK_STAGE_TIMING");
    let mut edge_pts: Vec<Option<Point3>> = Vec::with_capacity(EDGE_SAMPLES + 1);
    let (mut p_lo, mut p_hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for index in 0..=EDGE_SAMPLES {
        let tau = index as f64 / EDGE_SAMPLES as f64;
        let pt = surface_point(edge, edge_point(tau));
        if let Some(p) = pt {
            p_lo[0] = p_lo[0].min(p.x);
            p_lo[1] = p_lo[1].min(p.y);
            p_lo[2] = p_lo[2].min(p.z);
            p_hi[0] = p_hi[0].max(p.x);
            p_hi[1] = p_hi[1].max(p.y);
            p_hi[2] = p_hi[2].max(p.z);
        }
        edge_pts.push(pt);
    }
    let edge_diag = if p_lo[0].is_finite() {
        ((p_hi[0] - p_lo[0]).powi(2) + (p_hi[1] - p_lo[1]).powi(2) + (p_hi[2] - p_lo[2]).powi(2))
            .sqrt()
    } else {
        0.0
    };
    let min_chord = edge_diag / EDGE_SAMPLES as f64;
    let mut local_chords = vec![min_chord; EDGE_SAMPLES + 1];
    for ((index, &pt_opt), chord_slot) in edge_pts.iter().enumerate().zip(local_chords.iter_mut()) {
        let Some(p) = pt_opt else {
            continue;
        };
        let mut chord = min_chord;
        if let Some(prev) = index
            .checked_sub(1)
            .and_then(|k| edge_pts.get(k))
            .copied()
            .flatten()
        {
            chord = chord.max(distance(p, prev));
        }
        if let Some(next) = edge_pts.get(index + 1).copied().flatten() {
            chord = chord.max(distance(p, next));
        }
        *chord_slot = chord;
    }

    type EdgeSampleEntry = (f64, Option<[f64; 2]>, Option<f64>, f64);
    let mut samples: Vec<EdgeSampleEntry> = Vec::with_capacity(EDGE_SAMPLES + 1);
    let mut prev_proj: Option<([f64; 2], f64, Point3)> = None;
    for (index, (&pt_opt, &local_chord)) in edge_pts.iter().zip(local_chords.iter()).enumerate() {
        let tau = index as f64 / EDGE_SAMPLES as f64;
        let Some(point) = pt_opt else {
            samples.push((tau, None, None, f64::INFINITY));
            prev_proj = None;
            continue;
        };
        let pad_k = (4.0 * local_chord + 2.0 * tau_in).max(5.0 * tau_in);
        if !sample_near(point, pad_k) {
            samples.push((tau, None, None, f64::INFINITY));
            prev_proj = None;
            continue;
        }
        let hint = if index % 4 != 0 {
            prev_proj.map(|(uv, prev_dist, prev_pt)| (uv, prev_dist, distance(point, prev_pt)))
        } else {
            None
        };
        let project_started = timing.then(std::time::Instant::now);
        let other_uv = project_hinted(point, hint);
        if let Some(started) = project_started {
            roots_profile::add(
                &roots_profile::PROJECT_NS,
                started.elapsed().as_nanos() as u64,
            );
            roots_profile::add(&roots_profile::PROJECTIONS, 1);
        }
        let mut dist_k = f64::INFINITY;
        let phi = other_uv.and_then(|other_uv| {
            let other_point = surface_point(other, other_uv)?;
            dist_k = distance(point, other_point);
            let n = normal(other, other_uv);
            if !n.magnitude().is_finite() || n.magnitude() < 1.0e-12 {
                return None;
            }
            Some(n.normalize().dot(point - other_point))
        });
        prev_proj = other_uv
            .filter(|_| dist_k.is_finite())
            .map(|uv| (uv, dist_k, point));
        samples.push((tau, other_uv, phi, dist_k));
    }

    let mid_uv = |a: [f64; 2], b: [f64; 2]| -> [f64; 2] {
        let mid_axis = |x0: f64, x1: f64, period: Option<f64>| {
            let mut d = x1 - x0;
            if let Some(p) = period.filter(|p| *p > 0.0 && p.is_finite()) {
                if d > 0.5 * p {
                    d -= p;
                } else if d < -0.5 * p {
                    d += p;
                }
            }
            x0 + 0.5 * d
        };
        [
            mid_axis(a[0], b[0], other.u_period()),
            mid_axis(a[1], b[1], other.v_period()),
        ]
    };

    let mut roots: Vec<EdgeFaceRoot> = Vec::new();
    for (&s0, &s1) in samples.iter().zip(samples.iter().skip(1)) {
        let ((tau0, uv0, phi0, _), (tau1, uv1, phi1, _)) = (s0, s1);
        let (Some(phi0), Some(phi1)) = (phi0, phi1) else {
            continue;
        };
        if !phi0.is_finite() || !phi1.is_finite() {
            continue;
        }
        if phi0 == 0.0 || phi1 == 0.0 || phi0.signum() != phi1.signum() {
            let hint_tau = 0.5 * (tau0 + tau1);
            let hint_uv = match (uv0, uv1) {
                (Some(a), Some(b)) => mid_uv(a, b),
                (Some(a), None) => a,
                (None, Some(b)) => b,
                (None, None) => continue,
            };
            if let Some(root) = solve(hint_tau, hint_uv) {
                roots.push(root);
            }
        }
    }
    // Exact-band run threshold (audit claim 4): translation-invariant
    // `exact_at` (with ArithmeticBound floor).
    let coincident_edge_gap = if p_lo[0].is_finite() {
        super::incidence::exact_at(&[p_lo, p_hi])
    } else {
        super::incidence::exact_at(&[])
    };
    let edge_coord_mag = if p_lo[0].is_finite() {
        [
            p_lo[0].abs(),
            p_lo[1].abs(),
            p_lo[2].abs(),
            p_hi[0].abs(),
            p_hi[1].abs(),
            p_hi[2].abs(),
        ]
        .into_iter()
        .fold(edge_diag, f64::max)
    } else {
        edge_diag
    };
    let root_machine_floor = 16.0 * f64::EPSILON * edge_coord_mag.max(1.0e-12); // H-3: non-zero coordinate scale floor for machine-precision root check
    let edge_dd_mag = |tau: f64| -> f64 {
        let uv = edge_point(tau);
        let (duu, duv, dvv) = surf_ders2_only(edge, uv[0], uv[1]);
        let dd = duu * (delta[0] * delta[0])
            + duv * (2.0 * delta[0] * delta[1])
            + dvv * (delta[1] * delta[1]);
        let m = dd.magnitude();
        if m.is_finite() {
            m
        } else {
            0.0
        }
    };
    let edge_is_curved = [0.25_f64, 0.5, 0.75]
        .into_iter()
        .any(|tau| edge_dd_mag(tau) > root_machine_floor);
    // Two crossings between neighbouring samples leave the signed gap with
    // one sign at both, and Newton from either sample finds only the nearer
    // crossing. Where both samples lie within a chord of the other surface a
    // dip across it fits between them: subdivide, refine any sub-step dip
    // toward zero by golden-section minimization, and bracket both flanks.
    // Samples on the other surface (a coincident run) are left to run logic.
    let eval_phi = |tau: f64| -> Option<(f64, [f64; 2], f64)> {
        let point = surface_point(edge, edge_point(tau))?;
        let other_uv = project_hinted(point, None)?;
        let other_point = surface_point(other, other_uv)?;
        let n = normal(other, other_uv);
        (n.magnitude().is_finite() && n.magnitude() >= 1.0e-12) // H-3: degenerate surface normal guard
            .then(|| (tau, other_uv, n.normalize().dot(point - other_point)))
    };
    let refine_and_solve = |mut left: (f64, [f64; 2], f64),
                            mut right: (f64, [f64; 2], f64),
                            roots: &mut Vec<EdgeFaceRoot>| {
        for _ in 0..16 {
            if left.2.abs().min(right.2.abs()) <= 0.1 * coincident_edge_gap {
                break;
            }
            let mid_tau = 0.5 * (left.0 + right.0);
            if mid_tau == left.0 || mid_tau == right.0 {
                break;
            }
            let Some(mid) = eval_phi(mid_tau) else {
                break;
            };
            if !mid.2.is_finite() {
                break;
            }
            if mid.2 == 0.0 {
                left = mid;
                right = mid;
                break;
            }
            if mid.2.signum() == left.2.signum() {
                left = mid;
            } else {
                right = mid;
            }
        }
        let denom = left.2.abs() + right.2.abs();
        let hint_tau = if denom > 0.0 {
            left.0 + (right.0 - left.0) * (left.2.abs() / denom)
        } else {
            0.5 * (left.0 + right.0)
        };
        let hint_uv = mid_uv(left.1, right.1);
        if let Some(root) = solve(hint_tau, hint_uv) {
            roots.push(root);
        }
    };
    let search_dip = |a: (f64, [f64; 2], f64),
                      b: (f64, [f64; 2], f64),
                      base_sign: f64,
                      roots: &mut Vec<EdgeFaceRoot>| {
        const PHI: f64 = 0.618_033_988_749_894_9;
        let mut lo = a.0;
        let mut hi = b.0;
        let mut c = hi - PHI * (hi - lo);
        let mut d = lo + PHI * (hi - lo);
        let mut best_opp: Option<(f64, [f64; 2], f64)> = None;
        let mut best_pos = if base_sign * a.2 <= base_sign * b.2 {
            a
        } else {
            b
        };
        let probe = |tau: f64,
                     best_opp: &mut Option<(f64, [f64; 2], f64)>,
                     best_pos: &mut (f64, [f64; 2], f64)|
         -> f64 {
            let Some((t, uv, phi)) = eval_phi(tau) else {
                return f64::INFINITY;
            };
            if !phi.is_finite() {
                return f64::INFINITY;
            }
            let g = base_sign * phi;
            if g < 0.0 {
                if best_opp.is_none_or(|(_, _, bp)| g < base_sign * bp) {
                    *best_opp = Some((t, uv, phi));
                }
            } else if g < base_sign * best_pos.2 {
                *best_pos = (t, uv, phi);
            }
            g
        };
        let mut fc = probe(c, &mut best_opp, &mut best_pos);
        let mut fd = probe(d, &mut best_opp, &mut best_pos);
        let tol_tau = 1.0e-12 * (b.0 - a.0).max(1.0); // H-3: dimensionless golden-section stop tolerance
        for _ in 0..32 {
            if best_opp.is_some() || hi - lo <= tol_tau {
                break;
            }
            if fc <= fd {
                hi = d;
                d = c;
                fd = fc;
                c = hi - PHI * (hi - lo);
                fc = probe(c, &mut best_opp, &mut best_pos);
            } else {
                lo = c;
                c = d;
                fc = fd;
                d = lo + PHI * (hi - lo);
                fd = probe(d, &mut best_opp, &mut best_pos);
            }
        }
        if let Some(opp) = best_opp {
            crate::boolean::witness::event("trace", "edge_root_between_samples"); // @witness(trace.edge_root_between_samples)
            refine_and_solve(a, opp, roots);
            refine_and_solve(opp, b, roots);
        } else if (base_sign * best_pos.2) <= coincident_edge_gap {
            if let Some(root) = solve(best_pos.0, best_pos.1) {
                roots.push(root);
            }
        }
    };

    for ((&s0, &s1), (&c0, &c1)) in samples
        .iter()
        .zip(samples.iter().skip(1))
        .zip(local_chords.iter().zip(local_chords.iter().skip(1)))
    {
        let ((tau0, uv0, phi0, _), (tau1, uv1, phi1, _)) = (s0, s1);
        let (Some(phi0), Some(phi1), Some(uv0), Some(uv1)) = (phi0, phi1, uv0, uv1) else {
            continue;
        };
        let reach = c0.min(c1);
        if !(phi0.is_finite() && phi1.is_finite())
            || phi0 == 0.0
            || phi1 == 0.0
            || phi0.signum() != phi1.signum()
            || phi0.abs() > reach
            || phi1.abs() > reach
            || phi0.abs().max(phi1.abs()) <= coincident_edge_gap
        {
            continue;
        }
        let base_sign = phi0.signum();
        let mut sub: [Option<(f64, [f64; 2], f64)>; SUBSAMPLES + 1] = [None; SUBSAMPLES + 1];
        let mut flipped = [false; SUBSAMPLES];
        if let Some(first) = sub.first_mut() {
            *first = Some((tau0, uv0, phi0));
        }
        let mut prev_idx = 0usize;
        let mut prev = (tau0, uv0, phi0);
        for step in 1..=SUBSAMPLES {
            let tau = tau0 + (tau1 - tau0) * step as f64 / SUBSAMPLES as f64;
            let next = if step == SUBSAMPLES {
                Some((tau1, uv1, phi1))
            } else {
                eval_phi(tau)
            };
            if let Some(slot) = sub.get_mut(step) {
                *slot = next;
            }
            let Some(next) = next else {
                continue;
            };
            if next.2.is_finite() && next.2.signum() != prev.2.signum() {
                crate::boolean::witness::event("trace", "edge_root_between_samples"); // @witness(trace.edge_root_between_samples)
                let hint_uv = mid_uv(prev.1, next.1);
                if let Some(root) = solve(0.5 * (prev.0 + next.0), hint_uv) {
                    roots.push(root);
                }
                if let Some(slice) = flipped.get_mut(prev_idx..step) {
                    slice.fill(true);
                }
            }
            prev = next;
            prev_idx = step;
        }
        let mut searched = [false; SUBSAMPLES];
        let searched_cells = Cell::from_mut(searched.as_mut_slice()).as_slice_of_cells();
        for (((&f0, &f1), ((&a_opt, &mid_opt), &b_opt)), (sr0, sr1)) in flipped
            .iter()
            .zip(flipped.iter().skip(1))
            .zip(sub.iter().zip(sub.iter().skip(1)).zip(sub.iter().skip(2)))
            .zip(searched_cells.iter().zip(searched_cells.iter().skip(1)))
        {
            if f0 || f1 {
                continue;
            }
            let (Some(a), Some(mid), Some(b)) = (a_opt, mid_opt, b_opt) else {
                continue;
            };
            let (ga, gm, gb) = (base_sign * a.2, base_sign * mid.2, base_sign * b.2);
            if gm <= ga && gm <= gb {
                sr0.set(true);
                sr1.set(true);
                search_dip(a, b, base_sign, &mut roots);
            }
        }
        if edge_is_curved {
            let edge_dd_max = edge_dd_mag(tau0)
                .max(edge_dd_mag(0.5 * (tau0 + tau1)))
                .max(edge_dd_mag(tau1));
            if edge_dd_max > root_machine_floor {
                let dt = (tau1 - tau0) / SUBSAMPLES as f64;
                let dip_gate = (0.5 * edge_dd_max * dt * dt).max(4.0 * coincident_edge_gap);
                for ((&flip, (&a_opt, &b_opt)), search_cell) in flipped
                    .iter()
                    .zip(sub.iter().zip(sub.iter().skip(1)))
                    .zip(searched_cells.iter())
                {
                    if flip || search_cell.get() {
                        continue;
                    }
                    let (Some(a), Some(b)) = (a_opt, b_opt) else {
                        continue;
                    };
                    let (ga, gb) = (base_sign * a.2, base_sign * b.2);
                    if ga.min(gb) <= dip_gate {
                        search_cell.set(true);
                        search_dip(a, b, base_sign, &mut roots);
                    }
                }
            }
        }
    }
    // Multi-start Newton at every candidate sample. The signed-gap bracket can
    // miss a root when the nearest-parameter projection is noisy or at a
    // grazing tangency; gating skips only samples provably far from the surface
    // on a non-minimum slope.
    let solve_started = timing.then(std::time::Instant::now);
    for (index, &(tau, uv, _, dist_k)) in samples.iter().enumerate() {
        let Some(uv) = uv else {
            continue;
        };
        if gate_solves && dist_k.is_finite() {
            let threshold =
                4.0 * local_chords.get(index).copied().unwrap_or(min_chord) + 2.0 * tau_in;
            if dist_k > threshold {
                let prev_d = index
                    .checked_sub(1)
                    .and_then(|k| samples.get(k))
                    .map_or(f64::INFINITY, |s| s.3);
                let next_d = samples.get(index + 1).map_or(f64::INFINITY, |s| s.3);
                let is_local_min = dist_k <= prev_d && dist_k <= next_d;
                if !is_local_min {
                    continue;
                }
            }
        }
        if timing {
            roots_profile::add(&roots_profile::SOLVES, 1);
        }
        if let Some(root) = solve(tau, uv) {
            roots.push(root);
        }
    }
    if let Some(started) = solve_started {
        roots_profile::add(
            &roots_profile::SOLVE_NS,
            started.elapsed().as_nanos() as u64,
        );
    }
    let run_u_tol = super::incidence::exact_uv_for_range(other_domain.u[0], other_domain.u[1]);
    let run_v_tol = super::incidence::exact_uv_for_range(other_domain.v[0], other_domain.v[1]);
    let run_snap = |uv: [f64; 2]| -> [f64; 2] {
        let snap = |value: f64, bounds: [f64; 2], tol: f64| {
            if value < bounds[0] && bounds[0] - value <= tol {
                bounds[0]
            } else if value > bounds[1] && value - bounds[1] <= tol {
                bounds[1]
            } else {
                value
            }
        };
        [
            snap(uv[0], other_domain.u, run_u_tol),
            snap(uv[1], other_domain.v, run_v_tol),
        ]
    };
    let on_other_uv = |tau: f64| -> Option<[f64; 2]> {
        let point = surface_point(edge, edge_point(tau))?;
        let other_uv = project_hinted(point, None)?;
        // An edge collinear with the other face's border edge (coaxial
        // equal-radius facets share their axial edges) lies on that border
        // to rounding: a strict domain test flickers along it and splits one
        // coincident run into a scatter of roots (drivetrain m014: roots
        // 0..13 of edge 2:(3,5) against 3:32). Membership takes a uv within
        // ROOT_UV_SNAP of the square as on it.
        let other_uv = run_snap(other_uv);
        if !inside(other_uv) {
            return None;
        }
        // "Lies on", not "is near": a coincident edge sits on the other
        // surface to rounding (1e-12 mm on the engine cover); tau_in (0.1 mm)
        // would also take an edge that merely passes close to a face (a
        // flush stay end on the monocoque) and drop crossings it needs.
        surface_point(other, other_uv)
            .is_some_and(|other_point| distance(point, other_point) <= coincident_edge_gap)
            .then_some(other_uv)
    };
    let on_other = |tau: f64| -> bool { on_other_uv(tau).is_some() };

    // A coincident run ends where the edge leaves the other face (its trim
    // or its surface), which is generally between two samples. The
    // multi-start solve returns a root at every sample of the run, so the run
    // end used to be the last in-run SAMPLE: drivetrain m017's cap edge
    // 23:(59,61) lying in the coplanar cap 21:39 ended at tau = 22/33 instead
    // of the trim crossing at 0.66954, 7.3e-3 mm off the true edge-edge event
    // (where the traced 21:7 end sits to 4.6e-13 mm), and a last sample more
    // than a quarter step inside the run was dropped as interior, losing the
    // event entirely (edge 21:(17,19) in cap 23:60). Each run of at least two
    // samples is cut at its end by bisection on the same "lies on" test, to
    // rounding. FloatDecided, as the samples were.
    //
    // It was opt-in while exact ends let R4 flip parity across a touching contact
    // (cylinder | cone built at half the cylinder's volume); the cover's chord
    // side test now probes E's untraced face (eb8852ef) and that case is a
    // default-on known-answer test.
    //
    // The run predicate at every sample, from the projections the
    // sampling loop already made (the same test as `on_other`: the
    // snapped uv inside the trim and the edge point within the run gap
    // of its image). Re-projecting here doubled seed root-solving.
    let on: Vec<bool> = samples
        .iter()
        .map(|(tau, uv, _, dist_k)| {
            uv.is_some_and(|uv| {
                let snapped = run_snap(uv);
                inside(snapped)
                    && if snapped == uv {
                        *dist_k <= coincident_edge_gap
                    } else {
                        surface_point(edge, edge_point(*tau)).is_some_and(|point| {
                            surface_point(other, snapped).is_some_and(|other_point| {
                                distance(point, other_point) <= coincident_edge_gap
                            })
                        })
                    }
            })
        })
        .collect();
    let mut refined = 0u64;
    for (index, (&on0, &on1)) in on.iter().zip(on.iter().skip(1)).enumerate() {
        if on0 == on1 {
            continue;
        }
        let (inner, outer) = if on0 {
            (index, index + 1)
        } else {
            (index + 1, index)
        };
        let behind = if inner > outer {
            inner.checked_add(1)
        } else {
            inner.checked_sub(1)
        };
        if !behind
            .and_then(|behind| on.get(behind))
            .copied()
            .unwrap_or(false)
        {
            continue;
        }
        // Each step projects from the last in-run parameter (a local
        // Newton solve) instead of the full presearch: the run predicate
        // through `project` made this bisection the dominant R3 cost
        // (drivetrain m012: 40,971 refinements, seed roots 70 -> 159 s).
        // A step the hinted solve does not show on falls back to `on_other`. The
        // bracket runs to rounding: two runs meeting at one boundary
        // (a coplanar cap split into faces) must end at one point, and a
        // 1e-9 mm stop left them apart (m012 R3/87, m017 R6).
        // The uv that witnessed "on" at `lo`: the root takes it, so its
        // trim membership is the test that accepted it (re-projecting the
        // end point flips in and out of the trim at the last bit).
        let (Some(inner_s), Some(outer_s)) = (samples.get(inner), samples.get(outer)) else {
            continue;
        };
        let Some(mut hint) = on_other_uv(inner_s.0) else {
            continue;
        };
        let (mut lo, mut hi) = (inner_s.0, outer_s.0);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if mid == lo || mid == hi {
                break;
            }
            let hinted = surface_point(edge, edge_point(mid)).and_then(|point| {
                let (u, v) = other.search_nearest_parameter(point, Some((hint[0], hint[1])), 20)?;
                let uv = run_snap([u, v]);
                let on = inside(uv)
                    && surface_point(other, uv).is_some_and(|other_point| {
                        distance(point, other_point) <= coincident_edge_gap
                    });
                Some((on, uv))
            });
            // A hinted "on" is a witness (a surface point inside the trim
            // within the run gap). A hinted "off" is not: the local solve
            // can stall on a degenerate chart (m017's triangle cap 21:39
            // left the seed at tau = 22/33), so it is confirmed by the
            // full predicate.
            let on = match hinted {
                Some((true, uv)) => {
                    hint = uv;
                    true
                }
                Some((false, _)) | None => match on_other_uv(mid) {
                    Some(uv) => {
                        hint = uv;
                        true
                    }
                    None => false,
                },
            };
            if on {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let Some(point) = surface_point(edge, edge_point(lo)) else {
            continue;
        };
        let other_uv = snap_onto_domain(hint, other_domain);
        let Some(other_point) = surface_point(other, other_uv) else {
            continue;
        };
        let gap = distance(point, other_point);
        // Only emit a refined run-end root when the run terminated at `other`'s
        // trim boundary, not when two non-coincident near-tangent surfaces
        // peeled apart past `coincident_edge_gap` strictly inside `other`'s face.
        // Test `hi` (one bracket step past `lo`): if `hi` still projects inside
        // `other`'s trim and only fails the distance test, the run ended on an
        // arbitrary distance contour rather than a geometric trim boundary.
        let peeled_in_interior = surface_point(edge, edge_point(hi))
            .and_then(|p_hi| {
                let (u, v) = other.search_nearest_parameter(p_hi, Some((hint[0], hint[1])), 20)?;
                let uv_hi = run_snap([u, v]);
                let p_other = surface_point(other, uv_hi)?;
                Some(inside(uv_hi) && distance(p_hi, p_other) > coincident_edge_gap)
            })
            .unwrap_or(false);
        if gap.is_finite() && !peeled_in_interior {
            roots.push((lo, other_uv, [point.x, point.y, point.z], gap));
            refined += 1;
        } else if gap.is_finite() {
            crate::boolean::witness::event("trace", "coincident_run_surface_peel_skipped");
            // @witness(trace.coincident_run_surface_peel_skipped)
        }
    }
    crate::boolean::witness::event_by("trace", "coincident_run_end_refined", refined);
    // @witness(trace.coincident_run_end_refined)
    roots.sort_by(|left, right| {
        left.0
            .total_cmp(&right.0)
            .then_with(|| left.3.total_cmp(&right.3))
    });
    let before_dedup = roots.len();
    roots.dedup_by(|cand, kept| {
        let model_gap = ((cand.2[0] - kept.2[0]).powi(2)
            + (cand.2[1] - kept.2[1]).powi(2)
            + (cand.2[2] - kept.2[2]).powi(2))
        .sqrt();
        let exact = super::incidence::exact_at(&[cand.2, kept.2]);
        if model_gap <= exact {
            if cand.3 < kept.3 {
                *kept = *cand;
            }
            crate::boolean::witness::margin("trace.root_tau_dedup", model_gap, exact); // @witness(trace.root_tau_dedup)
            return true;
        }
        // Only deduplicate a sub-ROOT_TAU_TOL pair when the midpoint between
        // them stays within `exact` of `other` (a duplicate tangent/grazing
        // solve, never two distinct crossings of a thin wall on a long edge).
        let tau_gap = (cand.0 - kept.0).abs();
        if tau_gap <= ROOT_TAU_TOL {
            let tau_mid = 0.5 * (cand.0 + kept.0);
            let stays_on_other = surface_point(edge, edge_point(tau_mid))
                .and_then(|mid_pt| {
                    let mid_arr = [mid_pt.x, mid_pt.y, mid_pt.z];
                    let uv = project_hinted(mid_pt, None)?;
                    let other_pt = surface_point(other, uv)?;
                    Some(distance(mid_pt, other_pt) <= super::incidence::exact_at(&[mid_arr]))
                })
                .unwrap_or(false);
            if stays_on_other {
                if cand.3 < kept.3 {
                    *kept = *cand;
                }
                crate::boolean::witness::margin("trace.root_tau_dedup", model_gap, exact); // @witness(trace.root_tau_dedup)
                return true;
            }
        }
        false
    });
    let deduped = before_dedup.saturating_sub(roots.len());
    crate::boolean::witness::event_by("trace", "root_tau_dedup", deduped as u64); // @witness(trace.root_tau_dedup)

    // An edge that lies on the other surface over a stretch is a "root"
    // everywhere along it; the multi-start solve returns a scatter of such
    // points, each of which would start its own march along the same curve.
    // A stretch is coincident when the edge between two consecutive roots
    // stays within tau_in of the other face (probed at 1/4, 1/2, 3/4); only
    // the two ends of a coincident run are kept, so one march rides it.
    // The edge's own ends bound a run too: a root whose span to the edge's
    // start (or end) lies on the other face is interior to a run that ends
    // at the edge's vertex, which is not a root of this edge.
    let span_on_other = |a: f64, b: f64| {
        b - a > 1.0e-9 && [0.25, 0.5, 0.75].iter().all(|f| on_other(a + f * (b - a)))
    };
    // Local test: a root with the edge lying on the other face a short step
    // to either side is inside a coincident stretch, whatever ends that
    // stretch (another root, the edge's vertex, or the other face's border),
    // and is dropped. A true run end has the edge leaving on one side.
    let step = 0.25 / EDGE_SAMPLES as f64;
    let before_local = roots.len();
    roots.retain(|root| {
        let (below, above) = (root.0 - step, root.0 + step);
        let interior =
            below >= 0.0 && above <= 1.0 && on_other(below) && on_other(above) && on_other(root.0);
        !interior
    });
    crate::boolean::witness::event_by(
        "trace",
        "coincident_interior_root_dropped",
        before_local.saturating_sub(roots.len()) as u64,
    ); // @witness(trace.coincident_interior_root_dropped)
    let coincident: Vec<bool> = roots
        .iter()
        .zip(roots.iter().skip(1))
        .map(|(left, right)| {
            let (a, b) = (left.0, right.0);
            [0.25, 0.5, 0.75].iter().all(|f| on_other(a + f * (b - a)))
        })
        .collect();
    let head_run = roots
        .first()
        .is_some_and(|first| span_on_other(0.0, first.0));
    let tail_run = roots.last().is_some_and(|last| span_on_other(last.0, 1.0));
    if coincident.iter().any(|&run| run) || head_run || tail_run {
        let before_runs = roots.len();
        let count = roots.len();
        let mut index = 0usize;
        roots.retain(|_| {
            let left_run = if index == 0 {
                head_run
            } else {
                coincident.get(index - 1).copied() == Some(true)
            };
            let right_run = if index + 1 == count {
                tail_run
            } else {
                coincident.get(index).copied() == Some(true)
            };
            index += 1;
            !(left_run && right_run)
        });
        crate::boolean::witness::event_by(
            "trace",
            "coincident_run_interior_dropped",
            before_runs.saturating_sub(roots.len()) as u64,
        ); // @witness(trace.coincident_run_interior_dropped)
    }
    roots
}

/// The sampled Theorem 9.1 test: whether some direction `d` has a consistent
/// non-zero `d·(n_A × n_B)` over both faces' normal grids.
pub fn loop_free<S0, S1>(left: &S0, right: &S1) -> bool
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    loop_free_in_domains(
        left,
        surface_domain_of(left),
        right,
        surface_domain_of(right),
    )
}

fn loop_free_in_domains<S0, S1>(
    left: &S0,
    left_domain: UvDomain,
    right: &S1,
    right_domain: UvDomain,
) -> bool
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let sample = |surface_normals: &[Vector3], other: &[Vector3]| -> bool {
        let mut sum = Vector3::new(0.0, 0.0, 0.0);
        let mut crosses = Vec::new();
        for n0 in surface_normals {
            for n1 in other {
                let cross = n0.cross(*n1);
                sum += cross;
                crosses.push(cross);
            }
        }
        if !sum.magnitude().is_finite() || sum.magnitude() < 1.0e-12 {
            return false;
        }
        let d = sum.normalize();
        crosses
            .iter()
            .all(|cross| cross.magnitude().is_finite() && d.dot(*cross) > 1.0e-9)
    };
    let grid = |domain: UvDomain, surface: &dyn Fn([f64; 2]) -> Vector3| {
        let mut out = Vec::with_capacity(LOOP_FREE_GRID * LOOP_FREE_GRID);
        for i in 0..LOOP_FREE_GRID {
            for j in 0..LOOP_FREE_GRID {
                let s = (i as f64 + 0.5) / LOOP_FREE_GRID as f64;
                let t = (j as f64 + 0.5) / LOOP_FREE_GRID as f64;
                let n = surface(domain.eval_normalized(s, t));
                let mag = n.magnitude();
                out.push(if mag > 0.0 && mag.is_finite() {
                    n / mag
                } else {
                    n
                });
            }
        }
        out
    };
    let left_normals = grid(left_domain, &|uv| normal(left, uv));
    let right_normals = grid(right_domain, &|uv| normal(right, uv));
    sample(&left_normals, &right_normals)
}

/// An interior start point found by the parameter sweep.
#[derive(Clone, Copy, Debug)]
pub struct InteriorSeed {
    /// The parameter on the left surface.
    pub uv_left: [f64; 2],
    /// The parameter on the right surface.
    pub uv_right: [f64; 2],
    /// The model point.
    pub model: [f64; 3],
    /// The residual.
    pub residual: f64,
}

/// Finds interior points of `Z_AB` for a pair whose loop-free test failed.
///
/// The parameter `u` of the left surface is subdivided into
/// [`INTERIOR_SAMPLES`] intervals; for each interval three hints solve the 3×3
/// system `F(u, v, s, t) = 0` in `(v, s, t)`. Points strictly inside both
/// trims are kept, deduplicated by parameter proximity. The fixed functional
/// used to order the interior start set is `a = (1, 1, 1, 1)`; the points are
/// where the swept curve is extremal in `a`, and every returned point is a
/// valid `FloatDecided` start.
pub fn interior_seeds<S0, S1>(
    left: &S0,
    right: &S1,
    inside_left: impl Fn([f64; 2]) -> bool,
    inside_right: impl Fn([f64; 2]) -> bool,
    project_right: impl Fn(Point3) -> Option<[f64; 2]>,
    tau_in: f64,
) -> Vec<InteriorSeed>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let left_domain = surface_domain_of(left);
    let right_domain = surface_domain_of(right);
    let mut found: Vec<InteriorSeed> = Vec::new();
    for u_index in 0..=INTERIOR_SAMPLES {
        let u_norm = (u_index as f64 / INTERIOR_SAMPLES as f64).clamp(0.02, 0.98);
        let u = left_domain.eval_normalized(u_norm, 0.5)[0];
        for v_norm in [0.5_f64, 0.25, 0.75] {
            let v_hint = left_domain.eval_normalized(u_norm, v_norm)[1];
            let Some(point) = surface_point(left, [u, v_hint]) else {
                continue;
            };
            let Some(right_uv) = project_right(point) else {
                continue;
            };
            let function = move |q: Vector3| {
                let v = q.x;
                let s = q.y;
                let t = q.z;
                let (lp, _, lv) = surf_ders1(left, u, v);
                let (rp, ru, rv) = surf_ders1(right, s, t);
                CalcOutput {
                    value: lp - rp,
                    derivation: Matrix3::from_cols(lv, -ru, -rv),
                }
            };
            let hint = Vector3::new(v_hint, right_uv[0], right_uv[1]);
            let Ok(solved) = newton::solve(function, hint, ROOT_NEWTON_TRIALS) else {
                continue;
            };
            let uv_left = [u, solved.x];
            let uv_right = [solved.y, solved.z];
            if !uv_left[1].is_finite() || !inside_left(uv_left) || !inside_right(uv_right) {
                continue;
            }
            let Some(point) = surface_point(left, uv_left) else {
                continue;
            };
            if left_domain.distance_to_boundary(uv_left) < 1.0e-7
                || right_domain.distance_to_boundary(uv_right) < 1.0e-7
            {
                continue;
            }
            let Some(other_point) = surface_point(right, uv_right) else {
                continue;
            };
            let residual = distance(point, other_point);
            if !residual.is_finite() || residual > tau_in {
                continue;
            }
            let duplicate = found.iter().any(|existing| {
                distance(point3(existing.model), point) <= tau_in
                    && (existing.uv_left[0] - uv_left[0]).abs() <= 1.0e-6
                    && (existing.uv_left[1] - uv_left[1]).abs() <= 1.0e-6
            });
            if !duplicate {
                found.push(InteriorSeed {
                    uv_left,
                    uv_right,
                    model: [point.x, point.y, point.z],
                    residual,
                });
            }
        }
    }
    found
}

/// The uv distance from a point to a segment.
fn segment_distance_uv(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let length2 = ab[0] * ab[0] + ab[1] * ab[1];
    let raw = if length2 > 0.0 {
        (((point[0] - a[0]) * ab[0]) + ((point[1] - a[1]) * ab[1])) / length2
    } else {
        0.0
    };
    let t = raw.clamp(0.0, 1.0);
    let nearest = [a[0] + t * ab[0], a[1] + t * ab[1]];
    ((point[0] - nearest[0]).powi(2) + (point[1] - nearest[1]).powi(2)).sqrt()
}

/// The parameter-space tangent of `Z_AB` at one point, from the 3×4 Jacobian.
fn parameter_tangent<S0, S1>(
    left: &S0,
    uv_left: [f64; 2],
    right: &S1,
    uv_right: [f64; 2],
) -> Option<[f64; 4]>
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let left_u = left.uder(uv_left[0], uv_left[1]);
    let left_v = left.vder(uv_left[0], uv_left[1]);
    let right_u = right.uder(uv_right[0], uv_right[1]);
    let right_v = right.vder(uv_right[0], uv_right[1]);
    let rows = [
        [left_u.x, left_v.x, -right_u.x, -right_v.x],
        [left_u.y, left_v.y, -right_u.y, -right_v.y],
        [left_u.z, left_v.z, -right_u.z, -right_v.z],
    ];
    let m = null4(rows);
    let magnitude = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2] + m[3] * m[3]).sqrt();
    if !magnitude.is_finite() || magnitude < 1.0e-15 {
        return None;
    }
    Some([
        m[0] / magnitude,
        m[1] / magnitude,
        m[2] / magnitude,
        m[3] / magnitude,
    ])
}

/// Chooses the tracing direction that enters both trim domains.
fn direction_into<S0, S1>(
    left: &S0,
    uv_left: [f64; 2],
    right: &S1,
    uv_right: [f64; 2],
    inside_left: impl Fn([f64; 2]) -> bool,
    inside_right: impl Fn([f64; 2]) -> bool,
) -> Vector3
where
    S0: ParametricSurface3D,
    S1: ParametricSurface3D,
{
    let Some(m) = parameter_tangent(left, uv_left, right, uv_right) else {
        let cross = normal(left, uv_left).cross(normal(right, uv_right));
        return if cross.magnitude().is_finite() && cross.magnitude() > 0.0 {
            cross.normalize()
        } else {
            Vector3::new(1.0, 0.0, 0.0)
        };
    };
    let mut best_sign = 1.0_f64;
    let mut best_inside = 0usize;
    for sign in [1.0_f64, -1.0] {
        let probe_left = [
            uv_left[0] + sign * DIRECTION_EPS * m[0],
            uv_left[1] + sign * DIRECTION_EPS * m[1],
        ];
        let probe_right = [
            uv_right[0] + sign * DIRECTION_EPS * m[2],
            uv_right[1] + sign * DIRECTION_EPS * m[3],
        ];
        let count = usize::from(inside_left(probe_left)) + usize::from(inside_right(probe_right));
        if count > best_inside {
            best_inside = count;
            best_sign = sign;
        }
    }
    let left_u = left.uder(uv_left[0], uv_left[1]);
    let left_v = left.vder(uv_left[0], uv_left[1]);
    let mut tangent = left_u * m[0] + left_v * m[1];
    if !tangent.magnitude().is_finite() || tangent.magnitude() < 1.0e-15 {
        let right_u = right.uder(uv_right[0], uv_right[1]);
        let right_v = right.vder(uv_right[0], uv_right[1]);
        tangent = right_u * m[2] + right_v * m[3];
    }
    if !tangent.magnitude().is_finite() || tangent.magnitude() < 1.0e-15 {
        return Vector3::new(1.0, 0.0, 0.0);
    }
    tangent.normalize() * best_sign
}

#[derive(Clone)]
struct FaceData {
    surface: Option<SharedSurface>,
    domain: UvDomain,
    trim: Option<FaceTrim>,
    /// The authored loop vertex indices, in loop order.
    loop_vertices: Vec<usize>,
    /// The uv of each loop vertex, in the same order.
    loop_uv: Vec<[f64; 2]>,
    /// The uv each loop side starts at (`loop_uv`, except a collapsed side's
    /// pole, which the next side leaves at its departure parameter).
    side_start_uv: Vec<[f64; 2]>,
}

impl FaceData {
    fn inside(&self) -> impl Fn([f64; 2]) -> bool + '_ {
        // The closed trim (default): a point on a trim side belongs to the
        // face; the strict parity test decided it by its last bit.
        let domain = self.domain;
        move |uv| match self.trim.as_ref() {
            Some(trim) => trim.contains_closed(uv),
            None => domain.contains(uv),
        }
    }

    /// Whether `uv` lies on the authored edge between vertices `lo` and `hi` in
    /// this face's own parameterization.
    fn uv_on_authored_edge(&self, lo: usize, hi: usize, uv: [f64; 2]) -> bool {
        let count = self.loop_vertices.len();
        if count == 0 || self.loop_uv.len() != count || self.side_start_uv.len() != count {
            return false;
        }
        let uv_span = (self.domain.u[1] - self.domain.u[0])
            .abs()
            .max((self.domain.v[1] - self.domain.v[0]).abs());
        let uv_tol = super::incidence::exact_uv_for_span(uv_span);
        for (((&from, to), &start_uv), next_uv) in self
            .loop_vertices
            .iter()
            .zip(self.loop_vertices.iter().copied().cycle().skip(1))
            .zip(self.side_start_uv.iter())
            .zip(self.loop_uv.iter().copied().cycle().skip(1))
        {
            let named = (from == lo && to == hi) || (from == hi && to == lo);
            if named && segment_distance_uv(uv, start_uv, next_uv) <= uv_tol {
                return true;
            }
        }
        false
    }

    fn project(&self) -> impl Fn(Point3) -> Option<[f64; 2]> + '_ {
        move |point| {
            let surface = self.surface.as_ref()?;
            let grid = surface.cached_presearch(|| PresearchGrid::new(presearch_grid(surface)));
            let hint = grid.nearest(point);
            surface
                .nurbs()
                .search_nearest_parameter(point, Some(hint), 20)
                .map(|(u, v)| [u, v])
        }
    }

    fn project_hinted(&self) -> impl Fn(Point3, Option<SeedHint>) -> Option<[f64; 2]> + '_ {
        let timing = crate::boolean::diag::on("LOOK_STAGE_TIMING");
        let domain = self.domain;
        let u_span = (domain.u[1] - domain.u[0]).abs();
        let v_span = (domain.v[1] - domain.v[0]).abs();
        move |point, warm| {
            let surface = self.surface.as_ref()?;
            if surface.is_planar_fast() {
                return surface
                    .search_nearest_parameter(point, None, 1)
                    .map(|(u, v)| [u, v]);
            }
            if let Some((prev_uv, prev_dist, step_chord)) = warm {
                if let Some((u, v)) =
                    surface.search_nearest_parameter(point, Some((prev_uv[0], prev_uv[1])), 10)
                {
                    let uv = [u, v];
                    if u.is_finite()
                        && v.is_finite()
                        && (domain.u[0] - 1.0e-3 * u_span..=domain.u[1] + 1.0e-3 * u_span)
                            .contains(&u)
                        && (domain.v[0] - 1.0e-3 * v_span..=domain.v[1] + 1.0e-3 * v_span)
                            .contains(&v)
                    {
                        if let Some(q) = surface_point(surface, uv) {
                            let surf_span = super::incidence::local_span(&[
                                surface.bbox()[0],
                                surface.bbox()[1],
                            ]);
                            let warm_slack = 1.0e-4 * surf_span; // H-3: dimensionless surface span fraction
                            let d_warm = distance(point, q);
                            if d_warm <= 2.0e-2 * surf_span
                                && d_warm <= prev_dist + step_chord + warm_slack
                            {
                                return Some(uv);
                            }
                        }
                    }
                }
            }
            let grid = surface.cached_presearch(|| PresearchGrid::new(presearch_grid(surface)));
            let presearch_started = timing.then(std::time::Instant::now);
            let hint = grid.nearest(point);
            if let Some(started) = presearch_started {
                roots_profile::add(
                    &roots_profile::PRESEARCH_NS,
                    started.elapsed().as_nanos() as u64,
                );
            }
            surface
                .search_nearest_parameter(point, Some(hint), 20)
                .map(|(u, v)| [u, v])
        }
    }
}

/// Intersect a linear UV restriction with a face's trim. A convex, hole-free
/// trim clips by half-planes; any other trim clips by
/// [`clip_segment_to_trim`].
fn clip_contact_ruling(face: &FaceData, uv: [[f64; 2]; 2], range: &mut [f64; 2]) -> Option<()> {
    let trim = face.trim.as_ref()?;
    if trim.polygon.len() < 3 {
        return None;
    }
    let edges = trim.polygon.iter().zip(trim.polygon.iter().cycle().skip(1));
    let area: f64 = edges.clone().map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum();
    if area == 0.0 || !area.is_finite() {
        return None;
    }
    let convex = edges.clone().all(|(a, b)| {
        trim.polygon.iter().all(|&p| {
            area.signum() * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]))
                >= -64.0 * f64::EPSILON
        })
    });
    if !convex || !trim.holes.is_empty() {
        return clip_segment_to_trim(&trim.polygon, &trim.holes, uv, range);
    }
    for (a, b) in edges {
        let side = |p: [f64; 2]| {
            area.signum() * ((b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]))
        };
        if trim.polygon.iter().any(|&p| side(p) < -64.0 * f64::EPSILON) {
            return None;
        }
        let [start, end] = uv.map(side);
        let eps = 64.0 * f64::EPSILON;
        if start < -eps && end < -eps {
            return None;
        }
        if start < -eps {
            range[0] = range[0].max(start / (start - end));
        } else if end < -eps {
            range[1] = range[1].min(start / (start - end));
        }
    }
    (range[0] < range[1]).then_some(())
}

/// Restricts `range`, a parameter interval of the segment `uv[0] -> uv[1]`, to
/// the part inside a closed trim (outer `polygon`, `holes`), when that part is
/// one interval. The segment is cut at every crossing with a trim side; each
/// piece is inside when its midpoint lies on a side or has odd crossing
/// parity. A ruling that leaves the face and comes back is two contacts, which
/// one interval cannot carry, so it gives `None`.
fn clip_segment_to_trim(
    polygon: &[[f64; 2]],
    holes: &[Vec<[f64; 2]>],
    uv: [[f64; 2]; 2],
    range: &mut [f64; 2],
) -> Option<()> {
    let loops = || std::iter::once(polygon).chain(holes.iter().map(Vec::as_slice));
    let sides = || {
        loops().flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(&a, &b)| (a, b))
        })
    };
    let scale = loops()
        .flatten()
        .chain(uv.iter())
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let tol = 64.0 * f64::EPSILON * scale;
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let (p, d) = (uv[0], sub(uv[1], uv[0]));
    let dd = d[0] * d[0] + d[1] * d[1];
    if !(dd.is_finite() && dd > 0.0) {
        return None;
    }
    let at = |t: f64| [p[0] + t * d[0], p[1] + t * d[1]];
    let on_side = |q: [f64; 2]| {
        sides().any(|(a, b)| {
            let e = sub(b, a);
            let ee = e[0] * e[0] + e[1] * e[1];
            if ee == 0.0 {
                return sub(q, a).iter().all(|c| c.abs() <= tol);
            }
            let s = ((q[0] - a[0]) * e[0] + (q[1] - a[1]) * e[1]) / ee;
            (-tol..=1.0 + tol).contains(&s) && cross(e, sub(q, a)).abs() <= tol * ee.sqrt()
        })
    };
    let odd = |q: [f64; 2]| {
        sides().fold(false, |odd, (a, b)| {
            if (a[1] > q[1]) != (b[1] > q[1])
                && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
            {
                !odd
            } else {
                odd
            }
        })
    };
    let mut cuts = vec![range[0], range[1]];
    for (a, b) in sides() {
        let e = sub(b, a);
        let denom = cross(d, e);
        let w = sub(a, p);
        if denom.abs() > tol * (dd * (e[0] * e[0] + e[1] * e[1])).sqrt() {
            let t = cross(w, e) / denom;
            let s = cross(w, d) / denom;
            if (0.0..=1.0).contains(&s) {
                cuts.push(t);
            }
        } else {
            // Parallel: a collinear side bounds the segment at its ends.
            cuts.push((w[0] * d[0] + w[1] * d[1]) / dd);
            let wb = sub(b, p);
            cuts.push((wb[0] * d[0] + wb[1] * d[1]) / dd);
        }
    }
    cuts.retain(|t| t.is_finite() && (range[0]..=range[1]).contains(t));
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() <= f64::EPSILON);
    let mut span: Option<[f64; 2]> = None;
    let mut closed = false;
    for (&t0, &t1) in cuts.iter().zip(cuts.iter().skip(1)) {
        let mid = at(0.5 * (t0 + t1));
        if on_side(mid) || odd(mid) {
            match &mut span {
                None => span = Some([t0, t1]),
                Some(s) if !closed => s[1] = t1,
                Some(_) => return None,
            }
        } else if span.is_some() {
            closed = true;
        }
    }
    let [lo, hi] = span?;
    *range = [lo, hi];
    (lo < hi).then_some(())
}

/// Clips the segment `uv[0] -> uv[1]` (restricted to `range`) against a closed
/// trim (outer `polygon` + `holes`) and returns ALL valid parameter intervals
/// `[t0, t1]` lying inside or on the trim boundary.
fn clip_segment_to_trim_intervals(
    polygon: &[[f64; 2]],
    holes: &[Vec<[f64; 2]>],
    uv: [[f64; 2]; 2],
    range: [f64; 2],
) -> Vec<[f64; 2]> {
    let loops = || std::iter::once(polygon).chain(holes.iter().map(Vec::as_slice));
    let sides = || {
        loops().flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(&a, &b)| (a, b))
        })
    };
    let scale = loops()
        .flatten()
        .chain(uv.iter())
        .fold(1.0_f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
    let tol = 1.0e-9 * scale;
    let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let (p, d) = (uv[0], sub(uv[1], uv[0]));
    let dd = d[0] * d[0] + d[1] * d[1];
    if !(dd.is_finite() && dd > 0.0) || !range[0].lt(&range[1]) {
        return Vec::new();
    }
    let at = |t: f64| [p[0] + t * d[0], p[1] + t * d[1]];
    let on_side = |q: [f64; 2]| {
        sides().any(|(a, b)| {
            let e = sub(b, a);
            let ee = e[0] * e[0] + e[1] * e[1];
            if ee == 0.0 {
                return sub(q, a).iter().all(|c| c.abs() <= tol);
            }
            let s = ((q[0] - a[0]) * e[0] + (q[1] - a[1]) * e[1]) / ee;
            (-tol..=1.0 + tol).contains(&s) && cross(e, sub(q, a)).abs() <= tol * ee.sqrt()
        })
    };
    let odd = |q: [f64; 2]| {
        sides().fold(false, |odd, (a, b)| {
            if (a[1] > q[1]) != (b[1] > q[1])
                && q[0] < a[0] + (q[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
            {
                !odd
            } else {
                odd
            }
        })
    };
    let mut cuts = vec![range[0], range[1]];
    for (a, b) in sides() {
        let e = sub(b, a);
        let denom = cross(d, e);
        let w = sub(a, p);
        if denom.abs() > tol * (dd * (e[0] * e[0] + e[1] * e[1])).sqrt() {
            let t = cross(w, e) / denom;
            let s = cross(w, d) / denom;
            if (-tol..=1.0 + tol).contains(&s) {
                cuts.push(t);
            }
        } else {
            cuts.push((w[0] * d[0] + w[1] * d[1]) / dd);
            let wb = sub(b, p);
            cuts.push((wb[0] * d[0] + wb[1] * d[1]) / dd);
        }
    }
    cuts.retain(|t| t.is_finite() && ((range[0] - tol)..=(range[1] + tol)).contains(t));
    for t in &mut cuts {
        *t = t.clamp(range[0], range[1]);
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|x, y| (*x - *y).abs() <= 1.0e-12);
    let mut intervals: Vec<[f64; 2]> = Vec::new();
    for (&t0, &t1) in cuts.iter().zip(cuts.iter().skip(1)) {
        if t1 - t0 <= 1.0e-12 {
            continue;
        }
        let mid = at(0.5 * (t0 + t1));
        if on_side(mid) || odd(mid) {
            if let Some(last) = intervals
                .last_mut()
                .filter(|s| (t0 - s[1]).abs() <= 1.0e-12)
            {
                last[1] = t1;
            } else {
                intervals.push([t0, t1]);
            }
        }
    }
    intervals
}

/// Clips a ruling segment `uv[0] -> uv[1]` to all valid parameter intervals
/// inside `face`'s trim (or `[0, 1]` when untrimmed).
fn clip_contact_ruling_intervals(face: &FaceData, uv: [[f64; 2]; 2]) -> Vec<[f64; 2]> {
    let Some(trim) = face.trim.as_ref() else {
        return vec![[0.0, 1.0]];
    };
    if trim.polygon.len() < 3 {
        return Vec::new();
    }
    clip_segment_to_trim_intervals(&trim.polygon, &trim.holes, uv, [0.0, 1.0])
}

/// Polishes a surface UV projection to machine precision using 2x2 Gauss-Newton
/// steps on `surface.eval_ders1` (counteracting `search_nearest_parameter`'s
/// 1e-6 stopping tolerance on curved and non-affine planar patches).
fn refine_uv_projection(surface: &SharedSurface, pt: Point3, mut uv: [f64; 2]) -> [f64; 2] {
    if surface.is_planar_fast() {
        return uv;
    }
    for _ in 0..6 {
        let (s, du, dv) = surface.eval_ders1(uv[0], uv[1]);
        let r = pt - s;
        let a00 = du.dot(du);
        let a01 = du.dot(dv);
        let a11 = dv.dot(dv);
        let det = a00 * a11 - a01 * a01;
        if !(det.is_finite() && det.abs() > 1.0e-30) {
            break;
        }
        let b0 = r.dot(du);
        let b1 = r.dot(dv);
        let step_u = (a11 * b0 - a01 * b1) / det;
        let step_v = (a00 * b1 - a01 * b0) / det;
        if !(step_u.is_finite() && step_v.is_finite()) {
            break;
        }
        uv[0] += step_u;
        uv[1] += step_v;
        if step_u.abs().max(step_v.abs()) <= 1.0e-14 {
            break;
        }
    }
    uv
}

/// Whether a cubic Bernstein polynomial with a double root at `t` has its
/// third root inside `[0, 1]` and apart from `t`. In power form
/// `A t^3 + B t^2 + C t + D` the roots sum to `-B / A`, so the third is
/// `-B / A - 2 t`. A leading coefficient within `16 * band` of zero leaves
/// a quadratic whose double root is both of its roots.
fn cubic_crosses_beyond_double_root(c: [f64; 4], t: f64, band: f64) -> bool {
    let a = -c[0] + 3.0 * c[1] - 3.0 * c[2] + c[3];
    let b = 3.0 * c[0] - 6.0 * c[1] + 3.0 * c[2];
    let t_snap = super::incidence::exact_uv_for_span(1.0);
    const ROOT_SEP_TOL: f64 = 1.0e-12; // H-3: dimensionless cubic parameter separation in [0, 1]
    if a.abs() <= 16.0 * band {
        return false;
    }
    let third = -b / a - 2.0 * t;
    (-t_snap..=1.0 + t_snap).contains(&third) && (third - t).abs() > ROOT_SEP_TOL
}

/// Find a common double root of the plane equation on every control line of
/// a patch that is quadratic or cubic in one direction. The coefficients on a
/// line are the signed homogeneous distances of its controls. A double root at
/// the same parameter on every line puts the whole iso-line on the plane with
/// matching normals: a ruling of a ruled patch, or a circle of a biquadratic
/// torus band. It gives a contact independently of the outcome of
/// intersection marching.
fn ruled_tangent_sample(plane: &FaceData, curved: &FaceData) -> Option<TangentSample> {
    let flat = plane.surface.as_ref()?;
    let patch = curved.surface.as_ref()?;
    if !flat.is_planar()
        || patch.is_planar()
        || !patch.is_single_span_fast()
        || !patch.domain().is_unit()
    {
        return None;
    }
    let (origin, normal, flat_scale) = flat.plane()?;
    let controls = patch.control_points();
    let (rows, cols) = (controls.len(), controls.first()?.len());
    let span = super::incidence::current_model_extent().unwrap_or_else(|| {
        let fb = flat.bbox();
        let pb = patch.bbox();
        super::incidence::local_span(&[fb[0], fb[1], pb[0], pb[1]]).min(flat_scale)
    });
    let coord_scale = flat_scale.max(origin[0].abs().max(origin[1].abs()).max(origin[2].abs()));
    let distance_band = super::incidence::coplanar_band_with_mag(span, coord_scale);
    // The Bernstein coefficients of the plane distance on one control line
    // along the curved direction (degree 2 or 3), and their tolerance band.
    let line = |quadratic_u: bool, side: usize, degree: usize| -> Option<([f64; 4], f64)> {
        let mut distances = [0.0; 4];
        let mut max_weight = 0.0_f64;
        for (i, d) in distances.iter_mut().enumerate().take(degree + 1) {
            let h = if quadratic_u {
                *controls.get(i)?.get(side)?
            } else {
                *controls.get(side)?.get(i)?
            };
            if !(h.w.is_finite() && h.w > 0.0) {
                return None;
            }
            max_weight = max_weight.max(h.w);
            *d = normal[0] * (h.x - h.w * origin[0])
                + normal[1] * (h.y - h.w * origin[1])
                + normal[2] * (h.z - h.w * origin[2]);
        }
        Some((distances, distance_band * max_weight))
    };
    // Value, first and second derivative of a Bernstein polynomial at `t`
    // (degree 2: the derivative is halved, as the quadratic test always was).
    let jet = |c: [f64; 4], degree: usize, t: f64| -> [f64; 3] {
        let s = 1.0 - t;
        if degree == 2 {
            let [a, b, c, _] = c;
            [
                s * (s * a + t * b) + t * (s * b + t * c),
                s * (b - a) + t * (c - b),
                a - 2.0 * b + c,
            ]
        } else {
            let e = [c[1] - c[0], c[2] - c[1], c[3] - c[2]];
            [
                s * s * s * c[0]
                    + 3.0 * s * s * t * c[1]
                    + 3.0 * s * t * t * c[2]
                    + t * t * t * c[3],
                s * s * e[0] + 2.0 * s * t * e[1] + t * t * e[2],
                s * (e[1] - e[0]) + t * (e[2] - e[1]),
            ]
        }
    };
    let common_root = |quadratic_u: bool| -> Option<f64> {
        let (count, degree) = match (quadratic_u, rows, cols) {
            (true, r @ (3 | 4), n) | (false, n, r @ (3 | 4)) if n >= 2 => (n, r - 1),
            _ => return None,
        };
        let (first, band) = line(quadratic_u, 0, degree)?;
        // A contact on the patch boundary rounds to just outside [0, 1]; it is
        // on the side by the trace's one root-on-side rule, and the value and
        // slope checks below still decide whether it is a root.
        let t_snap = super::incidence::exact_uv_for_span(1.0);
        let snap = |t: f64| {
            if (-t_snap..0.0).contains(&t) {
                0.0
            } else if t > 1.0 && t <= 1.0 + t_snap {
                1.0
            } else {
                t
            }
        };
        let t = if degree == 2 {
            let [a, b, c, _] = first;
            let second = a - 2.0 * b + c;
            if second.abs() <= 16.0 * band {
                return None;
            }
            snap((a - b) / second)
        } else {
            // A double root is a root of the derivative, a quadratic in t.
            let e = [
                first[1] - first[0],
                first[2] - first[1],
                first[3] - first[2],
            ];
            let (qa, qb, qc) = (e[0] - 2.0 * e[1] + e[2], 2.0 * (e[1] - e[0]), e[0]);
            let roots: Vec<f64> = if qa.abs() <= 16.0 * band {
                if qb.abs() <= 16.0 * band {
                    Vec::new()
                } else {
                    vec![-qc / qb]
                }
            } else {
                let disc = qb * qb - 4.0 * qa * qc;
                if disc < 0.0 {
                    Vec::new()
                } else {
                    let r = disc.sqrt();
                    vec![(-qb - r) / (2.0 * qa), (-qb + r) / (2.0 * qa)]
                }
            };
            roots
                .into_iter()
                .map(snap)
                .filter(|t| (0.0..=1.0).contains(t))
                .min_by(|x, y| {
                    jet(first, 3, *x)[0]
                        .abs()
                        .total_cmp(&jet(first, 3, *y)[0].abs())
                })?
        };
        if !(0.0..=1.0).contains(&t) {
            return None;
        }
        let convexity = jet(first, degree, t)[2];
        if convexity.abs() <= 16.0 * band {
            return None;
        }
        for side in 0..count {
            let (c, band) = line(quadratic_u, side, degree)?;
            let [value, slope, curvature] = jet(c, degree, t);
            if curvature * convexity.signum() <= 16.0 * band
                || value.abs() > band
                || slope.abs() > band
            {
                return None;
            }
            // A cubic touching the plane at `t` may still cross it at its
            // third root: then the plane is not only a contact and the pair
            // must be traced.
            if degree == 3 && cubic_crosses_beyond_double_root(c, t, band) {
                crate::boolean::witness::event("trace", "tangent_line_also_crosses"); // @witness(trace.tangent_line_also_crosses)
                return None;
            }
        }
        Some(t)
    };
    let (quadratic_u, t) = common_root(true)
        .map(|t| (true, t))
        .or_else(|| common_root(false).map(|t| (false, t)))?;
    let ruling_uv = |v: f64| if quadratic_u { [t, v] } else { [v, t] };
    let project = plane.project();
    let project_exact =
        |pt: Point3| -> Option<[f64; 2]> { Some(refine_uv_projection(flat, pt, project(pt)?)) };
    let interval = (|| {
        let patch_uv = [0.0, 1.0].map(ruling_uv);
        let mut range = [0.0, 1.0];
        clip_contact_ruling(curved, patch_uv, &mut range)?;
        // Two control lines of equal weights make the contact affine in both
        // charts, with one common line parameter: clip it in the plane chart.
        let affine = match (quadratic_u, rows, cols) {
            (true, 3 | 4, 2) => controls
                .iter()
                .all(|row| matches!(row.as_slice(), [p0, p1] if p0.w == p1.w)),
            (false, 2, 3 | 4) => matches!(
                controls.as_slice(),
                [r0, r1] if r0.iter().zip(r1.iter()).all(|(a, b)| a.w == b.w)
            ),
            _ => false,
        };
        if flat.is_affine_planar() && affine {
            let plane_uv = [
                project_exact(surface_point(patch, patch_uv[0])?)?,
                project_exact(surface_point(patch, patch_uv[1])?)?,
            ];
            clip_contact_ruling(plane, plane_uv, &mut range)?;
            return Some([plane_uv, patch_uv].map(|[a, b]| {
                range.map(|v| [a[0] + v * (b[0] - a[0]), a[1] + v * (b[1] - a[1])])
            }));
        }
        // Non-affine planar face (e.g. an exact rational O-grid disk cap petal)
        // or non-uniformly weighted ruling: clip the 1D ruling parameter `v`
        // directly against the planar face's trimmed domain and bisect the
        // entry/exit transitions.
        let inside = plane.inside();
        let in_plane = |v: f64| -> Option<[f64; 2]> {
            let pt = surface_point(patch, ruling_uv(v))?;
            let uv = project_exact(pt)?;
            if !inside(uv) {
                return None;
            }
            let flat_pt = surface_point(flat, uv)?;
            (distance(pt, flat_pt) <= distance_band).then_some(uv)
        };
        const SAMPLES: usize = 64;
        let sample_v = |k: usize| range[0] + (range[1] - range[0]) * k as f64 / SAMPLES as f64;
        let mut first_in: Option<usize> = None;
        let mut last_in: Option<usize> = None;
        let mut saw_gap = false;
        for k in 0..=SAMPLES {
            if in_plane(sample_v(k)).is_some() {
                if first_in.is_none() {
                    first_in = Some(k);
                } else if saw_gap {
                    return None;
                }
                last_in = Some(k);
            } else if first_in.is_some() {
                saw_gap = true;
            }
        }
        let (k0, k1) = (first_in?, last_in?);
        let mut v_lo = sample_v(k0);
        if k0 > 0 {
            let mut out_v = sample_v(k0 - 1);
            let mut in_v = v_lo;
            for _ in 0..44 {
                let mid = 0.5 * (out_v + in_v);
                if in_plane(mid).is_some() {
                    in_v = mid;
                } else {
                    out_v = mid;
                }
            }
            v_lo = in_v;
        }
        let mut v_hi = sample_v(k1);
        if k1 < SAMPLES {
            let mut in_v = v_hi;
            let mut out_v = sample_v(k1 + 1);
            for _ in 0..44 {
                let mid = 0.5 * (in_v + out_v);
                if in_plane(mid).is_some() {
                    in_v = mid;
                } else {
                    out_v = mid;
                }
            }
            v_hi = in_v;
        }
        if !v_hi.gt(&v_lo) {
            return None;
        }
        let uv_lo = in_plane(v_lo)?;
        let uv_hi = in_plane(v_hi)?;
        let _ = in_plane(0.5 * (v_lo + v_hi))?;
        Some([[uv_lo, uv_hi], [ruling_uv(v_lo), ruling_uv(v_hi)]])
    })();
    let on_patch = interval.map_or_else(
        || ruling_uv(0.5),
        |[_, [a, b]]| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5],
    );
    let (point, du, dv) = patch.eval_ders1(on_patch[0], on_patch[1]);
    let on_plane = project_exact(point)?;
    if !curved.inside()(on_patch) || !plane.inside()(on_plane) {
        return None;
    }
    let gap = distance(point, surface_point(flat, on_plane)?);
    let patch_normal = du.cross(dv);
    let plane_normal = Vector3::new(normal[0], normal[1], normal[2]);
    let normal_sine = patch_normal.cross(plane_normal).magnitude() / patch_normal.magnitude();
    (gap <= distance_band && normal_sine <= 1.0e-9).then_some(TangentSample {
        uv: [on_plane, on_patch],
        interval,
        gap,
        normal_sine,
        grade: truck_epistemics::P2Grade::FloatDecided,
    })
}

/// A straight contact shared by two ruled patches: a ruling of `first` that
/// lies on `second` with parallel normals (a cylinder touching a bore, two
/// blends of one radius). The ruling is located by minimising the gap of its
/// midpoint over the curved parameter. It is admitted only when its clipped
/// ends and its midpoint lie on `second`, their projections lie on one ruling
/// of `second`, and the normals agree; the sample is float-decided.
/// Order-two contact between two ruled quadratic patches with a common ruling
/// direction (parallel cylinders, fillets, swept arcs).
///
/// Formulated via a canonical shared line support `L(s) = p + s * d` with
/// independently restricted trimmed domains `D_A` and `D_B`, intersecting to
/// `D_contact = D_A ∩ D_B`. This is symmetric in `(first, second)` and handles
/// partial axial overlap, full containment, seam-aligned tangencies, and holed
/// trims uniformly.
fn ruled_pair_tangent_sample(first: &FaceData, second: &FaceData) -> Option<TangentSample> {
    let a = first.surface.as_ref()?;
    let b = second.surface.as_ref()?;
    // The quadratic direction of a ruled quadratic patch whose rulings are
    // affine (equal weights along each ruling): `true` for u.
    let ruled = |s: &SharedSurface| -> Option<bool> {
        if s.is_planar() || !s.is_single_span_fast() || !s.domain().is_unit() {
            return None;
        }
        let c = s.control_points();
        match (c.len(), c.first()?.len()) {
            (3, 2)
                if c.iter()
                    .all(|row| matches!(row.as_slice(), [p0, p1] if p0.w == p1.w)) =>
            {
                Some(true)
            }
            (2, 3)
                if matches!(
                    c.as_slice(),
                    [r0, r1] if r0.iter().zip(r1.iter()).all(|(x, y)| x.w == y.w)
                ) =>
            {
                Some(false)
            }
            _ => None,
        }
    };
    let trace = crate::boolean::diag::on("LOOK_PAIR_TANGENT_TRACE");
    let reject = |why: &str| {
        if trace {
            eprintln!("PAIRTAN reject {why}");
        }
    };
    let (Some(quadratic_a), Some(quadratic_b)) = (ruled(a), ruled(b)) else {
        return None;
    };
    let uv_a = |t: f64, v: f64| if quadratic_a { [t, v] } else { [v, t] };
    let uv_b = |t: f64, v: f64| if quadratic_b { [t, v] } else { [v, t] };
    // Necessary conditions first: the control boxes meet, and every control
    // ruling of both patches has one direction.
    let ([alo, ahi], [blo, bhi]) = (a.bbox(), b.bbox());
    let coord_scale = alo
        .iter()
        .chain(&ahi)
        .chain(&blo)
        .chain(&bhi)
        .fold(0.0_f64, |acc, value| acc.max(value.abs()));
    let span = super::incidence::current_model_extent()
        .unwrap_or_else(|| super::incidence::local_span(&[alo, ahi, blo, bhi]));
    let band = super::incidence::ArithmeticBound::of_magnitude(coord_scale).as_f64();
    let contact_band = super::incidence::coplanar_band_with_mag(span, coord_scale);
    if alo
        .iter()
        .zip(&ahi)
        .zip(blo.iter().zip(&bhi))
        .any(|((&al, &ah), (&bl, &bh))| al > bh + band || bl > ah + band)
    {
        return None;
    }
    let directions = |s: &SharedSurface, quadratic_u: bool| -> Vec<Vector3> {
        let c = s.control_points();
        let point =
            |h: &truck_base::cgmath64::Vector4| Vector3::new(h.x / h.w, h.y / h.w, h.z / h.w);
        if quadratic_u {
            c.iter()
                .take(3)
                .filter_map(|row| Some(point(row.get(1)?) - point(row.first()?)))
                .collect()
        } else {
            let (Some(r0), Some(r1)) = (c.first(), c.get(1)) else {
                return Vec::new();
            };
            r0.iter()
                .zip(r1.iter())
                .take(3)
                .map(|(h0, h1)| point(h1) - point(h0))
                .collect()
        }
    };
    let rulings: Vec<Vector3> = directions(a, quadratic_a)
        .into_iter()
        .chain(directions(b, quadratic_b))
        .collect();
    let &reference = rulings.first()?;
    let ref_mag = reference.magnitude();
    if !(ref_mag > 0.0 && ref_mag.is_finite()) {
        return None;
    }
    if rulings
        .iter()
        .any(|d| d.cross(reference).magnitude() > 1.0e-9 * d.magnitude() * ref_mag)
    {
        return None;
    }
    let d_hat = reference / ref_mag;
    let seed_dir = if d_hat.x.abs() < 0.9 {
        Vector3::unit_x()
    } else {
        Vector3::unit_y()
    };
    let e1 = d_hat.cross(seed_dir).normalize();
    let e2 = d_hat.cross(e1);

    // Axial span of each patch along `d_hat` to locate the shared overlap
    // slice `s_mid` before section-contact discovery.
    let axial_span = |s: &SharedSurface| -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for row in s.control_points() {
            for h in row {
                let v = Vector3::new(h.x / h.w, h.y / h.w, h.z / h.w).dot(d_hat);
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        (lo, hi)
    };
    let (sa_lo, sa_hi) = axial_span(a);
    let (sb_lo, sb_hi) = axial_span(b);
    let s_ov_lo = sa_lo.max(sb_lo);
    let s_ov_hi = sa_hi.min(sb_hi);
    if s_ov_lo > s_ov_hi + band {
        reject("disjoint axial spans");
        return None;
    }
    let s_mid = 0.5 * (s_ov_lo + s_ov_hi);

    // Snap a near-boundary unit-square parameter onto `[0, 1]`.
    let snap01 = |v: f64| -> Option<f64> {
        if (-1.0e-9..=1.0 + 1.0e-9).contains(&v) {
            Some(v.clamp(0.0, 1.0))
        } else {
            None
        }
    };
    let project_a_raw = first.project();
    let project_b_raw = second.project();
    let project_a_ref =
        |p: Point3| -> Option<[f64; 2]> { Some(refine_uv_projection(a, p, project_a_raw(p)?)) };
    let project_b_ref =
        |p: Point3| -> Option<[f64; 2]> { Some(refine_uv_projection(b, p, project_b_raw(p)?)) };

    // Discover the canonical contact parameters `(t_a, t_b)` on `[0, 1]^2`.
    // For circular cylinders (the common case), compute the exact analytical
    // tangency point from the two section circles: symmetric, machine-exact,
    // and immune to seam-boundary golden-section/bisection stagnation.
    let (t_a, t_b) = if let (Some((ca, ra)), Some((cb, rb))) = (
        circular_section(a, quadratic_a, [e1, e2], span.max(coord_scale)),
        circular_section(b, quadratic_b, [e1, e2], span.max(coord_scale)),
    ) {
        let dx = cb[0] - ca[0];
        let dy = cb[1] - ca[1];
        let between = dx.hypot(dy);
        let coincident = 1.0e3 * band;
        if between <= coincident && (ra - rb).abs() <= coincident {
            return None;
        }
        let ext_def = (between - (ra + rb)).abs();
        let int_def = (between - (ra - rb).abs()).abs();
        let section_tol = super::incidence::IdentityDisplacement::from_span(span)
            .with_arithmetic(super::incidence::ArithmeticBound::of_magnitude(coord_scale));
        if ext_def.min(int_def) > section_tol || !between.gt(&0.0) {
            return None;
        }
        let ux = dx / between;
        let uy = dy / between;
        // Exact 2D contact point in the `(e1, e2)` section plane.
        let p2d = if ext_def <= int_def || ra >= rb {
            [ca[0] + ra * ux, ca[1] + ra * uy]
        } else {
            [cb[0] - rb * ux, cb[1] - rb * uy]
        };
        let p_vec = e1 * p2d[0] + e2 * p2d[1] + d_hat * s_mid;
        let p_mid = Point3::new(p_vec.x, p_vec.y, p_vec.z);
        let qa = project_a_ref(p_mid)?;
        let qb = project_b_ref(p_mid)?;
        let ta = snap01(if quadratic_a { qa[0] } else { qa[1] })?;
        let tb = snap01(if quadratic_b { qb[0] } else { qb[1] })?;
        // Verify the projected points on both patches actually lie at `p_mid`
        // (checks that both patches' angular arcs reach the tangency point).
        let pa = surface_point(
            a,
            uv_a(
                ta,
                (if quadratic_a { qa[1] } else { qa[0] }).clamp(0.0, 1.0),
            ),
        )?;
        let pb = surface_point(
            b,
            uv_b(
                tb,
                (if quadratic_b { qb[1] } else { qb[0] }).clamp(0.0, 1.0),
            ),
        )?;
        if distance(pa, p_mid) > contact_band || distance(pb, p_mid) > contact_band {
            reject(&format!(
                "circular contact off patch arcs da={:e} db={:e}",
                distance(pa, p_mid),
                distance(pb, p_mid)
            ));
            return None;
        }
        (ta, tb)
    } else {
        // General non-circular ruled patch fallback, evaluated at the axial
        // overlap midpoint `s_mid`.
        if circular_sections_cannot_touch(a, quadratic_a, b, quadratic_b, reference) {
            return None;
        }
        let va_mid = if (sa_hi - sa_lo).abs() > 1.0e-15 {
            ((s_mid - sa_lo) / (sa_hi - sa_lo)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let gap_at = |t: f64| -> Option<f64> {
            let p = surface_point(a, uv_a(t, va_mid))?;
            let q = project_b_raw(p)?;
            Some(distance(p, surface_point(b, q)?))
        };
        const SCAN: usize = 64;
        let (mut t, coarse) = (0..=SCAN)
            .filter_map(|k| {
                let t = k as f64 / SCAN as f64;
                gap_at(t).map(|g| (t, g))
            })
            .min_by(|x, y| x.1.total_cmp(&y.1))?;
        let diagonal = ahi
            .iter()
            .zip(&alo)
            .map(|(&hi, &lo)| (hi - lo).powi(2))
            .sum::<f64>()
            .sqrt();
        if coarse > 1.0e-2 * diagonal {
            reject(&format!("coarse gap {coarse:e} diagonal {diagonal:e}"));
            return None;
        }
        let (mut left, mut right) = (
            (t - 1.0 / SCAN as f64).max(0.0),
            (t + 1.0 / SCAN as f64).min(1.0),
        );
        let ratio = 0.5 * (5.0_f64.sqrt() - 1.0);
        for _ in 0..80 {
            let x1 = right - ratio * (right - left);
            let x2 = left + ratio * (right - left);
            if gap_at(x1)? <= gap_at(x2)? {
                right = x2;
            } else {
                left = x1;
            }
        }
        t = 0.5 * (left + right);
        let twist = |t: f64| -> Option<f64> {
            let (p, du, dv) = a.eval_ders1(uv_a(t, va_mid)[0], uv_a(t, va_mid)[1]);
            let q = project_b_ref(p)?;
            let (_, eu, ev) = b.eval_ders1(q[0], q[1]);
            let ruling = if quadratic_a { dv } else { du };
            let (na, nb) = (du.cross(dv), eu.cross(ev));
            Some(na.cross(nb).dot(ruling) / (na.magnitude() * nb.magnitude() * ruling.magnitude()))
        };
        let (mut lo, mut hi) = (
            (t - 1.0 / SCAN as f64).max(0.0),
            (t + 1.0 / SCAN as f64).min(1.0),
        );
        let (mut f_lo, f_hi) = (twist(lo)?, twist(hi)?);
        if f_lo.abs() <= 1.0e-12 && gap_at(lo)? <= band {
            t = lo;
        } else if f_hi.abs() <= 1.0e-12 && gap_at(hi)? <= band {
            t = hi;
        } else if f_lo * f_hi < 0.0 {
            for _ in 0..200 {
                let m = 0.5 * (lo + hi);
                if m == lo || m == hi {
                    break;
                }
                let f_m = twist(m)?;
                if f_m == 0.0 {
                    lo = m;
                    hi = m;
                    break;
                }
                if f_m * f_lo < 0.0 {
                    hi = m;
                } else {
                    lo = m;
                    f_lo = f_m;
                }
            }
            t = 0.5 * (lo + hi);
        }
        let p = surface_point(a, uv_a(t, va_mid))?;
        let qb = project_b_ref(p)?;
        let tb = snap01(if quadratic_b { qb[0] } else { qb[1] })?;
        (snap01(t)?, tb)
    };

    // Map each patch's ruling linearly onto the shared line parameter `s = p · d_hat`,
    // clip independently against each patch's trim (`D_A`, `D_B`), and intersect
    // `D_contact = D_A ∩ D_B`.
    let p_a0 = surface_point(a, uv_a(t_a, 0.0))?;
    let p_a1 = surface_point(a, uv_a(t_a, 1.0))?;
    let p_b0 = surface_point(b, uv_b(t_b, 0.0))?;
    let p_b1 = surface_point(b, uv_b(t_b, 1.0))?;
    let s_a0 = Vector3::new(p_a0.x, p_a0.y, p_a0.z).dot(d_hat);
    let s_a1 = Vector3::new(p_a1.x, p_a1.y, p_a1.z).dot(d_hat);
    let s_b0 = Vector3::new(p_b0.x, p_b0.y, p_b0.z).dot(d_hat);
    let s_b1 = Vector3::new(p_b1.x, p_b1.y, p_b1.z).dot(d_hat);
    let da_len = s_a1 - s_a0;
    let db_len = s_b1 - s_b0;
    const MIN_RULING_RATIO: f64 = 1.0e-12; // H-3: dimensionless ruling-to-span ratio
    if !(da_len.abs() > MIN_RULING_RATIO * span && db_len.abs() > MIN_RULING_RATIO * span) {
        reject("degenerate ruling length");
        return None;
    }
    let to_s_intervals = |raw: Vec<[f64; 2]>, s0: f64, ds: f64| -> Vec<[f64; 2]> {
        raw.into_iter()
            .map(|[u0, u1]| {
                let x0 = s0 + u0 * ds;
                let x1 = s0 + u1 * ds;
                if x0 <= x1 {
                    [x0, x1]
                } else {
                    [x1, x0]
                }
            })
            .collect()
    };
    let d_a = to_s_intervals(
        clip_contact_ruling_intervals(first, [uv_a(t_a, 0.0), uv_a(t_a, 1.0)]),
        s_a0,
        da_len,
    );
    let d_b = to_s_intervals(
        clip_contact_ruling_intervals(second, [uv_b(t_b, 0.0), uv_b(t_b, 1.0)]),
        s_b0,
        db_len,
    );
    let mut d_contact: Vec<[f64; 2]> = Vec::new();
    for &[a0, a1] in &d_a {
        for &[b0, b1] in &d_b {
            let lo = a0.max(b0);
            let hi = a1.min(b1);
            const MIN_OVERLAP_RATIO: f64 = 1.0e-9; // H-3: dimensionless contact-overlap-to-span ratio
            if hi - lo > MIN_OVERLAP_RATIO * span {
                d_contact.push([lo, hi]);
            }
        }
    }
    let Some(&[c_lo, c_hi]) = d_contact.first() else {
        reject("empty contact domain D_A ∩ D_B");
        return None;
    };
    let c_mid = 0.5 * (c_lo + c_hi);
    let va_of = |s: f64| ((s - s_a0) / da_len).clamp(0.0, 1.0);
    let vb_of = |s: f64| ((s - s_b0) / db_len).clamp(0.0, 1.0);
    let a_ends = [uv_a(t_a, va_of(c_lo)), uv_a(t_a, va_of(c_hi))];
    let b_ends = [uv_b(t_b, vb_of(c_lo)), uv_b(t_b, vb_of(c_hi))];
    let a_mid = uv_a(t_a, va_of(c_mid));
    let b_mid = uv_b(t_b, vb_of(c_mid));

    let mut gap = 0.0_f64;
    for (ua, ub) in [
        (a_ends[0], b_ends[0]),
        (a_mid, b_mid),
        (a_ends[1], b_ends[1]),
    ] {
        let pa = surface_point(a, ua)?;
        let pb = surface_point(b, ub)?;
        gap = gap.max(distance(pa, pb));
    }
    if gap > contact_band {
        reject(&format!("gap {gap:e} band {band:e} t_a={t_a} t_b={t_b}"));
        return None;
    }
    // A contact, not a shared area: away from the ruling the surfaces part.
    let va_check = va_of(c_mid);
    let apart = [t_a - 0.25, t_a + 0.25]
        .into_iter()
        .filter(|probe| (0.0..=1.0).contains(probe))
        .filter_map(|probe| {
            let p = surface_point(a, uv_a(probe, va_check))?;
            let q = project_b_raw(p)?;
            Some(distance(p, surface_point(b, q)?))
        })
        .fold(0.0_f64, f64::max);
    if apart <= 1.0e3 * band {
        reject(&format!("surfaces do not part off the ruling ({apart:e})"));
        return None;
    }
    let (_, du, dv) = a.eval_ders1(a_mid[0], a_mid[1]);
    let (_, eu, ev) = b.eval_ders1(b_mid[0], b_mid[1]);
    let (na, nb) = (du.cross(dv), eu.cross(ev));
    let normal_sine = na.cross(nb).magnitude() / (na.magnitude() * nb.magnitude());
    if normal_sine > 1.0e-9 {
        reject(&format!("normal sine {normal_sine:e}"));
        return None;
    }
    Some(TangentSample {
        uv: [a_mid, b_mid],
        interval: Some([a_ends, b_ends]),
        gap,
        normal_sine,
        grade: truck_epistemics::P2Grade::FloatDecided,
    })
}

/// The section of a ruled patch across `ruling`, as a circle in the plane
/// spanned by `e1` and `e2`: the circle through the section's ends and
/// midpoint, admitted only when the quarter points lie on it as well.
fn circular_section(
    s: &SharedSurface,
    quadratic_u: bool,
    [e1, e2]: [Vector3; 2],
    scale: f64,
) -> Option<([f64; 2], f64)> {
    let at = |t: f64| -> Option<[f64; 2]> {
        let p = surface_point(s, if quadratic_u { [t, 0.0] } else { [0.0, t] })?;
        let p = Vector3::new(p.x, p.y, p.z);
        Some([p.dot(e1), p.dot(e2)])
    };
    let (p, q, r) = (at(0.0)?, at(0.5)?, at(1.0)?);
    let (bx, by) = (q[0] - p[0], q[1] - p[1]);
    let (cx, cy) = (r[0] - p[0], r[1] - p[1]);
    let d = 2.0 * (bx * cy - by * cx);
    const MIN_CROSS_REL: f64 = 1.0e-12; // H-3: dimensionless circumcircle determinant guard
    if !d
        .abs()
        .gt(&(MIN_CROSS_REL * (bx * bx + by * by + cx * cx + cy * cy)))
    {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let ux = (cy * b2 - by * c2) / d;
    let uy = (bx * c2 - cx * b2) / d;
    let center = [p[0] + ux, p[1] + uy];
    let radius = (ux * ux + uy * uy).sqrt();
    let on = |x: [f64; 2]| {
        ((x[0] - center[0]).hypot(x[1] - center[1]) - radius).abs() <= 1.0e-10 * scale
    };
    (radius.is_finite() && on(at(0.25)?) && on(at(0.75)?)).then_some((center, radius))
}

/// Whether two ruled patches with the common ruling direction `ruling` both
/// have circular sections that cannot share a contact ruling: circles that
/// neither touch from outside nor from inside, or one circle (two patches of
/// one cylinder are co-surface, not in contact). Circles that cross meet
/// transversally, not along a shared ruling.
fn circular_sections_cannot_touch(
    a: &SharedSurface,
    quadratic_a: bool,
    b: &SharedSurface,
    quadratic_b: bool,
    ruling: Vector3,
) -> bool {
    let d = ruling.normalize();
    let seed = if d.x.abs() < 0.9 {
        Vector3::unit_x()
    } else {
        Vector3::unit_y()
    };
    let e1 = d.cross(seed).normalize();
    let e2 = d.cross(e1);
    let ([alo, ahi], [blo, bhi]) = (a.bbox(), b.bbox());
    let scale = alo
        .iter()
        .chain(&ahi)
        .chain(&blo)
        .chain(&bhi)
        .fold(1.0_f64, |acc, value| acc.max(value.abs()));
    let (Some((ca, ra)), Some((cb, rb))) = (
        circular_section(a, quadratic_a, [e1, e2], scale),
        circular_section(b, quadratic_b, [e1, e2], scale),
    ) else {
        return false;
    };
    let between = (ca[0] - cb[0]).hypot(ca[1] - cb[1]);
    // The trace's own part-off threshold: closer than this, the surfaces
    // are taken as one.
    let coincident = 1.0e3 * 128.0 * f64::EPSILON * scale;
    if between <= coincident && (ra - rb).abs() <= coincident {
        return true;
    }
    let deficit = (between - (ra + rb))
        .abs()
        .min((between - (ra - rb).abs()).abs());
    deficit > 1.0e-6 * scale
}

/// Whether `face` lies strictly on one side of `other`'s surface around
/// `uv`: on two rings of 32 chart points about it (inside the face's trim),
/// every signed distance to `other` along its normal has one sign and
/// exceeds rounding. Too few samples inside the trim, a failed projection
/// or a degenerate normal is "no".
fn face_on_one_side_near(face: &FaceData, uv: [f64; 2], other: &FaceData) -> bool {
    let (Some(surface), Some(partner)) = (face.surface.as_ref(), other.surface.as_ref()) else {
        return false;
    };
    let inside = face.inside();
    let project = other.project();
    let span = (face.domain.u[1] - face.domain.u[0])
        .abs()
        .max((face.domain.v[1] - face.domain.v[0]).abs());
    let Some(centre) = surface_point(surface, uv) else {
        return false;
    };
    let (mut positive, mut negative, mut on_surface) = (0usize, 0usize, 0usize);
    for radius in [1.0e-3, 1.0e-2] {
        for k in 0..32 {
            let angle = k as f64 * std::f64::consts::TAU / 32.0;
            let at = [
                uv[0] + radius * span * angle.cos(),
                uv[1] + radius * span * angle.sin(),
            ];
            if !inside(at) {
                continue;
            }
            let trace = crate::boolean::diag::on("LOOK_POINT_TOUCH_TRACE");
            let Some(p) = surface_point(surface, at) else {
                if trace {
                    eprintln!("POINTTOUCH no point at {at:?}");
                }
                return false;
            };
            let Some(q) = project(p) else {
                if trace {
                    eprintln!("POINTTOUCH no projection of {p:?}");
                }
                return false;
            };
            let p_arr = [p.x, p.y, p.z];
            let centre_arr = [centre.x, centre.y, centre.z];
            // A collapsed side maps to the seed point itself (a loft apex):
            // that chart point is the contact, not a sample beside it.
            if distance(p, centre) <= super::incidence::exact_at(&[p_arr, centre_arr]) {
                continue;
            }
            let (foot, du, dv) = partner.eval_ders1(q[0], q[1]);
            let normal = du.cross(dv);
            let length = normal.magnitude();
            if !(length > 0.0) {
                return false;
            }
            let offset = p - foot;
            let side = offset.dot(normal) / length;
            let foot_arr = [foot.x, foot.y, foot.z];
            if side.abs() <= super::incidence::exact_at(&[p_arr, foot_arr]) {
                // A 1-D one-sided tangent curve (e.g. a concentric sphere
                // inscribed in an equal-radius cylinder) hits `side == 0` where
                // the ring crosses the tangent curve while staying strictly on
                // one side everywhere else. Count zero-side hits rather than
                // rejecting immediately; 2-D coincident patches still fail the
                // majority-strict-side gate below.
                on_surface += 1;
                continue;
            }
            if side > 0.0 {
                positive += 1;
            } else {
                negative += 1;
            }
        }
    }
    if crate::boolean::diag::on("LOOK_POINT_TOUCH_TRACE") {
        eprintln!(
            "POINTTOUCH uv={uv:?} positive={positive} negative={negative} on_surface={on_surface}"
        );
    }
    let strict = positive + negative;
    strict >= 8 && (positive == 0 || negative == 0) && strict * 2 >= strict + on_surface
}

/// The straight intersection of two planar faces with rational charts, as
/// a trace arc between the pair's two distinct seed points: points of the
/// model chord, inverted into both charts where a chart-straight segment
/// would stray from the chord by more than the march's chord bound, each
/// landing on both surfaces within the identity band and inside both trims.
/// `None` (the march decides) unless there are exactly two seed points,
/// every point verifies, and the chord does not ride one side of a chart.
fn planar_rational_chord(
    pair: (FaceKey, FaceKey),
    seed_index: &SeedFaceIndex,
    seeds: &[EdgeFaceSeed],
    left: &FaceData,
    right: &FaceData,
) -> Option<TraceArc> {
    let on_pair: Vec<&EdgeFaceSeed> = seed_index
        .touching(pair.0)
        .iter()
        .filter_map(|&index| seeds.get(index))
        .filter(|seed| seed.uv_on(pair.0).is_some() && seed.uv_on(pair.1).is_some())
        .collect();
    let mut points: Vec<&EdgeFaceSeed> = Vec::new();
    for seed in &on_pair {
        if !points.iter().any(|kept| {
            distance(point3(kept.model), point3(seed.model))
                <= super::incidence::same_point(&[kept.model, seed.model])
        }) {
            points.push(seed);
        }
    }
    let [a, b] = points.as_slice() else {
        return None;
    };
    let (ls, rs) = (left.surface.as_ref()?, right.surface.as_ref()?);
    let (a0, a1, b0, b1) = (
        a.uv_on(pair.0)?,
        a.uv_on(pair.1)?,
        b.uv_on(pair.0)?,
        b.uv_on(pair.1)?,
    );
    let (project_left, project_right) = (left.project_hinted(), right.project_hinted());
    let (inside_left, inside_right) = (left.inside(), right.inside());
    // Subdivide where a segment straight in a chart strays from the model
    // chord by more than the march's own chord bound; every inserted point
    // is the chord's, inverted into both charts and verified.
    let l_span = super::incidence::local_span(&[ls.bbox()[0], ls.bbox()[1]]);
    let r_span = super::incidence::local_span(&[rs.bbox()[0], rs.bbox()[1]]);
    let tolerance = 1.0e-4 * l_span.min(r_span); // H-3: dimensionless chord-to-feature ratio
    struct Node {
        model: [f64; 3],
        left: [f64; 2],
        right: [f64; 2],
    }
    let mut nodes = vec![
        Node {
            model: a.model,
            left: a0,
            right: a1,
        },
        Node {
            model: b.model,
            left: b0,
            right: b1,
        },
    ];
    let lerp2 = |p: [f64; 2], q: [f64; 2]| [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
    let mut index = 0;
    let mut depth = vec![0usize; 2];
    while let (Some(p), Some(q)) = (nodes.get(index), nodes.get(index + 1)) {
        let m = [
            0.5 * (p.model[0] + q.model[0]),
            0.5 * (p.model[1] + q.model[1]),
            0.5 * (p.model[2] + q.model[2]),
        ];
        let target = point3(m);
        let (lin_left, lin_right) = (lerp2(p.left, q.left), lerp2(p.right, q.right));
        let stray = distance(surface_point(ls, lin_left)?, target)
            .max(distance(surface_point(rs, lin_right)?, target));
        // At least the chord's midpoint: downstream passes read a
        // two-point arc as a chord that may ride a side (f1 suspension_front
        // refused at R6 with two-point chords on its caps).
        let straight = stray <= tolerance
            && inside_left(lin_left)
            && inside_right(lin_right)
            && nodes.len() > 2;
        let &cur_depth = depth.get(index)?;
        if straight || cur_depth >= 6 {
            if !straight {
                return None;
            }
            index += 1;
            continue;
        }
        let band = super::incidence::same_point(&[m]);
        let ul = project_left(target, Some((lin_left, 0.0, 0.0)))?;
        let ur = project_right(target, Some((lin_right, 0.0, 0.0)))?;
        if distance(surface_point(ls, ul)?, target) > band
            || distance(surface_point(rs, ur)?, target) > band
            || !inside_left(ul)
            || !inside_right(ur)
        {
            return None;
        }
        let next = cur_depth + 1;
        if let Some(slot) = depth.get_mut(index) {
            *slot = next;
        }
        nodes.insert(
            index + 1,
            Node {
                model: m,
                left: ul,
                right: ur,
            },
        );
        depth.insert(index + 1, next);
    }
    let lefts: Vec<[f64; 2]> = nodes.iter().map(|n| n.left).collect();
    let rights: Vec<[f64; 2]> = nodes.iter().map(|n| n.right).collect();
    // A chord along one side of a chart is an edge contact, not a crossing.
    if left.domain.side_of_points(&lefts, 1.0e-9).is_some()
        || right.domain.side_of_points(&rights, 1.0e-9).is_some()
    {
        return None;
    }
    Some(TraceArc {
        pair,
        left_points: lefts,
        right_points: rights,
        start: Some(a.id),
        end: Some(b.id),
        closed: false,
        unmatched: false,
        stop: "planar_exact",
        eta: 0.0,
    })
}

/// truck's `PRESEARCH_DIVISION` for surfaces (truck-geometry/src/lib.rs).
const TRUCK_PRESEARCH_DIVISION: usize = 50;

/// The points `truck_geotrait::algo::surface::presearch` evaluates, in its
/// order: `i` over `0..=division`, then `j`, with the same parameter formula.
fn presearch_grid(surface: &SharedSurface) -> Vec<(f64, f64, Point3)> {
    use truck_geometry::prelude::{BoundedSurface, ParametricSurface};
    let nurbs = surface.nurbs();
    let ((u0, u1), (v0, v1)) = nurbs.evaluation_range();
    let division = TRUCK_PRESEARCH_DIVISION;
    let mut grid = Vec::with_capacity((division + 1) * (division + 1));
    for i in 0..=division {
        for j in 0..=division {
            let p = i as f64 / division as f64;
            let q = j as f64 / division as f64;
            let u = u0 * (1.0 - p) + u1 * p;
            let v = v0 * (1.0 - q) + v1 * q;
            grid.push((u, v, nurbs.subs(u, v)));
        }
    }
    grid
}

/// A face's presearch grid with its points ordered by x, for an exact
/// nearest search that visits only the points whose x-gap alone cannot
/// exceed the best squared distance found so far.
#[derive(Clone, Debug)]
pub(super) struct PresearchGrid {
    points: Vec<(f64, f64, Point3)>,
    /// Point indices sorted along `axis` (then index).
    order: Vec<u32>,
    /// The coordinate axis the points spread most along (a face of constant
    /// x would make an x sweep a scan of every point).
    axis: usize,
}

fn coordinate(p: Point3, axis: usize) -> f64 {
    match axis {
        0 => p.x,
        1 => p.y,
        _ => p.z,
    }
}

impl PresearchGrid {
    fn new(points: Vec<(f64, f64, Point3)>) -> Self {
        let spread = |axis: usize| {
            let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
            for (_, _, p) in &points {
                let c = coordinate(*p, axis);
                if c.is_finite() {
                    lo = lo.min(c);
                    hi = hi.max(c);
                }
            }
            if hi >= lo {
                hi - lo
            } else {
                0.0
            }
        };
        let axis = (0..3)
            .max_by(|&a, &b| spread(a).total_cmp(&spread(b)).then(b.cmp(&a)))
            .unwrap_or(0); // @allow(R2-semantic-default): 0..3 is never empty
        let mut order: Vec<u32> = (0..points.len() as u32).collect();
        order.sort_by(|&left, &right| {
            let (Some(pl), Some(pr)) = (points.get(left as usize), points.get(right as usize))
            else {
                return std::cmp::Ordering::Equal;
            };
            coordinate(pl.2, axis)
                .total_cmp(&coordinate(pr.2, axis))
                .then(left.cmp(&right))
        });
        Self {
            points,
            order,
            axis,
        }
    }

    /// Exactly [`presearch_nearest`]: the least squared distance, ties to the
    /// lowest grid index (the linear scan's first strict minimum); `(0, 0)`
    /// when no distance is finite. Points are visited outward from `point.x`
    /// and a side stops once its x-gap squared exceeds the best distance.
    fn nearest(&self, point: Point3) -> (f64, f64) {
        use truck_base::cgmath64::MetricSpace;
        let order = &self.order;
        let key = coordinate(point, self.axis);
        if order.is_empty() || !key.is_finite() {
            return presearch_nearest(&self.points, point);
        }
        let start = order.partition_point(|&index| {
            self.points
                .get(index as usize)
                .is_some_and(|p| coordinate(p.2, self.axis) < key)
        });
        let mut best: Option<(f64, u32)> = None;
        let consider = |best: &mut Option<(f64, u32)>, index: u32| {
            let Some(&(_, _, at)) = self.points.get(index as usize) else {
                return;
            };
            let dist = at.distance2(point);
            if !(dist < f64::INFINITY) {
                return;
            }
            match *best {
                Some((current, current_index))
                    if current < dist || (current == dist && current_index < index) => {}
                _ => *best = Some((dist, index)),
            }
        };
        let gap = |index: u32| {
            let dx = self
                .points
                .get(index as usize)
                .map_or(f64::INFINITY, |p| coordinate(p.2, self.axis) - key);
            dx * dx
        };
        let (mut up, mut down) = (start, start);
        loop {
            let limit = best.map_or(f64::INFINITY, |(distance, _)| distance);
            let up_idx = order.get(up).copied();
            let down_idx = down.checked_sub(1).and_then(|i| order.get(i).copied());
            let up_live = up_idx.is_some_and(|idx| gap(idx) <= limit);
            let down_live = down_idx.is_some_and(|idx| gap(idx) <= limit);
            if !up_live && !down_live {
                break;
            }
            if let (true, Some(idx)) = (up_live, up_idx) {
                consider(&mut best, idx);
                up += 1;
            }
            if let (true, Some(idx)) = (down_live, down_idx) {
                consider(&mut best, idx);
                down -= 1;
            }
        }
        match best.and_then(|(_, index)| self.points.get(index as usize)) {
            Some(&(u, v, _)) => (u, v),
            None => presearch_nearest(&self.points, point),
        }
    }
}

/// truck's presearch selection over a cached grid: the first strict minimum
/// of the squared distance, `(0, 0)` when none is finite.
fn presearch_nearest(grid: &[(f64, f64, Point3)], point: Point3) -> (f64, f64) {
    use truck_base::cgmath64::MetricSpace;
    let mut res = (0.0, 0.0);
    let mut min = f64::INFINITY;
    for &(u, v, at) in grid {
        let dist = at.distance2(point);
        if dist < min {
            min = dist;
            res = (u, v);
        }
    }
    res
}

fn bbox_meets(left: [[f64; 3]; 2], right: [[f64; 3]; 2], pad: f64) -> bool {
    left[0]
        .iter()
        .zip(&left[1])
        .zip(right[0].iter().zip(&right[1]))
        .all(|((&l0, &l1), (&r0, &r1))| l0 - pad <= r1 + pad && r0 - pad <= l1 + pad)
}

fn face_key(reference: FaceRef) -> FaceKey {
    (reference.leaf(), reference.face())
}

fn sorted_pair(left: FaceKey, right: FaceKey) -> (FaceKey, FaceKey) {
    if left <= right {
        (left, right)
    } else {
        (right, left)
    }
}

/// The uv of each loop vertex on the exact surface, in loop order.
///
/// The recorded `loop_uv` is the candidate set. A net whose control net is
/// transposed relative to the loop stores the same four corner parameters in a
/// different order; matching each loop vertex to its nearest candidate recovers
/// the surface's own convention without changing the domain.
static G8_CORRECTED_LOOP_UV_DIFFERS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn corrected_loop_uv(
    leaf: &LeafSolid,
    face: u32,
    surface: &SharedSurface,
) -> Option<Vec<[f64; 2]>> {
    let authored = leaf.boundary().faces().get(face as usize)?;
    let loop_ = authored.loop_();
    let Some(net) = authored.net() else {
        return face_trim(leaf, FaceRef::new(0, face)).map(|trim| trim.polygon);
    };
    let candidates = net.loop_uv();
    if candidates.len() != loop_.len() {
        return None;
    }
    // Evaluate each candidate UV once (O(V) instead of O(V^2) surface evals).
    let mut cand_pts: Vec<Option<Point3>> = Vec::with_capacity(candidates.len());
    let mut exact_in_order = true;
    for (idx, uv) in candidates.iter().enumerate() {
        let pt = surface_point(surface, *uv);
        cand_pts.push(pt);
        if exact_in_order {
            let Some(p) = pt else {
                exact_in_order = false;
                continue;
            };
            let Some(&vi) = loop_.get(idx) else {
                exact_in_order = false;
                continue;
            };
            let v = leaf.boundary().vertices().get(vi)?;
            let target = Point3::new(v[0], v[1], v[2]);
            if distance(p, target) > super::incidence::exact_at(&[*v]) {
                exact_in_order = false;
            }
        }
    }
    if exact_in_order {
        return Some(candidates.to_vec());
    }
    let mut used = vec![false; candidates.len()];
    let used_cells = Cell::from_mut(used.as_mut_slice()).as_slice_of_cells();
    let mut out = Vec::with_capacity(loop_.len());
    for &vertex_index in loop_ {
        let vertex = leaf.boundary().vertices().get(vertex_index)?;
        let target = Point3::new(vertex[0], vertex[1], vertex[2]);
        let mut best: Option<(f64, &Cell<bool>, [f64; 2])> = None;
        for ((uv, pt), cell) in candidates
            .iter()
            .zip(cand_pts.iter())
            .zip(used_cells.iter())
        {
            if cell.get() {
                continue;
            }
            let Some(point) = *pt else {
                continue;
            };
            let gap = distance(point, target);
            if best.is_none_or(|(current, _, _)| gap < current) {
                best = Some((gap, cell, *uv));
            }
        }
        let (_, cell, uv) = best?;
        cell.set(true);
        out.push(uv);
    }
    // G-8 census: how often the surface-corrected order differs from the
    // authored `loop_uv`. Read-only; production keeps the correction.
    if out.as_slice() != candidates {
        G8_CORRECTED_LOOP_UV_DIFFERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    Some(out)
}

/// The closest point on one authored edge to a model point, searched on the
/// edge segment itself (never on the unbounded surface extension).
pub(super) fn closest_on_edge<S: ParametricSurface3D>(
    surface: &S,
    from: [f64; 2],
    to: [f64; 2],
    target: Point3,
) -> Option<(f64, [f64; 2], f64)> {
    let at = |t: f64| {
        let uv = [
            from[0] + t * (to[0] - from[0]),
            from[1] + t * (to[1] - from[1]),
        ];
        surface_point(surface, uv).map(|point| (uv, distance(point, target)))
    };
    let samples = 33usize;
    let mut best = (0usize, f64::INFINITY);
    for index in 0..=samples {
        let t = index as f64 / samples as f64;
        if let Some((_, dist)) = at(t) {
            if dist < best.1 {
                best = (index, dist);
            }
        }
    }
    if !best.1.is_finite() {
        return None;
    }
    let step = 1.0 / samples as f64;
    let mut lo = ((best.0 as f64) - 1.0).max(0.0) * step;
    let mut hi = ((best.0 as f64) + 1.0).min(samples as f64) * step;
    const PHI: f64 = 0.618_033_988_749_894_9;
    let mut c = hi - PHI * (hi - lo);
    let mut d = lo + PHI * (hi - lo);
    // @allow(R2-semantic-default): a failed surface evaluation is the non-answer in this minimisation, not a value
    let evaluate = |t: f64| match at(t) {
        Some((_, dist)) => dist,
        None => f64::INFINITY,
    };
    let mut fc = evaluate(c);
    let mut fd = evaluate(d);
    for _ in 0..60 {
        if fc <= fd {
            hi = d;
            d = c;
            fd = fc;
            c = hi - PHI * (hi - lo);
            fc = evaluate(c);
        } else {
            lo = c;
            c = d;
            fc = fd;
            d = lo + PHI * (hi - lo);
            fd = evaluate(d);
        }
    }
    let t = 0.5 * (lo + hi);
    let (uv, dist) = at(t)?;
    Some((t, uv, dist))
}

/// The uv endpoints of the undirected edge `(lo, hi)` on one authored face.
fn edge_uv(
    leaf: &LeafSolid,
    face: u32,
    surface: &SharedSurface,
    lo: usize,
    hi: usize,
) -> Option<([f64; 2], [f64; 2])> {
    let authored = leaf.boundary().faces().get(face as usize)?;
    let loop_uv = corrected_loop_uv(leaf, face, surface)?;
    let starts = authored
        .net()
        .map_or_else(|| loop_uv.clone(), |net| net.side_start_uv(&loop_uv));
    let loop_ = authored.loop_();
    let count = loop_.len();
    if loop_uv.len() != count {
        return None;
    }
    for index in 0..count {
        let a = *loop_.get(index)?;
        let b = *loop_.get((index + 1) % count)?;
        if (a == lo && b == hi) || (a == hi && b == lo) {
            let from = *starts.get(index)?;
            let to = *loop_uv.get((index + 1) % count)?;
            return if a == lo {
                Some((from, to))
            } else {
                Some((to, from))
            };
        }
    }
    None
}

fn build_face(leaf: &LeafSolid, key: FaceKey) -> FaceData {
    let reference = FaceRef::new(key.0, key.1);
    let surface = face_surface(leaf, reference).ok().map(|face| face.surface);
    let trim = face_trim(leaf, reference);
    let face_index = key.1 as usize;
    let (loop_vertices, loop_uv) = match (surface.as_ref(), leaf.boundary().faces().get(face_index))
    {
        (Some(surface), Some(face)) => {
            let vertices = face.loop_().to_vec();
            let uv = corrected_loop_uv(leaf, key.1, surface).unwrap_or_default();
            if uv.len() == vertices.len() {
                (vertices, uv)
            } else {
                (Vec::new(), Vec::new())
            }
        }
        _ => (Vec::new(), Vec::new()),
    };
    let domain = surface.as_ref().map_or(UvDomain::UNIT, |s| s.domain());
    let side_start_uv = leaf
        .boundary()
        .faces()
        .get(face_index)
        .and_then(|face| face.net())
        .map_or_else(|| loop_uv.clone(), |net| net.side_start_uv(&loop_uv));
    FaceData {
        surface,
        domain,
        trim,
        loop_vertices,
        loop_uv,
        side_start_uv,
    }
}

/// One start of a pair trace, either a boundary seed or an interior point.
#[derive(Clone)]
struct PairStart {
    seed: Option<SeedId>,
    uv_left: [f64; 2],
    uv_right: [f64; 2],
    model: [f64; 3],
    interior: bool,
}

/// Fast wrapper around [`edge_face_roots`] using preclassified [`SharedSurface`]
/// geometry:
/// - Certified segment-AABB exclusion for straight edges against any partner.
/// - Certified convex-hull plane-side exclusion against planar partners.
/// - Closed-form single-crossing solve for transverse straight edges against
///   planar partners (avoiding 34 sample projections + 34 Newton solves).
fn edge_face_roots_fast(
    edge: &SharedSurface,
    from: [f64; 2],
    to: [f64; 2],
    other: &SharedSurface,
    inside: impl Fn([f64; 2]) -> bool,
    project_hinted: impl Fn(Point3, Option<SeedHint>) -> Option<[f64; 2]>,
    tau_in: f64,
) -> Vec<EdgeFaceRoot> {
    use truck_geometry::prelude::ParametricSurface;
    if edge.is_affine_planar() {
        let p0 = edge.subs(from[0], from[1]);
        let p1 = edge.subs(to[0], to[1]);
        if p0.x.is_finite()
            && p0.y.is_finite()
            && p0.z.is_finite()
            && p1.x.is_finite()
            && p1.y.is_finite()
            && p1.z.is_finite()
        {
            let seg_box = [
                [p0.x.min(p1.x), p0.y.min(p1.y), p0.z.min(p1.z)],
                [p0.x.max(p1.x), p0.y.max(p1.y), p0.z.max(p1.z)],
            ];
            if !bbox_meets(seg_box, other.bbox(), tau_in) {
                return Vec::new();
            }
            if let Some(si) = other.span_index() {
                if !si.aabb_overlaps_any_span(seg_box, tau_in) {
                    return Vec::new();
                }
            }
            if other.is_planar_fast() {
                if let Some((o, n, _)) = other.plane() {
                    let d0 = (p0.x - o[0]) * n[0] + (p0.y - o[1]) * n[1] + (p0.z - o[2]) * n[2];
                    let d1 = (p1.x - o[0]) * n[0] + (p1.y - o[1]) * n[1] + (p1.z - o[2]) * n[2];
                    if (d0 > tau_in && d1 > tau_in) || (d0 < -tau_in && d1 < -tau_in) {
                        return Vec::new();
                    }
                    let seg_len = distance(p0, p1);
                    let edge_span =
                        super::incidence::local_span(&[[p0.x, p0.y, p0.z], [p1.x, p1.y, p1.z]])
                            .max(seg_len);
                    let dd = d0 - d1;
                    let transverse = dd.abs() > 1.0e-7 * seg_len; // H-3: dimensionless direction cosine
                                                                  // A straight edge parallel to the plane on one side of it,
                                                                  // off it by more than the exact band, never touches it:
                                                                  // contact is exact coincidence, not nearness.
                    let exact =
                        super::incidence::exact_at(&[[p0.x, p0.y, p0.z], [p1.x, p1.y, p1.z]]);
                    if !transverse
                        && (d0 > 0.0) == (d1 > 0.0)
                        && d0.abs() > exact
                        && d1.abs() > exact
                    {
                        return Vec::new();
                    }
                    // Strictly transverse straight-edge x plane crossing (neither
                    // lying in the plane nor nearly parallel to it).
                    let edge_off = 1.0e-4 * edge_span; // H-3: dimensionless edge span fraction
                    if transverse && (d0.abs() > edge_off || d1.abs() > edge_off) {
                        let tau_raw = d0 / dd;
                        if (-1.0e-9..=1.0 + 1.0e-9).contains(&tau_raw) {
                            let tau = tau_raw.clamp(0.0, 1.0);
                            let delta = [to[0] - from[0], to[1] - from[1]];
                            let edge_point =
                                |t: f64| [from[0] + t * delta[0], from[1] + t * delta[1]];
                            let uv_e = edge_point(tau);
                            let point = edge.subs(uv_e[0], uv_e[1]);
                            if let Some(other_uv) = project_hinted(point, None) {
                                let other_uv = snap_onto_domain(other_uv, other.domain());
                                if inside(other_uv) {
                                    let other_point = other.subs(other_uv[0], other_uv[1]);
                                    let gap = distance(point, other_point);
                                    if gap.is_finite() && gap <= tau_in {
                                        if let Some(on_side) = root_onto_side(
                                            edge,
                                            &edge_point,
                                            delta,
                                            other,
                                            tau,
                                            other_uv,
                                            point,
                                        ) {
                                            return vec![on_side];
                                        }
                                        return vec![(
                                            tau,
                                            other_uv,
                                            [point.x, point.y, point.z],
                                            gap,
                                        )];
                                    }
                                }
                            }
                            if d0.abs() > tau_in && d1.abs() > tau_in {
                                return Vec::new();
                            }
                        } else if d0.abs() > tau_in && d1.abs() > tau_in {
                            return Vec::new();
                        }
                    }
                }
            }
        }
    } else if let Some((o, n, _)) = other.plane() {
        if edge.plane_side_separated(o, n, tau_in) {
            return Vec::new();
        }
    }
    let other_bbox = other.bbox();
    let other_si = other.span_index();
    let sample_near = move |point: Point3, pad: f64| -> bool {
        let pt_box = [[point.x, point.y, point.z], [point.x, point.y, point.z]];
        if !bbox_meets(pt_box, other_bbox, pad) {
            return false;
        }
        if let Some(si) = other_si {
            if !si.aabb_overlaps_any_span(pt_box, pad) {
                return false;
            }
        }
        true
    };
    edge_face_roots_inner(
        edge,
        (from, to),
        other,
        inside,
        project_hinted,
        sample_near,
        (true, tau_in),
    )
}

/// Runs the complete-start-set trace over every crossed face.
pub fn trace_operands(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    trace_state: &[Vec<u8>],
) -> TraceOutcome {
    super::incidence::with_leaves_extent(leaves, || {
        trace_operands_inner(leaves, pairs, trace_state)
    })
}

fn trace_operands_inner(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    trace_state: &[Vec<u8>],
) -> TraceOutcome {
    let trace_started = std::time::Instant::now();
    let tau_in = super::incidence::default_scaled_tau_in();
    let mut report = TraceReport {
        edge_samples: EDGE_SAMPLES,
        loop_free_grid: LOOP_FREE_GRID,
        ..TraceReport::default()
    };
    let mut crossed: Vec<FaceKey> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();
    let crossed_set: BTreeSet<FaceKey> = crossed.iter().copied().collect();

    // The broadphase pair set, in canonical order.
    let mut pair_set: BTreeSet<(FaceKey, FaceKey)> = BTreeSet::new();
    let mut partner_leaves: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for pair in pairs {
        let left = face_key(pair.left());
        let right = face_key(pair.right());
        pair_set.insert(sorted_pair(left, right));
        partner_leaves.entry(left.0).or_default().insert(right.0);
        partner_leaves.entry(right.0).or_default().insert(left.0);
    }

    // All undirected edges of the leaf (outer loop AND hole rims), and their incident faces.
    type EdgeIncidentMap = BTreeMap<(usize, usize), Vec<u32>>;
    let mut incident: Vec<EdgeIncidentMap> = vec![BTreeMap::new(); leaves.len()];
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            for loop_ in face.all_loops() {
                let count = loop_.len();
                for index in 0..count {
                    let Some(&a) = loop_.get(index) else {
                        continue;
                    };
                    let Some(&b) = loop_.get((index + 1) % count) else {
                        continue;
                    };
                    let key = if a <= b { (a, b) } else { (b, a) };
                    if let Some(inc_map) = incident.get_mut(leaf_index) {
                        inc_map.entry(key).or_default().push(face_index as u32);
                    }
                }
            }
        }
    }

    // Unique crossed edges (outer loop AND hole rims).
    let mut crossed_edges: BTreeSet<(usize, usize, usize)> = BTreeSet::new();
    for &(leaf, face) in &crossed {
        let Some(leaf_solid) = leaves.get(leaf) else {
            crate::boolean::witness::event("trace", "crossed_leaf_missing"); // @witness(trace.crossed_leaf_missing)
            continue;
        };
        let Some(authored) = leaf_solid.boundary().faces().get(face as usize) else {
            crate::boolean::witness::event("trace", "crossed_face_missing"); // @witness(trace.crossed_face_missing)
            continue;
        };
        for loop_ in authored.all_loops() {
            let count = loop_.len();
            for index in 0..count {
                let Some(&a) = loop_.get(index) else {
                    continue;
                };
                let Some(&b) = loop_.get((index + 1) % count) else {
                    continue;
                };
                crossed_edges.insert((leaf, a.min(b), a.max(b)));
            }
        }
    }

    // First pass: build every face that owns a crossed edge, then collect the
    // other-operand faces whose boxes meet an edge's box.
    let mut data: BTreeMap<FaceKey, FaceData> = BTreeMap::new();
    let mut needed: BTreeSet<FaceKey> = crossed_set.clone();
    for &(leaf, lo, hi) in &crossed_edges {
        if let Some(faces) = incident.get(leaf).and_then(|map| map.get(&(lo, hi))) {
            for &face in faces {
                needed.insert((leaf, face));
            }
        } else {
            crate::boolean::witness::event("trace", "crossed_edge_incidence_missing");
            // @witness(trace.crossed_edge_incidence_missing)
        }
    }
    for key in needed.clone() {
        if let Some(leaf) = leaves.get(key.0) {
            data.insert(key, build_face(leaf, key));
        }
    }

    struct EdgeGeom {
        leaf: usize,
        lo: usize,
        hi: usize,
        canonical: FaceKey,
        from: [f64; 2],
        to: [f64; 2],
        bbox: [[f64; 3]; 2],
    }
    let mut geoms = Vec::new();
    for &(leaf, lo, hi) in &crossed_edges {
        let Some(faces) = incident.get(leaf).and_then(|map| map.get(&(lo, hi))) else {
            crate::boolean::witness::event("trace", "edge_geometry_incidence_missing"); // @witness(trace.edge_geometry_incidence_missing)
            continue;
        };
        let Some(&canonical_face) = faces
            .iter()
            .filter(|&&face| {
                leaves
                    .get(leaf)
                    .and_then(|l| l.boundary().faces().get(face as usize))
                    .and_then(|f| f.net())
                    .is_some_and(|net| !super::incidence::is_chord_net(net))
            })
            .min()
            .or_else(|| faces.iter().min())
        else {
            crate::boolean::witness::event("trace", "edge_geometry_no_face"); // @witness(trace.edge_geometry_no_face)
            continue;
        };
        let canonical = (leaf, canonical_face);
        let Some(face_data) = data.get(&canonical) else {
            crate::boolean::witness::event("trace", "edge_geometry_no_surface"); // @witness(trace.edge_geometry_no_surface)
            continue;
        };
        let Some(surface) = face_data.surface.as_ref() else {
            crate::boolean::witness::event("trace", "edge_geometry_no_surface"); // @witness(trace.edge_geometry_no_surface)
            continue;
        };
        let cached_edge_uv = if !face_data.loop_vertices.is_empty()
            && face_data.loop_vertices.len() == face_data.loop_uv.len()
        {
            let mut found = None;
            let next_verts = face_data.loop_vertices.iter().copied().cycle().skip(1);
            let next_uvs = face_data.loop_uv.iter().copied().cycle().skip(1);
            for (idx, ((&a, b), (&arrive_uv, to))) in face_data
                .loop_vertices
                .iter()
                .zip(next_verts)
                .zip(face_data.loop_uv.iter().zip(next_uvs))
                .enumerate()
            {
                if (a == lo && b == hi) || (a == hi && b == lo) {
                    let from = face_data
                        .side_start_uv
                        .get(idx)
                        .copied()
                        .unwrap_or(arrive_uv);
                    found = Some(if a == lo { (from, to) } else { (to, from) });
                    break;
                }
            }
            found
        } else {
            None
        };
        let Some((from, to)) = cached_edge_uv.or_else(|| {
            leaves
                .get(leaf)
                .and_then(|leaf_solid| edge_uv(leaf_solid, canonical_face, surface, lo, hi))
        }) else {
            crate::boolean::witness::event("trace", "edge_geometry_uv_missing"); // @witness(trace.edge_geometry_uv_missing)
            continue;
        };
        let mut lo_box = [f64::INFINITY; 3];
        let mut hi_box = [f64::NEG_INFINITY; 3];
        // Continuous-domain enclosure for curved edges so high-sagitta arcs
        // (e.g., 180-degree rational Bezier semicircles) are never pruned by
        // 9-point sampling alone.
        if let Some(span_index) = surface.span_index() {
            if let Some((e_lo, e_hi)) =
                span_index.enclose_subbox_fp((from[0], to[0]), (from[1], to[1]))
            {
                lo_box = e_lo;
                hi_box = e_hi;
            }
        } else if !surface.is_planar() {
            if let Some(encloser) = super::enclosure::FaceEncloser::new(surface.nurbs()) {
                let side_curve = super::enclosure::SideCurve {
                    encloser: &encloser,
                    surface: surface.nurbs(),
                    a: from,
                    b: to,
                };
                if let Some((e_lo, e_hi)) = side_curve.enclose(0.0, 1.0) {
                    lo_box = e_lo;
                    hi_box = e_hi;
                }
            }
        }
        let mut valid = true;
        for index in 0..=8usize {
            let tau = index as f64 / 8.0;
            let uv = [
                from[0] + tau * (to[0] - from[0]),
                from[1] + tau * (to[1] - from[1]),
            ];
            let Some(point) = surface_point(surface, uv) else {
                valid = false;
                break;
            };
            for ((&coordinate, lo_c), hi_c) in [point.x, point.y, point.z]
                .iter()
                .zip(lo_box.iter_mut())
                .zip(hi_box.iter_mut())
            {
                *lo_c = lo_c.min(coordinate);
                *hi_c = hi_c.max(coordinate);
            }
        }
        if !valid {
            crate::boolean::witness::event("trace", "edge_geometry_evaluation_failed"); // @witness(trace.edge_geometry_evaluation_failed)
            continue;
        }
        geoms.push(EdgeGeom {
            leaf,
            lo,
            hi,
            canonical,
            from,
            to,
            bbox: [lo_box, hi_box],
        });
    }

    crate::boolean::witness::stage_time(
        "R3.trace.seeds.edge_geometry",
        trace_started,
        &format!("edges={}", geoms.len()),
    );
    let candidates_started = std::time::Instant::now();
    // Other-operand face candidates, by edge/face box overlap.
    let mut candidate_pairs: Vec<(usize, FaceKey)> = Vec::new();
    // Each partner leaf's face boxes once (face_bbox re-encloses the control
    // net on every call), with the faces ordered by their low x so an edge
    // only visits faces whose x-range can meet it. The candidates per
    // (edge, leaf) are emitted in face order, exactly as the full scan did;
    // a face without a box is still witnessed once per edge visit.
    struct LeafBoxes<'a> {
        boxes: Vec<Option<[[f64; 3]; 2]>>,
        span_indices: &'a [Option<std::sync::Arc<super::carrier_spline::SpanIndex>>],
        missing: usize,
        by_low_x: Vec<(f64, usize)>,
        widest_x: f64,
    }
    let mut leaf_boxes: BTreeMap<usize, LeafBoxes<'_>> = BTreeMap::new();
    for partners in partner_leaves.values() {
        for &partner_leaf in partners {
            let std::collections::btree_map::Entry::Vacant(slot) = leaf_boxes.entry(partner_leaf)
            else {
                continue;
            };
            let Some(leaf) = leaves.get(partner_leaf) else {
                continue;
            };
            let boxes: Vec<Option<[[f64; 3]; 2]>> = (0..leaf.boundary().faces().len())
                .map(|face_index| leaf.boundary().face_bbox(face_index))
                .collect();
            let span_indices = leaf.boundary().face_span_indices();
            let missing = boxes.iter().filter(|bbox| bbox.is_none()).count();
            let mut by_low_x: Vec<(f64, usize)> = boxes
                .iter()
                .enumerate()
                .filter_map(|(face_index, bbox)| bbox.map(|bbox| (bbox[0][0], face_index)))
                .collect();
            by_low_x.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
            let widest_x = boxes
                .iter()
                .flatten()
                .map(|bbox| bbox[1][0] - bbox[0][0])
                .fold(0.0_f64, f64::max);
            slot.insert(LeafBoxes {
                boxes,
                span_indices,
                missing,
                by_low_x,
                widest_x,
            });
        }
    }
    let mut hits: Vec<usize> = Vec::new();
    for (index, geom) in geoms.iter().enumerate() {
        let Some(partners) = partner_leaves.get(&geom.leaf) else {
            continue;
        };
        for &partner_leaf in partners {
            let Some(cached) = leaf_boxes.get(&partner_leaf) else {
                continue;
            };
            for _ in 0..cached.missing {
                crate::boolean::witness::event("trace", "partner_face_bbox_missing");
                // @witness(trace.partner_face_bbox_missing)
            }
            // A face meets the edge on x only if its low x is within
            // [edge low - widest - 2 pad, edge high + 2 pad]; the exact test
            // below decides, so the window only has to be conservative.
            let pad = 2.0 * tau_in;
            let low =
                geom.bbox[0][0] - cached.widest_x - pad - pad.max(geom.bbox[0][0].abs() * 1.0e-12);
            let high = geom.bbox[1][0] + pad + pad.max(geom.bbox[1][0].abs() * 1.0e-12);
            let start = cached.by_low_x.partition_point(|&(x, _)| x < low);
            hits.clear();
            for &(x, face_index) in cached.by_low_x.get(start..).unwrap_or(&[]) {
                if x > high {
                    break;
                }
                if let Some(Some(bbox)) = cached.boxes.get(face_index) {
                    if bbox_meets(geom.bbox, *bbox, tau_in) {
                        if let Some(Some(span_index)) = cached.span_indices.get(face_index) {
                            if !span_index.aabb_overlaps_any_span(geom.bbox, tau_in) {
                                continue;
                            }
                        }
                        hits.push(face_index);
                    }
                }
            }
            hits.sort_unstable();
            for &face_index in &hits {
                candidate_pairs.push((index, (partner_leaf, face_index as u32)));
            }
        }
    }
    crate::boolean::witness::stage_time(
        "R3.trace.seeds.candidates",
        candidates_started,
        &format!("candidates={}", candidate_pairs.len()),
    );
    let build_started = std::time::Instant::now();
    for &(_, key) in &candidate_pairs {
        if !data.contains_key(&key) {
            if let Some(leaf) = leaves.get(key.0) {
                data.insert(key, build_face(leaf, key));
            }
        }
    }

    crate::boolean::witness::stage_time(
        "R3.trace.seeds.build_faces",
        build_started,
        &format!("faces={}", data.len()),
    );
    let solve_started = std::time::Instant::now();
    // Edge–face roots -> seeds.
    let mut seeds: Vec<EdgeFaceSeed> = Vec::new();
    let mut seen_candidates: BTreeSet<(usize, FaceKey, usize)> = BTreeSet::new();
    // The edge-face root solves are independent: solve every distinct
    // candidate on worker threads, then consume them in candidate order.
    let distinct: Vec<(usize, FaceKey)> = {
        let mut seen: BTreeSet<(usize, FaceKey)> = BTreeSet::new();
        candidate_pairs
            .iter()
            .copied()
            .filter(|candidate| seen.insert(*candidate))
            .collect()
    };
    // Sound screen. A root needs an edge point within tau_in of the other
    // face, so a candidate whose edge and face are boxed more than tau_in
    // apart has no root and is not solved. Boxes are outward-rounded interval
    // hulls of the restricted rational nets (`RationalPatch::sound_box`) of
    // single-span faces: the face split into 4^k sub-patches, the edge into
    // 2^k parameter segments. Adaptive and lazy: a candidate is tested at
    // level 1, then 2, then 3, and each face's / edge's boxes at a level are
    // built on first use, so a face whose candidates are all decided coarse
    // never pays for fine boxes. A rejection is a proof, so the level reached
    // changes only the time, never a root. LOOK_SCREEN_SHADOW=1 solves every
    // candidate anyway and reports any rejected candidate that has roots.
    let shadow = crate::boolean::diag::on("LOOK_SCREEN_SHADOW");
    type Boxes = Vec<[[f64; 3]; 2]>;
    struct Screened {
        patch: Option<super::nary::carrier_bspline::RationalPatch>,
        span_index: Option<std::sync::Arc<super::carrier_spline::SpanIndex>>,
        levels: [std::sync::OnceLock<Option<Boxes>>; 3],
    }
    let screened = |patch, span_index| Screened {
        patch,
        span_index,
        levels: [
            std::sync::OnceLock::new(),
            std::sync::OnceLock::new(),
            std::sync::OnceLock::new(),
        ],
    };
    let patch_of = |key: &FaceKey| {
        data.get(key)
            .and_then(|face| face.surface.as_ref())
            .and_then(|s| super::nary::carrier_bspline::RationalPatch::from_bezier_nurbs(s.nurbs()))
    };
    let span_of = |key: &FaceKey| {
        data.get(key)
            .and_then(|face| face.surface.as_ref())
            .and_then(|s| s.span_index())
            .filter(|si| si.all_weights_positive())
            .cloned()
    };
    let face_screens: BTreeMap<FaceKey, Screened> = distinct
        .iter()
        .map(|&(_, key)| key)
        .collect::<BTreeSet<FaceKey>>()
        .into_iter()
        .map(|key| (key, screened(patch_of(&key), span_of(&key))))
        .collect();
    let edge_screens: BTreeMap<usize, Screened> = distinct
        .iter()
        .map(|&(edge, _)| edge)
        .collect::<BTreeSet<usize>>()
        .into_iter()
        .map(|edge| {
            let (patch, si) = geoms
                .get(edge)
                .map(|geom| (patch_of(&geom.canonical), span_of(&geom.canonical)))
                .unwrap_or((None, None));
            (edge, screened(patch, si))
        })
        .collect();
    let face_boxes = |screen: &Screened, level: usize| -> Option<Boxes> {
        level
            .checked_sub(1)
            .and_then(|idx| screen.levels.get(idx))?
            .get_or_init(|| {
                let patch = screen.patch.as_ref()?;
                let n = 1usize << level;
                let mut boxes = Vec::with_capacity(n * n);
                for i in 0..n {
                    for j in 0..n {
                        let u = [i as f64 / n as f64, (i + 1) as f64 / n as f64];
                        let v = [j as f64 / n as f64, (j + 1) as f64 / n as f64];
                        boxes.push(patch.sound_box(u, v)?);
                    }
                }
                Some(boxes)
            })
            .clone()
    };
    let edge_boxes = |screen: &Screened, geom: &EdgeGeom, level: usize| -> Option<Boxes> {
        level
            .checked_sub(1)
            .and_then(|idx| screen.levels.get(idx))?
            .get_or_init(|| {
                let n = 1usize << level;
                if let Some(edge_surf) = data.get(&geom.canonical).and_then(|f| f.surface.as_ref())
                {
                    if edge_surf.is_affine_planar() {
                        use truck_geometry::prelude::ParametricSurface;
                        let p0 = edge_surf.subs(geom.from[0], geom.from[1]);
                        let p1 = edge_surf.subs(geom.to[0], geom.to[1]);
                        if p0.x.is_finite()
                            && p0.y.is_finite()
                            && p0.z.is_finite()
                            && p1.x.is_finite()
                            && p1.y.is_finite()
                            && p1.z.is_finite()
                        {
                            let pad = super::incidence::exact_at(&[
                                [p0.x, p0.y, p0.z],
                                [p1.x, p1.y, p1.z],
                            ]);
                            let mut boxes = Vec::with_capacity(n);
                            for k in 0..n {
                                let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                                let a = [
                                    p0.x + t0 * (p1.x - p0.x),
                                    p0.y + t0 * (p1.y - p0.y),
                                    p0.z + t0 * (p1.z - p0.z),
                                ];
                                let b = [
                                    p0.x + t1 * (p1.x - p0.x),
                                    p0.y + t1 * (p1.y - p0.y),
                                    p0.z + t1 * (p1.z - p0.z),
                                ];
                                boxes.push([
                                    [
                                        a[0].min(b[0]) - pad,
                                        a[1].min(b[1]) - pad,
                                        a[2].min(b[2]) - pad,
                                    ],
                                    [
                                        a[0].max(b[0]) + pad,
                                        a[1].max(b[1]) + pad,
                                        a[2].max(b[2]) + pad,
                                    ],
                                ]);
                            }
                            return Some(boxes);
                        }
                    }
                }
                if let Some(patch) = screen.patch.as_ref() {
                    let mut boxes = Vec::with_capacity(n);
                    for k in 0..n {
                        let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                        let at = |t: f64| {
                            [
                                geom.from[0] + t * (geom.to[0] - geom.from[0]),
                                geom.from[1] + t * (geom.to[1] - geom.from[1]),
                            ]
                        };
                        let (a, b) = (at(t0), at(t1));
                        let u = [a[0].min(b[0]), a[0].max(b[0])];
                        let v = [a[1].min(b[1]), a[1].max(b[1])];
                        if u[0] < 0.0 || u[1] > 1.0 || v[0] < 0.0 || v[1] > 1.0 {
                            return None;
                        }
                        boxes.push(patch.sound_box(u, v)?);
                    }
                    return Some(boxes);
                }
                if let Some(si) = screen.span_index.as_ref() {
                    let mut boxes = Vec::with_capacity(n);
                    for k in 0..n {
                        let (t0, t1) = (k as f64 / n as f64, (k + 1) as f64 / n as f64);
                        let at = |t: f64| {
                            [
                                geom.from[0] + t * (geom.to[0] - geom.from[0]),
                                geom.from[1] + t * (geom.to[1] - geom.from[1]),
                            ]
                        };
                        let (a, b) = (at(t0), at(t1));
                        let (lo, hi) = si.enclose_subbox_fp((a[0], b[0]), (a[1], b[1]))?;
                        boxes.push([lo, hi]);
                    }
                    return Some(boxes);
                }
                None
            })
            .clone()
    };
    let box_separated_from_plane =
        |b: [[f64; 3]; 2], o: [f64; 3], n: [f64; 3], margin: f64| -> bool {
            let mut d_min = 0.0;
            let mut d_max = 0.0;
            for (((&b0, &b1), &ox), &nx) in b[0].iter().zip(&b[1]).zip(&o).zip(&n) {
                let lo = (b0 - ox) * nx;
                let hi = (b1 - ox) * nx;
                d_min += lo.min(hi);
                d_max += lo.max(hi);
            }
            d_min > margin || d_max < -margin
        };
    // The level at which the screen rejects the candidate, or None.
    let screen_rejects = |edge_index: usize, other_key: FaceKey| -> Option<usize> {
        let geom = geoms.get(edge_index)?;
        let edge_screen = edge_screens.get(&edge_index)?;
        let face_screen = face_screens.get(&other_key)?;
        let other_plane = data
            .get(&other_key)
            .and_then(|f| f.surface.as_ref())
            .and_then(|s| s.plane());
        for level in 1..=3 {
            let edge = edge_boxes(edge_screen, geom, level)?;
            if let Some((o, n, _)) = other_plane {
                if edge
                    .iter()
                    .all(|eb| box_separated_from_plane(*eb, o, n, tau_in))
                {
                    return Some(level);
                }
            }
            if let Some(face) = face_boxes(face_screen, level) {
                let meets = edge.iter().any(|edge_box| {
                    face.iter()
                        .any(|face_box| bbox_meets(*edge_box, *face_box, tau_in))
                });
                if !meets {
                    return Some(level);
                }
            } else {
                let si = face_screen.span_index.as_ref()?;
                let meets = edge
                    .iter()
                    .any(|edge_box| si.aabb_overlaps_any_span(*edge_box, tau_in));
                if !meets {
                    return Some(level);
                }
            }
        }
        None
    };
    let solved_with_screen =
        crate::boolean::contact::par_map(&distinct, |&(edge_index, other_key)| {
            let geom = geoms.get(edge_index)?;
            let edge_surface = data.get(&geom.canonical)?.surface.as_ref()?;
            let other_data = data.get(&other_key)?;
            let other_surface = other_data.surface.as_ref()?;
            let rejected = screen_rejects(edge_index, other_key);
            if rejected.is_some() && !shadow {
                return Some((Vec::new(), rejected));
            }
            if crate::boolean::diag::on("LOOK_PERF_CENSUS") {
                let before = surface_evals();
                let class = perf_pair_class(edge_surface, other_surface);
                let roots = edge_face_roots_fast(
                    edge_surface,
                    geom.from,
                    geom.to,
                    other_surface,
                    other_data.inside(),
                    other_data.project_hinted(),
                    tau_in,
                );
                let spent = surface_evals() - before;
                crate::boolean::witness::event_by("perf_root", class, 1);
                crate::boolean::witness::event_by("perf_root_evals", class, spent);
                return Some((roots, rejected));
            }
            let roots = edge_face_roots_fast(
                edge_surface,
                geom.from,
                geom.to,
                other_surface,
                other_data.inside(),
                other_data.project_hinted(),
                tau_in,
            );
            Some((roots, rejected))
        });
    {
        let mut rejected = [0usize; 3];
        let mut violations = 0usize;
        for ((edge_index, other_key), entry) in distinct.iter().zip(&solved_with_screen) {
            let Some((roots, level)) = entry else {
                continue;
            };
            if let Some(level) = *level {
                if let Some(slot) = level.checked_sub(1).and_then(|idx| rejected.get_mut(idx)) {
                    *slot += 1;
                    if !roots.is_empty() {
                        violations += 1;
                        eprintln!(
                            "SCREEN violation level={level} edge={:?} face={other_key:?} roots={}",
                            geoms.get(*edge_index).map(|geom| (
                                geom.leaf,
                                geom.lo,
                                geom.hi,
                                geom.canonical
                            )),
                            roots.len()
                        );
                    }
                }
            }
        }
        crate::boolean::witness::event_by(
            "trace",
            "edge_face_screened",
            rejected.iter().sum::<usize>() as u64,
        ); // @witness(trace.edge_face_screened)
        if crate::boolean::diag::on("LOOK_STAGE_TIMING") || shadow {
            eprintln!(
                "SCREEN r3 candidates={} rejected_at_level1..3={rejected:?} shadow={shadow} violations={violations}",
                distinct.len()
            );
        }
    }
    let solved: Vec<Option<Vec<EdgeFaceRoot>>> = solved_with_screen
        .into_iter()
        .map(|entry| entry.map(|(roots, _)| roots))
        .collect();
    type SolvedRootsMap = BTreeMap<(usize, FaceKey), Vec<EdgeFaceRoot>>;
    let mut solved_roots: SolvedRootsMap = distinct
        .into_iter()
        .zip(solved)
        .filter_map(|(candidate, roots)| roots.map(|roots| (candidate, roots)))
        .collect();
    crate::boolean::witness::stage_time(
        "R3.trace.seeds.root_solves",
        solve_started,
        &format!(
            "distinct={} with_roots={} {}",
            solved_roots.len(),
            solved_roots
                .values()
                .filter(|roots| !roots.is_empty())
                .count(),
            roots_profile::line()
        ),
    );
    for (edge_index, other_key) in candidate_pairs {
        if !seen_candidates.insert((edge_index, other_key, 0)) {
            // @allow(R2-silent-loss): the same (edge, other face) pair is solved once; this is a duplicate-input skip, not a dropped entity
            continue;
        }
        let Some(geom) = geoms.get(edge_index) else {
            continue;
        };
        let Some(edge_data) = data.get(&geom.canonical) else {
            crate::boolean::witness::event("trace", "seed_edge_data_missing"); // @witness(trace.seed_edge_data_missing)
            continue;
        };
        let (Some(edge_surface), Some(other_data)) =
            (edge_data.surface.as_ref(), data.get(&other_key))
        else {
            crate::boolean::witness::event("trace", "seed_surface_missing"); // @witness(trace.seed_surface_missing)
            continue;
        };
        let Some(other_surface) = other_data.surface.as_ref() else {
            crate::boolean::witness::event("trace", "seed_other_surface_missing"); // @witness(trace.seed_other_surface_missing)
            continue;
        };
        let _ = (edge_surface, other_surface);
        let roots = solved_roots
            .remove(&(edge_index, other_key))
            .unwrap_or_default(); // @allow(R2-semantic-default): every candidate that reaches here was solved above with the same inputs; the default is unreachable
        for (root_index, (tau, uv_other, model, _gap)) in roots.into_iter().enumerate() {
            let mut uv_incident = Vec::new();
            let mut edge_side_gap = 0.0_f64;
            let canonical_model = point3(model);
            if let Some(faces) = incident
                .get(geom.leaf)
                .and_then(|map| map.get(&(geom.lo, geom.hi)))
            {
                for &face in faces {
                    let key = (geom.leaf, face);
                    // The canonical side contributes its edge parameter; every
                    // other incident face receives the canonical model point by
                    // projection, so a different edge parameterization is not
                    // mistaken for an input gap.
                    let uv = if key == geom.canonical {
                        let Some((from, to)) = leaves.get(geom.leaf).and_then(|leaf_solid| {
                            edge_uv(leaf_solid, face, edge_surface, geom.lo, geom.hi)
                        }) else {
                            crate::boolean::witness::event(
                                "trace",
                                "seed_incident_edge_uv_missing",
                            ); // @witness(trace.seed_incident_edge_uv_missing)
                            continue;
                        };
                        Some([
                            from[0] + tau * (to[0] - from[0]),
                            from[1] + tau * (to[1] - from[1]),
                        ])
                    } else {
                        data.get(&key)
                            .and_then(|face| face.surface.as_ref())
                            .and_then(|side_surface| {
                                let (from, to) = leaves.get(geom.leaf).and_then(|leaf_solid| {
                                    edge_uv(leaf_solid, face, side_surface, geom.lo, geom.hi)
                                })?;
                                closest_on_edge(side_surface, from, to, canonical_model)
                                    .map(|(_, uv, _)| uv)
                            })
                    };
                    let Some(uv) = uv else {
                        crate::boolean::witness::event("trace", "seed_incident_projection_missing"); // @witness(trace.seed_incident_projection_missing)
                        continue;
                    };
                    if let Some(side_surface) =
                        data.get(&key).and_then(|face| face.surface.as_ref())
                    {
                        if let Some(side_point) = surface_point(side_surface, uv) {
                            edge_side_gap =
                                edge_side_gap.max(distance(canonical_model, side_point));
                            if crate::boolean::diag::on("LOOK_SIDE_GAP")
                                && distance(canonical_model, side_point) > 1.0e-3
                            {
                                let canonical_uv = leaves.get(geom.leaf).and_then(|leaf_solid| {
                                    edge_uv(
                                        leaf_solid,
                                        geom.canonical.1,
                                        edge_surface,
                                        geom.lo,
                                        geom.hi,
                                    )
                                });
                                let ends = canonical_uv.map(|(from, to)| {
                                    let mid = [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0];
                                    (
                                        from,
                                        to,
                                        surface_point(edge_surface, from),
                                        surface_point(edge_surface, mid),
                                        surface_point(edge_surface, to),
                                    )
                                });
                                eprintln!(
                                    "SIDEGAP canonical edge uv/points {ends:?} loop_uv={:?} net_dims={:?}",
                                    leaves
                                        .get(geom.leaf)
                                        .and_then(|leaf_solid| {
                                            leaf_solid
                                                .boundary()
                                                .faces()
                                                .get(geom.canonical.1 as usize)
                                        })
                                        .and_then(|face| face.net())
                                        .map(|net| net.loop_uv().to_vec()),
                                    (edge_surface.control_points().len(), edge_surface.control_points().first().map(|row| row.len()))
                                );
                                eprintln!(
                                    "SIDEGAP edge=({},{}) leaf={} canonical={:?} face={face} uv={uv:?} gap={:e} model={model:?} side={side_point:?} vs={other_key:?}",
                                    geom.lo,
                                    geom.hi,
                                    geom.leaf,
                                    geom.canonical,
                                    distance(canonical_model, side_point)
                                );
                            }
                        }
                    }
                    uv_incident.push((key, uv));
                }
            }
            let pair_incident: Vec<FaceKey> = uv_incident.iter().map(|(key, _)| *key).collect();
            let broadphase_miss = !pair_incident
                .iter()
                .any(|key| pair_set.contains(&sorted_pair(*key, other_key)));
            let other_crossed = crossed_set.contains(&other_key);
            seeds.push(EdgeFaceSeed {
                id: SeedId {
                    edge_leaf: geom.leaf,
                    edge_lo: geom.lo,
                    edge_hi: geom.hi,
                    other_leaf: other_key.0,
                    other_face: other_key.1,
                    root: root_index,
                },
                tau,
                model,
                uv_incident,
                uv_other,
                edge_side_gap,
                broadphase_miss,
                other_crossed,
            });
        }
    }
    // A seed whose edge lies in the plane of the other face on every side
    // (each incident face coplanar with it) is a point of an edge lying flat
    // in that face, not a transverse crossing: the coplanar pairs it would
    // start are not traced, and its arbitrary sample points along the edge
    // would split the edge differently on its two faces.
    let before_coplanar = seeds.len();
    seeds.retain(|seed| {
        let other = (seed.id.other_leaf, seed.id.other_face);
        let Some(other_surface) = data.get(&other).and_then(|face| face.surface.as_ref()) else {
            return true;
        };
        seed.uv_incident.is_empty()
            || !seed.uv_incident.iter().all(|(key, _)| {
                data.get(key)
                    .and_then(|face| face.surface.as_ref())
                    .is_some_and(|surface| coplanar_planar(surface, other_surface))
            })
    });
    if seeds.len() != before_coplanar {
        crate::boolean::witness::event_by(
            "trace",
            "coplanar_seed_dropped",
            (before_coplanar - seeds.len()) as u64,
        ); // @witness(trace.coplanar_seed_dropped)
    }
    seeds.sort_by_key(|seed| seed.id.key());
    if crate::boolean::diag::on("LOOK_SEED_ALL") {
        for seed in &seeds {
            eprintln!(
                "SEEDALL {:?} tau={:e} model={:?} uv_other={:?} incident={:?}",
                seed.id.key(),
                seed.tau,
                seed.model,
                seed.uv_other,
                seed.uv_incident
            );
        }
    }
    report.seeds = seeds.len();
    report.broadphase_misses = seeds.iter().filter(|seed| seed.broadphase_miss).count();
    report.edge_side_gap_max = seeds
        .iter()
        .map(|seed| seed.edge_side_gap)
        .fold(0.0_f64, f64::max);
    report.seeds_on_non_crossed = seeds.iter().filter(|seed| !seed.other_crossed).count();
    if std::env::var("LOOK_G2_TRACE").as_deref() == Ok("1") {
        let mut ordered: Vec<&EdgeFaceSeed> = seeds.iter().collect();
        ordered.sort_by(|left, right| right.edge_side_gap.total_cmp(&left.edge_side_gap));
        for seed in ordered.iter().take(8) {
            eprintln!(
                "G-2 seed gap {:.6e} edge=({}, {}, {}) other=({}, {}) root={} tau={:.6e} model={:?} uv_incident={:?} uv_other={:?}",
                seed.edge_side_gap,
                seed.id.edge_leaf,
                seed.id.edge_lo,
                seed.id.edge_hi,
                seed.id.other_leaf,
                seed.id.other_face,
                seed.id.root,
                seed.tau,
                seed.model,
                seed.uv_incident,
                seed.uv_other
            );
        }
    }

    let mut edge_side_residuals: BTreeMap<FaceKey, Vec<TraceResidual>> = BTreeMap::new();
    for seed in &seeds {
        if seed.edge_side_gap > tau_in {
            for (key, _) in &seed.uv_incident {
                edge_side_residuals
                    .entry(*key)
                    .or_default()
                    .push(TraceResidual {
                        kind: TraceResidualKind::EdgeSideGap,
                        distance: Some(seed.edge_side_gap),
                        detail: format!(
                            "edge ({}, {}) on leaf {} against face {}:{} gap {:.6e} > tau_in",
                            seed.id.edge_lo,
                            seed.id.edge_hi,
                            seed.id.edge_leaf,
                            seed.id.other_leaf,
                            seed.id.other_face,
                            seed.edge_side_gap
                        ),
                    });
            }
        }
    }

    crate::boolean::witness::stage_time(
        "R3.trace.seeds",
        trace_started,
        &format!("seeds={}", seeds.len()),
    );
    // P5: an edge of a face the recipe certifies co-surface with the seed's
    // other face lies ON that face (both are one carrier): every point of
    // it is a root, so its seeds name nothing. Dropped before any reader.
    let co_surface = crate::boolean::membership::co_surface_pairs(leaves);
    if !co_surface.is_empty() {
        let before = seeds.len();
        seeds.retain(|seed| {
            let other = (seed.id.other_leaf, seed.id.other_face);
            !seed
                .uv_incident
                .iter()
                .any(|(face, _)| co_surface.contains(&sorted_pair(*face, other)))
        });
        crate::boolean::witness::event_by(
            "trace",
            "co_surface_seed_dropped",
            (before - seeds.len()) as u64,
        ); // @witness(trace.co_surface_seed_dropped)
    }
    let inscribed_tangent = super::carrier::inscribed_sphere_cylinder_pairs(leaves);
    if !inscribed_tangent.is_empty() {
        let before = seeds.len();
        seeds.retain(|seed| {
            let other = (seed.id.other_leaf, seed.id.other_face);
            !seed
                .uv_incident
                .iter()
                .any(|(face, _)| inscribed_tangent.contains(&sorted_pair(*face, other)))
        });
        crate::boolean::witness::event_by(
            "trace",
            "sphere_cyl_tangent_seed_dropped",
            (before - seeds.len()) as u64,
        ); // @witness(trace.sphere_cyl_tangent_seed_dropped)
    }
    let interior_started = std::time::Instant::now();
    // Group the boundary starts by canonical pair.
    let mut groups: BTreeMap<(FaceKey, FaceKey), Vec<PairStart>> = BTreeMap::new();
    for seed in &seeds {
        let other = (seed.id.other_leaf, seed.id.other_face);
        for (incident_key, uv_incident) in &seed.uv_incident {
            let pair = sorted_pair(*incident_key, other);
            let (uv_left, uv_right) = if *incident_key == pair.0 {
                (*uv_incident, seed.uv_other)
            } else {
                (seed.uv_other, *uv_incident)
            };
            groups.entry(pair).or_default().push(PairStart {
                seed: Some(seed.id),
                uv_left,
                uv_right,
                model: seed.model,
                interior: false,
            });
        }
    }

    // Add interior starts for every pair that fails the sampled loop-free test.
    let mut all_pairs: BTreeSet<(FaceKey, FaceKey)> = groups.keys().copied().collect();
    all_pairs.extend(
        pair_set
            .iter()
            .copied()
            .filter(|(left, right)| crossed_set.contains(left) || crossed_set.contains(right)),
    );
    // The loop-free test and the interior seed search are pure per pair:
    // computed in parallel, applied in pair order (the same groups and
    // counters as the sequential loop).
    let pair_list: Vec<(FaceKey, FaceKey)> = all_pairs
        .iter()
        .copied()
        .filter(|pair| !inscribed_tangent.contains(pair))
        .collect();
    let computed = crate::boolean::contact::par_map(&pair_list, |pair| {
        let (Some(left_data), Some(right_data)) = (data.get(&pair.0), data.get(&pair.1)) else {
            return None;
        };
        let (Some(left_surface), Some(right_surface)) =
            (left_data.surface.as_ref(), right_data.surface.as_ref())
        else {
            return None;
        };
        if left_surface.is_planar() && right_surface.is_planar() {
            return Some(None);
        }
        if let (Some(li), Some(ri)) = (left_surface.span_index(), right_surface.span_index()) {
            if li.coupled_disjoint(ri) {
                return Some(None);
            }
        }
        let left_active = if let Some(li) = left_surface.span_index() {
            let Some((u, v)) = li.overlapping_uv_domain(right_surface.bbox()) else {
                return Some(None);
            };
            UvDomain { u, v }
        } else {
            left_surface.domain()
        };
        let right_active = if let Some(ri) = right_surface.span_index() {
            let Some((u, v)) = ri.overlapping_uv_domain(left_surface.bbox()) else {
                return Some(None);
            };
            UvDomain { u, v }
        } else {
            right_surface.domain()
        };
        // Loop-free certification:
        // 1. Multi-span spline x spline: outward-rounded CrossSpanJet1 monotonicity.
        //    When not certified, fall through to interior_seeds.
        // 2. Otherwise: run loop_free_in_domains; when it fails, also collect
        //    additive Plane x RationalNet scalar_ssi candidates (never used as
        //    a loop-free early return because find_span_interior_seeds drops
        //    unconverged max_depth leaves).
        if let (Some(li), Some(ri)) = (left_surface.span_index(), right_surface.span_index()) {
            let iv = |[a, b]: [f64; 2]| {
                super::interval::Interval::try_from((a.min(b), a.max(b)))
                    .unwrap_or(super::interval::Interval::EMPTY)
            };
            let box4 = [
                iv(left_active.u),
                iv(left_active.v),
                iv(right_active.u),
                iv(right_active.v),
            ];
            const DIRS: [[f64; 4]; 5] = [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
                [1.0, 1.0, 1.0, 1.0],
            ];
            if DIRS.iter().any(|&dir| {
                super::carrier_ssi::certify_monotone_no_loop(li, ri, &box4, dir).is_some()
            }) {
                crate::boolean::witness::event("trace", "loop_free_certified"); // @witness(trace.loop_free_certified)
                return Some(None);
            }
        } else if loop_free_in_domains(left_surface, left_active, right_surface, right_active) {
            return Some(None);
        }
        let mut scalar_extra_seeds: Vec<InteriorSeed> = Vec::new();
        {
            let scalar_pair = if let Some((origin, normal, _)) = left_surface.plane() {
                leaves
                    .get(pair.1 .0)
                    .and_then(|l| l.boundary().face_net(pair.1 .1 as usize))
                    .map(|net| (false, origin, normal, net))
            } else if let Some((origin, normal, _)) = right_surface.plane() {
                leaves
                    .get(pair.0 .0)
                    .and_then(|l| l.boundary().face_net(pair.0 .1 as usize))
                    .map(|net| (true, origin, normal, net))
            } else {
                None
            };
            if let Some((net_is_left, origin, normal, net)) = scalar_pair {
                if net.weights().iter().all(|&w| w.is_finite() && w > 0.0) {
                    let implicit = super::scalar_ssi::ImplicitSurface::Plane { origin, normal };
                    if let Some((_active, _culled, s_seeds)) =
                        super::scalar_ssi::analyze_net_against_implicit(net, &implicit, 8)
                    {
                        let inside_l = left_data.inside();
                        let inside_r = right_data.inside();
                        let proj_l = left_data.project();
                        let proj_r = right_data.project();
                        for s_seed in s_seeds {
                            if net_is_left {
                                let Some(p_l) = surface_point(left_surface, s_seed.uv) else {
                                    continue;
                                };
                                let Some(uv_r) = proj_r(p_l) else {
                                    continue;
                                };
                                let Some(p_r) = surface_point(right_surface, uv_r) else {
                                    continue;
                                };
                                const BOUNDARY_GUARD: f64 = 1.0e-7; // H-3: dimensionless UV boundary margin
                                let residual = distance(p_l, p_r);
                                if residual <= tau_in
                                    && inside_l(s_seed.uv)
                                    && inside_r(uv_r)
                                    && left_data.domain.distance_to_boundary(s_seed.uv)
                                        >= BOUNDARY_GUARD
                                    && right_data.domain.distance_to_boundary(uv_r)
                                        >= BOUNDARY_GUARD
                                {
                                    scalar_extra_seeds.push(InteriorSeed {
                                        uv_left: s_seed.uv,
                                        uv_right: uv_r,
                                        model: [
                                            0.5 * (p_l.x + p_r.x),
                                            0.5 * (p_l.y + p_r.y),
                                            0.5 * (p_l.z + p_r.z),
                                        ],
                                        residual,
                                    });
                                }
                            } else {
                                let Some(p_r) = surface_point(right_surface, s_seed.uv) else {
                                    continue;
                                };
                                let Some(uv_l) = proj_l(p_r) else {
                                    continue;
                                };
                                let Some(p_l) = surface_point(left_surface, uv_l) else {
                                    continue;
                                };
                                const BOUNDARY_GUARD: f64 = 1.0e-7; // H-3: dimensionless UV boundary margin
                                let residual = distance(p_l, p_r);
                                if residual <= tau_in
                                    && inside_l(uv_l)
                                    && inside_r(s_seed.uv)
                                    && left_data.domain.distance_to_boundary(uv_l) >= BOUNDARY_GUARD
                                    && right_data.domain.distance_to_boundary(s_seed.uv)
                                        >= BOUNDARY_GUARD
                                {
                                    scalar_extra_seeds.push(InteriorSeed {
                                        uv_left: uv_l,
                                        uv_right: s_seed.uv,
                                        model: [
                                            0.5 * (p_l.x + p_r.x),
                                            0.5 * (p_l.y + p_r.y),
                                            0.5 * (p_l.z + p_r.z),
                                        ],
                                        residual,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
        // Keep the original global interior-seed grid (avoiding oversampling
        // spurious retrace seeds inside a narrow active window), while skipping
        // `project_right` on points far outside `right_surface.bbox()`.
        let r_box = right_surface.bbox();
        let pad = 0.25 * super::incidence::local_span(&[r_box[0], r_box[1]]);
        let proj = right_data.project();
        let mut seeds_found = interior_seeds(
            left_surface,
            right_surface,
            left_data.inside(),
            right_data.inside(),
            move |pt| {
                if pt.x < r_box[0][0] - pad
                    || pt.x > r_box[1][0] + pad
                    || pt.y < r_box[0][1] - pad
                    || pt.y > r_box[1][1] + pad
                    || pt.z < r_box[0][2] - pad
                    || pt.z > r_box[1][2] + pad
                {
                    return None;
                }
                proj(pt)
            },
            tau_in,
        );
        for extra in scalar_extra_seeds {
            let dup = seeds_found.iter().any(|existing| {
                let d_l = (existing.uv_left[0] - extra.uv_left[0])
                    .hypot(existing.uv_left[1] - extra.uv_left[1]);
                let d_r = (existing.uv_right[0] - extra.uv_right[0])
                    .hypot(existing.uv_right[1] - extra.uv_right[1]);
                d_l <= 1.0e-3 && d_r <= 1.0e-3
            });
            if !dup {
                crate::boolean::witness::event("trace", "scalar_interior_seed_added"); // @witness(trace.scalar_interior_seed_added)
                seeds_found.push(extra);
            }
        }
        Some(Some(seeds_found))
    });
    for (pair, result) in pair_list.iter().zip(computed) {
        let Some(result) = result else {
            continue;
        };
        report.pairs_tested += 1;
        let Some(found) = result else {
            report.loop_free_pass += 1;
            continue;
        };
        report.loop_free_fail += 1;
        report.interior_seeds += found.len();
        let group = groups.entry(*pair).or_default();
        for seed in found {
            group.push(PairStart {
                seed: None,
                uv_left: seed.uv_left,
                uv_right: seed.uv_right,
                model: seed.model,
                interior: true,
            });
        }
    }

    // Trace each pair.
    let mut outcome = TraceOutcome {
        report,
        ..TraceOutcome::default()
    };
    // Condemn any crossed face whose surface failed to build so upgrade_contacts
    // cannot silently restore an uncut RegularLeaf.
    for &key in &crossed_set {
        let missing = data.get(&key).is_none_or(|d| d.surface.is_none());
        if missing {
            crate::boolean::witness::event("trace", "crossed_face_surface_missing"); // @witness(trace.crossed_face_surface_missing)
            outcome.bad_faces.insert(key);
            outcome
                .per_face_residuals
                .entry(key)
                .or_default()
                .push(TraceResidual {
                    kind: TraceResidualKind::Degenerate,
                    distance: None,
                    detail: format!(
                        "crossed face {}:{} surface could not be built",
                        key.0, key.1
                    ),
                });
        }
    }
    for &(left, right) in &pair_set {
        let (Some(a), Some(b)) = (data.get(&left), data.get(&right)) else {
            continue;
        };
        if let Some(sample) = ruled_tangent_sample(a, b).or_else(|| {
            ruled_tangent_sample(b, a).map(|mut sample| {
                sample.uv.swap(0, 1);
                if let Some(interval) = &mut sample.interval {
                    interval.swap(0, 1);
                }
                sample
            })
        }) {
            outcome.tangent_samples.insert((left, right), sample);
        } else if let Some(sample) = ruled_pair_tangent_sample(a, b).or_else(|| {
            ruled_pair_tangent_sample(b, a).map(|mut sample| {
                sample.uv.swap(0, 1);
                if let Some(interval) = &mut sample.interval {
                    interval.swap(0, 1);
                }
                sample
            })
        }) {
            outcome.tangent_samples.insert((left, right), sample);
        }
    }
    let mut tangent_pairs: BTreeSet<_> = outcome
        .tangent_samples
        .iter()
        .filter_map(|(&pair, sample)| sample.interval.map(|_| pair))
        .collect();
    let mut tangent_end_pairs = BTreeSet::new();
    if !tangent_pairs.is_empty() {
        // A certified intersection graph takes precedence over a float contact.
        let graphs: BTreeSet<_> = pairs
            .iter()
            .filter(|pair| {
                pair.outcome()
                    .chain()
                    .is_some_and(|chain| chain.graph_cell_count() > 0)
            })
            .map(|pair| sorted_pair(face_key(pair.left()), face_key(pair.right())))
            .collect();
        tangent_pairs.retain(|pair| !graphs.contains(pair));
        let by_id: BTreeMap<_, _> = seeds.iter().map(|seed| (seed.id, seed)).collect();
        for &(left, right) in &tangent_pairs {
            let Some(ends) = outcome
                .tangent_samples
                .get(&(left, right))
                .and_then(|sample| sample.interval)
            else {
                continue;
            };
            // Rim starts are matched against a planar contact face only.
            let planar = |key| {
                data.get(&key)
                    .and_then(|face| face.surface.as_ref())
                    .is_some_and(surface_is_planar)
            };
            if !planar(left) && !planar(right) {
                continue;
            }
            let (flat, ruled, uv) = if planar(left) {
                (left, right, ends[1])
            } else {
                (right, left, ends[0])
            };
            let Some(ruled_face) = data.get(&ruled) else {
                continue;
            };
            for (&pair, starts) in &groups {
                let cap = if pair.0 == flat {
                    pair.1
                } else if pair.1 == flat {
                    pair.0
                } else {
                    continue;
                };
                if cap == ruled || cap.0 != ruled.0 || starts.is_empty() || graphs.contains(&pair) {
                    continue;
                }
                let Some(cap_surface) = data.get(&cap).and_then(|face| face.surface.as_ref())
                else {
                    continue;
                };
                let Some(flat_surface) = data.get(&flat).and_then(|face| face.surface.as_ref())
                else {
                    continue;
                };
                if !surface_is_planar(cap_surface) || coplanar_planar(cap_surface, flat_surface) {
                    continue;
                }
                // Each boundary start must come from a rim edge shared with
                // the ruled patch, whose only plane root is this same end.
                let at_end = |this_uv: [f64; 2], other_uv: [f64; 2]| {
                    starts.iter().all(|start| {
                        let Some(seed) = start.seed.and_then(|id| by_id.get(&id)) else {
                            return false;
                        };
                        let id = seed.id;
                        (id.other_leaf, id.other_face) == flat
                            && id.edge_leaf == ruled.0
                            && seed.uv_on(ruled).is_some()
                            && seed.uv_on(cap).is_some()
                            && ruled_face.uv_on_authored_edge(id.edge_lo, id.edge_hi, this_uv)
                            && !ruled_face.uv_on_authored_edge(id.edge_lo, id.edge_hi, other_uv)
                    })
                };
                if at_end(uv[0], uv[1]) || at_end(uv[1], uv[0]) {
                    tangent_end_pairs.insert(pair);
                }
            }
        }
    }
    let mut degree: BTreeMap<SeedId, usize> = BTreeMap::new();
    for (key, residuals) in edge_side_residuals {
        outcome
            .per_face_residuals
            .entry(key)
            .or_default()
            .extend(residuals);
        outcome.bad_faces.insert(key);
    }
    let mut closed_model_points: Vec<Vec<Point3>> = Vec::new();
    let mut deferred_starts: Vec<((FaceKey, FaceKey), [f64; 3])> = Vec::new();
    let mut deferred_singular: Vec<((FaceKey, FaceKey), SeedId, TraceResidual)> = Vec::new();
    type DeferredInteriorSingular = ((FaceKey, FaceKey), [f64; 2], [f64; 2], TraceResidual);
    let mut deferred_interior_singular: Vec<DeferredInteriorSingular> = Vec::new();
    crate::boolean::witness::stage_time(
        "R3.trace.group_and_interior",
        interior_started,
        &format!("pairs={}", groups.len()),
    );
    let seed_index = SeedFaceIndex::new(&seeds);
    let march_started = std::time::Instant::now();
    let mut match_ns = 0u128;
    let (mut closed_ns, mut closed_checks) = (0u128, 0usize);
    let traced_pairs: Vec<(FaceKey, FaceKey)> = groups.keys().copied().collect();
    // Every start's march is a pure function of the start and the pair's
    // surfaces: computed in parallel up front (witnesses held back), then
    // the sequential loop below takes the precomputed march for each start
    // it does not skip and replays that march's witnesses. Same decisions,
    // same order, same witness totals as marching inside the loop.
    // Exact planar path. Skip speculative marching for affine-planar face
    // pairs; any pair that falls back below marches on demand.
    // Only precompute marches speculatively when `par_map` actually runs on
    // multiple threads: on a single thread, marching lazily inside the loop
    // below skips consumed exit seeds immediately (~2x fewer marches) and
    // never marches co-surface or coplanar pairs.
    let speculative: Vec<((FaceKey, FaceKey), usize)> =
        if crate::boolean::contact::par_threads() <= 1 {
            Vec::new()
        } else {
            groups
                .iter()
                .filter(|&(pair, _)| {
                    if co_surface.contains(pair)
                        || inscribed_tangent.contains(pair)
                        || tangent_pairs.contains(pair)
                        || tangent_end_pairs.contains(pair)
                    {
                        return false;
                    }
                    let ls = data.get(&pair.0).and_then(|f| f.surface.as_ref());
                    let rs = data.get(&pair.1).and_then(|f| f.surface.as_ref());
                    if let (Some(l), Some(r)) = (ls, rs) {
                        if coplanar_planar(l, r) {
                            return false;
                        }
                        if affine_planar(l) && affine_planar(r) {
                            return false;
                        }
                    }
                    true
                })
                .flat_map(|(pair, starts)| (0..starts.len()).map(move |index| (*pair, index)))
                .collect()
        };
    type Speculated = (MarchOutcome, Vec<crate::boolean::witness::Captured>);
    let computed: Vec<Option<Speculated>> =
        crate::boolean::contact::par_map(&speculative, |&(pair, index)| {
            let start = groups.get(&pair)?.get(index)?;
            let left_data = data.get(&pair.0)?;
            let right_data = data.get(&pair.1)?;
            let left_surface = left_data.surface.as_ref()?;
            let right_surface = right_data.surface.as_ref()?;
            Some(crate::boolean::witness::capture(|| {
                let direction = direction_into(
                    left_surface,
                    start.uv_left,
                    right_surface,
                    start.uv_right,
                    left_data.inside(),
                    right_data.inside(),
                );
                let mut march_cfg = march_step_config(left_surface, right_surface);
                march_cfg.start_on_boundary = !start.interior;
                march_pair_with_scalar(
                    left_surface,
                    right_surface,
                    (start.uv_left, start.uv_right),
                    direction,
                    left_data.inside(),
                    right_data.inside(),
                    (tau_in, march_cfg),
                )
            }))
        });
    type SpeculatedKey = ((FaceKey, FaceKey), usize);
    let mut precomputed: BTreeMap<SpeculatedKey, Speculated> = speculative
        .into_iter()
        .zip(computed)
        .filter_map(|(key, value)| value.map(|value| (key, value)))
        .collect();
    let loop_started = std::time::Instant::now();
    for (pair, starts) in groups {
        if tangent_end_pairs.contains(&pair) {
            crate::boolean::witness::event("trace", "ruled_tangent_endpoint"); // @witness(trace.ruled_tangent_endpoint)
            continue;
        }
        if tangent_pairs.contains(&pair) {
            crate::boolean::witness::event("trace", "ruled_tangent_no_crossing"); // @witness(trace.ruled_tangent_no_crossing)
            continue;
        }
        let offered = starts.len();
        outcome.report.starts += offered;
        let (Some(left_data), Some(right_data)) = (data.get(&pair.0), data.get(&pair.1)) else {
            outcome.report.starts_dropped_no_surface += offered;
            continue;
        };
        let (Some(left_surface), Some(right_surface)) =
            (left_data.surface.as_ref(), right_data.surface.as_ref())
        else {
            outcome.report.starts_dropped_no_surface += offered;
            continue;
        };
        if coplanar_planar(left_surface, right_surface) {
            crate::boolean::witness::event_by("trace", "coplanar_pair_skipped", offered as u64); // @witness(trace.coplanar_pair_skipped)
            continue;
        }
        // P5: a co-surface pair (one carrier, certified from the recipe's
        // nets) has no transversal curve: its overlap is bounded by the
        // other faces' traces and decided by membership's co-surface rule.
        if co_surface.contains(&pair) {
            crate::boolean::witness::event_by("trace", "co_surface_pair_skipped", offered as u64); // @witness(trace.co_surface_pair_skipped)
            continue;
        }
        if inscribed_tangent.contains(&pair) {
            crate::boolean::witness::event_by(
                "trace",
                "sphere_cyl_tangent_pair_skipped",
                offered as u64,
            ); // @witness(trace.sphere_cyl_tangent_pair_skipped)
            continue;
        }
        // Exact planar path: two affine planar faces (planar parallelograms
        // in their own parameters) meet in one straight segment whose ends
        // are the pair's seeds. With exactly two distinct seed points, the
        // curve is the chord between them, in both faces' parameters
        // exactly; no march, no interior points, no chord sag.
        let convex_domain = |data: &FaceData| match data.trim.as_ref() {
            None => true,
            Some(trim) => {
                if !trim.holes.is_empty() {
                    return false;
                }
                let poly = &trim.polygon;
                let n = poly.len();
                n >= 3 && {
                    let signs: Vec<f64> = poly
                        .iter()
                        .zip(poly.iter().cycle().skip(1))
                        .zip(poly.iter().cycle().skip(2))
                        .map(|((&a, &b), &c)| {
                            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
                        })
                        .filter(|cross| cross.abs() > 1.0e-15)
                        .collect();
                    signs.iter().all(|c| *c > 0.0) || signs.iter().all(|c| *c < 0.0)
                }
            }
        };
        if affine_planar(left_surface)
            && affine_planar(right_surface)
            && convex_domain(left_data)
            && convex_domain(right_data)
        {
            let on_pair: Vec<&EdgeFaceSeed> = seed_index
                .touching(pair.0)
                .iter()
                .filter_map(|&index| seeds.get(index))
                .filter(|seed| seed.uv_on(pair.0).is_some() && seed.uv_on(pair.1).is_some())
                .collect();
            let mut points: Vec<&EdgeFaceSeed> = Vec::new();
            for seed in &on_pair {
                // Deduplicate coincident seeds at the exact band (not `same_point`,
                // which at extent 10 is ~1.1e-5 and merges distinct ends of a 1e-6 chord).
                if !points.iter().any(|kept| {
                    distance(point3(kept.model), point3(seed.model))
                        <= super::incidence::exact_at(&[kept.model, seed.model])
                }) {
                    points.push(seed);
                }
            }
            if let [a, b] = points.as_slice() {
                // The chord must stay inside both faces' domains (their trim
                // polygons): with a seed missed by the root search, two
                // remaining seeds can bound a segment that leaves a face
                // (a loft's trimmed end cap), and the march is kept.
                let inside_both = |a0: [f64; 2], b0: [f64; 2], a1: [f64; 2], b1: [f64; 2]| {
                    let (in_left, in_right) = (left_data.inside(), right_data.inside());
                    // Strictly inside: the midpoint offset a hair to both
                    // sides stays inside each face, so a chord riding a
                    // border (square side or trim edge) is not a crossing.
                    let straddles =
                        |p: [f64; 2], q: [f64; 2], inside: &dyn Fn([f64; 2]) -> bool| {
                            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                            let len = (dx * dx + dy * dy).sqrt();
                            if !len.gt(&0.0) {
                                return false;
                            }
                            // Use 1e-9 (matching `same_side` below) so a border-riding
                            // chord is rejected while a 1e-6 thin slab at UV offset ~1e-7
                            // still takes the exact 2-point planar chord instead of
                            // falling back to a 12-step curved march.
                            let (nx, ny) = (-dy / len * 1.0e-9, dx / len * 1.0e-9);
                            let mid = [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
                            inside([mid[0] + nx, mid[1] + ny]) && inside([mid[0] - nx, mid[1] - ny])
                        };
                    straddles(a0, b0, &in_left)
                        && straddles(a1, b1, &in_right)
                        && (1..16).all(|step| {
                            let t = step as f64 / 16.0;
                            let lerp = |p: [f64; 2], q: [f64; 2]| {
                                [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]
                            };
                            in_left(lerp(a0, b0)) && in_right(lerp(a1, b1))
                        })
                };
                if let (Some(a0), Some(a1), Some(b0), Some(b1), true) = (
                    a.uv_on(pair.0),
                    a.uv_on(pair.1),
                    b.uv_on(pair.0),
                    b.uv_on(pair.1),
                    match (
                        a.uv_on(pair.0),
                        a.uv_on(pair.1),
                        b.uv_on(pair.0),
                        b.uv_on(pair.1),
                    ) {
                        (Some(a0), Some(a1), Some(b0), Some(b1)) => {
                            // Both ends on one side of either face's square:
                            // an edge contact riding the border, not a
                            // crossing; the march's handling is kept.
                            const UV_SIDE_TOL: f64 = 1.0e-9; // H-3: dimensionless unit-square border tolerance
                            let same_side = |p: [f64; 2], q: [f64; 2]| {
                                p.iter().zip(&q).any(|(&pk, &qk)| {
                                    (pk.abs() <= UV_SIDE_TOL && qk.abs() <= UV_SIDE_TOL)
                                        || ((pk - 1.0).abs() <= UV_SIDE_TOL
                                            && (qk - 1.0).abs() <= UV_SIDE_TOL)
                                })
                            };
                            !same_side(a0, b0) && !same_side(a1, b1) && inside_both(a0, b0, a1, b1)
                        }
                        _ => false,
                    },
                ) {
                    crate::boolean::witness::event("trace", "planar_exact_chord"); // @witness(trace.planar_exact_chord)
                    if crate::boolean::diag::on("LOOK_PLANAR_PATH_DUMP") {
                        eprintln!(
                            "PLANARPATH pair={:?} seeds={} points={} a={:?}@{:?} b={:?}@{:?} uv0={:?}->{:?} uv1={:?}->{:?}",
                            pair, on_pair.len(), points.len(), a.id.key(), a.model, b.id.key(), b.model, a0, b0, a1, b1
                        );
                    }
                    let (left, right) = (vec![a0, b0], vec![a1, b1]);
                    outcome
                        .per_face
                        .entry(pair.0)
                        .or_default()
                        .push(left.clone());
                    outcome
                        .per_face
                        .entry(pair.1)
                        .or_default()
                        .push(right.clone());
                    *degree.entry(a.id).or_insert(0) += 1;
                    *degree.entry(b.id).or_insert(0) += 1;
                    outcome.report.open_curves += 1;
                    outcome.report.arcs += 1;
                    outcome.arcs.push(TraceArc {
                        pair,
                        left_points: left,
                        right_points: right,
                        start: Some(a.id),
                        end: Some(b.id),
                        closed: false,
                        unmatched: false,
                        stop: "planar_exact",
                        eta: 0.0,
                    });
                    continue;
                }
            }
            crate::boolean::witness::event("trace", "planar_exact_fallback"); // @witness(trace.planar_exact_fallback)
        }
        // Two planar faces whose charts are rational (a loft's disk cap):
        // still one straight segment between the pair's two seed points,
        // but curved in the rational chart, so its points are the chord's,
        // inverted into each chart. The march is not used: a rational cap
        // has chart corners on its smooth rim where the derivatives are
        // parallel, and a march into one stalls at the step floor.
        if surface_is_planar(left_surface)
            && surface_is_planar(right_surface)
            && !(affine_planar(left_surface) && affine_planar(right_surface))
            && convex_domain(left_data)
            && convex_domain(right_data)
        {
            if let Some(arc) =
                planar_rational_chord(pair, &seed_index, &seeds, left_data, right_data)
            {
                crate::boolean::witness::event("trace", "planar_rational_chord"); // @witness(trace.planar_rational_chord)
                outcome
                    .per_face
                    .entry(pair.0)
                    .or_default()
                    .push(arc.left_points.clone());
                outcome
                    .per_face
                    .entry(pair.1)
                    .or_default()
                    .push(arc.right_points.clone());
                if let Some(id) = arc.start {
                    *degree.entry(id).or_insert(0) += 1;
                }
                if let Some(id) = arc.end {
                    *degree.entry(id).or_insert(0) += 1;
                }
                outcome.report.open_curves += 1;
                outcome.report.max_eta = outcome.report.max_eta.max(arc.eta);
                outcome.report.arcs += 1;
                outcome.arcs.push(arc);
                continue;
            }
        }
        let mut consumed: BTreeSet<SeedId> = BTreeSet::new();
        let mut ordered: Vec<(usize, PairStart)> = starts.into_iter().enumerate().collect();
        ordered.sort_by_key(|(_, start)| match start.seed {
            Some(seed) => (0usize, seed.key(), start.interior),
            None => (1usize, (0, 0, 0, 0, 0, 0), start.interior),
        });
        for (start_index, start) in ordered {
            if let Some(seed) = start.seed {
                if consumed.contains(&seed) {
                    outcome.report.starts_dropped_consumed += 1;
                    continue;
                }
            } else {
                let closed_started = std::time::Instant::now();
                closed_checks += 1;
                let closest = closed_model_points
                    .iter()
                    .flat_map(|points| points.iter())
                    .map(|point| distance(*point, point3(start.model)))
                    .fold(f64::INFINITY, f64::min);
                closed_ns += closed_started.elapsed().as_nanos();
                let pair_span =
                    super::incidence::local_span(&[left_surface.bbox()[0], left_surface.bbox()[1]])
                        .min(super::incidence::local_span(&[
                            right_surface.bbox()[0],
                            right_surface.bbox()[1],
                        ]));
                let close_tol = tau_in
                    .min(0.1 * pair_span)
                    .max(super::incidence::same_point(&[start.model]));
                let close_to_existing = closest <= close_tol;
                crate::boolean::witness::margin("trace.close_to_existing", closest, close_tol); // @witness(trace.close_to_existing)
                if close_to_existing {
                    crate::boolean::witness::event("trace", "start_dropped_close_to_existing"); // @witness(trace.start_dropped_close_to_existing)
                    outcome.report.starts_dropped_close += 1;
                    continue;
                }
            }
            if crate::boolean::diag::on("LOOK_PERF_CENSUS") {
                crate::boolean::witness::event_by(
                    "perf_march",
                    perf_pair_class(left_surface, right_surface),
                    1,
                );
            }
            let marched = match precomputed.remove(&(pair, start_index)) {
                Some((marched, captured)) => {
                    crate::boolean::witness::replay(&captured);
                    marched
                }
                None => {
                    let direction = direction_into(
                        left_surface,
                        start.uv_left,
                        right_surface,
                        start.uv_right,
                        left_data.inside(),
                        right_data.inside(),
                    );
                    let mut march_cfg = march_step_config(left_surface, right_surface);
                    march_cfg.start_on_boundary = !start.interior;
                    march_pair_with_scalar(
                        left_surface,
                        right_surface,
                        (start.uv_left, start.uv_right),
                        direction,
                        left_data.inside(),
                        right_data.inside(),
                        (tau_in, march_cfg),
                    )
                }
            };
            let stop = marched.stop;
            let closed = stop == MarchStop::ClosedLoop;
            // A closed curve encloses something: its far side lies well away
            // from where it closes. One that closes about as far from its
            // start as it ever got is a march that stopped early.
            let (closing_gap, extent) = if closed {
                let model: Vec<Point3> = marched
                    .points
                    .iter()
                    .filter_map(|point| surface_point(left_surface, point.uv0))
                    .collect();
                match (model.first(), model.last()) {
                    (Some(first), Some(last)) => (
                        distance(*first, *last),
                        model
                            .iter()
                            .map(|p| distance(*first, *p))
                            .fold(0.0, f64::max),
                    ),
                    _ => (0.0, 0.0),
                }
            } else {
                (0.0, 0.0)
            };
            let closed_unverified = closed && closing_gap > 0.25 * extent;
            crate::boolean::witness::event_if("trace", "closed_loop_unverified", closed_unverified); // @witness(trace.closed_loop_unverified)
            crate::boolean::dlog::record("trace", "march_stop")
                .outcome(if closed_unverified {
                    "closed_unverified"
                } else {
                    stop.label()
                })
                .face(pair.0)
                .gap(closing_gap, "extent", extent)
                .point(start.model)
                .text(|| {
                    format!(
                        "pair {:?} start {:?} boundary {} steps {} length {:.6e} points {}",
                        pair,
                        start.seed.map(|seed| seed.key()),
                        !start.interior,
                        marched.steps,
                        marched.length,
                        marched.points.len()
                    )
                })
                .emit();
            // An exit whose only candidate was another pair's seed beyond
            // the band keeps a fresh name at the march point: not unmatched.
            let mut fresh_exit = false;
            let matched = if matches!(stop, MarchStop::LeftDomain | MarchStop::PartnerDomain) {
                let match_started = std::time::Instant::now();
                let found = match_exit_seed(
                    &pair,
                    stop,
                    &marched,
                    (&seeds, &seed_index),
                    (left_data, right_data),
                    tau_in,
                    &mut fresh_exit,
                );
                match_ns += match_started.elapsed().as_nanos();
                found
            } else {
                None
            };
            let mut left_points: Vec<[f64; 2]> = marched.points.iter().map(|p| p.uv0).collect();
            let mut right_points: Vec<[f64; 2]> = marched.points.iter().map(|p| p.uv1).collect();
            if let Some(end_seed) = matched {
                if let Some(uv) = end_seed.uv_on(pair.0) {
                    if let Some(last) = left_points.last_mut() {
                        *last = uv;
                    }
                }
                if let Some(uv) = end_seed.uv_on(pair.1) {
                    if let Some(last) = right_points.last_mut() {
                        *last = uv;
                    }
                }
            }
            let unmatched = matches!(stop, MarchStop::LeftDomain | MarchStop::PartnerDomain)
                && matched.is_none()
                && !fresh_exit;
            crate::boolean::witness::event_if(
                "trace",
                "exit_fresh_name",
                matched.is_none() && fresh_exit,
            ); // @witness(trace.exit_fresh_name)
            let singular = stop == MarchStop::Singular;
            if closed {
                outcome.report.marched_closed += 1;
            } else if matched.is_some() {
                outcome.report.marched_matched += 1;
            } else if unmatched {
                outcome.report.marched_unmatched += 1;
            } else if singular {
                outcome.report.marched_singular += 1;
            } else {
                outcome.report.marched_other_stop += 1;
            }
            let success = !marched.points.is_empty()
                && (closed
                    || matched.is_some()
                    || matches!(stop, MarchStop::LeftDomain | MarchStop::PartnerDomain));
            let typed_stop = stop.label();
            if unmatched {
                outcome.report.unmatched_exit += 1;
                outcome.report.unmatched_items.push(format!(
                    "{}:{} x {}:{} start={:?} stop={}",
                    pair.0 .0,
                    pair.0 .1,
                    pair.1 .0,
                    pair.1 .1,
                    start.seed.map(|seed| seed.key()),
                    typed_stop
                ));
                if std::env::var("LOOK_G2_TRACE").as_deref() == Ok("1") {
                    let exit_face = if stop == MarchStop::LeftDomain {
                        pair.0
                    } else {
                        pair.1
                    };
                    let exit_uv = marched.points.last().map(|point| {
                        if exit_face == pair.0 {
                            point.uv0
                        } else {
                            point.uv1
                        }
                    });
                    eprintln!(
                        "G-2 unmatched pair={:?} start={:?} stop={} exit_face={:?} exit_uv={:?}",
                        pair,
                        start.seed.map(|seed| seed.key()),
                        typed_stop,
                        exit_face,
                        exit_uv
                    );
                    for point in &marched.points {
                        eprintln!("G-2 march uv0={:?} uv1={:?}", point.uv0, point.uv1);
                    }
                    if let Some(exit_uv) = exit_uv {
                        let surface = if exit_face == pair.0 {
                            left_data.surface.as_ref()
                        } else {
                            right_data.surface.as_ref()
                        };
                        if let Some(surface) = surface {
                            if let Some(point) = surface_point(surface, exit_uv) {
                                let mut near: Vec<(f64, SeedId, [f64; 2])> = seeds
                                    .iter()
                                    .filter_map(|seed| {
                                        seed.uv_on(exit_face).map(|uv| {
                                            (distance(point3(seed.model), point), seed.id, uv)
                                        })
                                    })
                                    .collect();
                                near.sort_by(|left, right| left.0.total_cmp(&right.0));
                                let exit_domain = if exit_face == pair.0 {
                                    left_data.domain
                                } else {
                                    right_data.domain
                                };
                                let exit_edge = exit_domain.nearest_side(exit_uv);
                                let same: Vec<&(f64, SeedId, [f64; 2])> = near
                                    .iter()
                                    .filter(|entry| exit_domain.nearest_side(entry.2) == exit_edge)
                                    .collect();
                                eprintln!(
                                    "G-2 unmatched exit_edge={} same_edge_seeds={}",
                                    exit_edge,
                                    same.len()
                                );
                                for entry in same.iter().take(4) {
                                    eprintln!(
                                        "G-2 unmatched same d={:.6e} seed={:?} uv={:?}",
                                        entry.0, entry.1, entry.2
                                    );
                                }
                                for entry in near.iter().take(2) {
                                    eprintln!(
                                        "G-2 unmatched nearest d={:.6e} seed={:?} uv={:?} edge={}",
                                        entry.0,
                                        entry.1,
                                        entry.2,
                                        exit_domain.nearest_side(entry.2)
                                    );
                                }
                            }
                        }
                    }
                }
            }
            if singular {
                outcome.report.singular += 1;
                outcome.report.singular_items.push(format!(
                    "{}:{} x {}:{}",
                    pair.0 .0, pair.0 .1, pair.1 .0, pair.1 .1
                ));
            }
            if closed {
                outcome.report.closed_curves += 1;
                let path: Vec<Point3> = marched
                    .points
                    .iter()
                    .filter_map(|point| surface_point(left_surface, point.uv0))
                    .collect();
                if !path.is_empty() {
                    closed_model_points.push(path);
                }
            } else if success {
                outcome.report.open_curves += 1;
            }
            if let Some(seed) = start.seed {
                consumed.insert(seed);
                if let Some(end_seed) = matched {
                    consumed.insert(end_seed.id);
                }
                if let Some(end_seed) = matched {
                    *degree.entry(end_seed.id).or_insert(0) += 1;
                }
                *degree.entry(seed).or_insert(0) += 1;
            }
            let usable = success && left_points.len() >= 2 && right_points.len() >= 2;
            // A march that stalls (step floor) while running ALONG one face's
            // border is an authored edge of that face lying in the other face
            // (edge-on-face), not a transversal curve: the edge-chord producer
            // carries that contact from the edge's own seeds, and the stall is
            // the corrector losing the side at a domain clip. It is not a
            // residual that condemns both faces (hypercar body 1:748 x 14:24,
            // glazing 0:313 x 1:279: every partner uv on v = 1).
            if !success
                && stop == MarchStop::StepFloor
                && marched.points.len() >= 2
                && (border_run(&left_points) || border_run(&right_points))
            {
                crate::boolean::witness::event("trace", "border_run_stall_dropped"); // @witness(trace.border_run_stall_dropped)
                continue;
            }
            // A SINGULAR start (parallel normals) on the border of BOTH faces'
            // charts is a tangent boundary touch: two faces continuing one
            // surface across their shared edge (coaxial lofts of equal radius
            // meeting end to end; gridshell coaxial_pair), touching only along
            // that edge. There is no transversal curve to trace; it is not a
            // residual that condemns both faces. Chart borders: the unit
            // square's sides and a triangle chart's diagonal u = v.
            let on_border = |uv: [f64; 2], fdata: &FaceData| {
                let dom = fdata
                    .surface
                    .as_ref()
                    .map(surface_domain_of)
                    .unwrap_or(UvDomain::UNIT);
                let u_span = (dom.u[1] - dom.u[0]).abs().max(1.0e-12); // H-3: non-zero UV span floor
                let v_span = (dom.v[1] - dom.v[0]).abs().max(1.0e-12); // H-3: non-zero UV span floor
                let surf_span = fdata
                    .surface
                    .as_ref()
                    .map(|s| {
                        let [lo, hi] = s.bbox();
                        super::incidence::local_span(&[lo, hi])
                    })
                    .unwrap_or(1.0)
                    .max(1.0e-12); // H-3: non-zero surface span floor
                let arith_uv = (8.0
                    * super::incidence::ArithmeticBound::of_coords(&[start.model]).as_f64()
                    / surf_span)
                    .min(1.0e-5); // H-3: dimensionless UV arithmetic cap
                let uv_tol = 1.0e-9_f64.max(arith_uv); // H-3: dimensionless UV border ratio
                let eps_u = uv_tol * u_span;
                let eps_v = uv_tol * v_span;
                if let Some(trim) = fdata.trim.as_ref() {
                    let poly = &trim.polygon;
                    for (&a, &b) in poly.iter().zip(poly.iter().cycle().skip(1)) {
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let len2 = dx * dx + dy * dy;
                        if len2 > 0.0 {
                            let t = (((uv[0] - a[0]) * dx + (uv[1] - a[1]) * dy) / len2)
                                .clamp(0.0, 1.0);
                            let px = a[0] + t * dx;
                            let py = a[1] + t * dy;
                            if ((uv[0] - px) / eps_u).hypot((uv[1] - py) / eps_v) <= 1.0 {
                                return true;
                            }
                        }
                    }
                    return false;
                }
                (uv[0] - dom.u[0]).abs() <= eps_u
                    || (uv[0] - dom.u[1]).abs() <= eps_u
                    || (uv[1] - dom.v[0]).abs() <= eps_v
                    || (uv[1] - dom.v[1]).abs() <= eps_v
            };
            let border_point_touch = if marched.points.len() <= 1 {
                on_border(start.uv_left, left_data) && on_border(start.uv_right, right_data)
            } else if marched.points.len() == 2 {
                let l_all = left_points.iter().all(|&uv| on_border(uv, left_data));
                let r_all = right_points.iter().all(|&uv| on_border(uv, right_data));
                l_all && r_all && marched.length <= super::incidence::same_point(&[start.model])
            } else {
                false
            };
            if singular && !success && border_point_touch {
                crate::boolean::witness::event("trace", "tangent_boundary_touch_dropped"); // @witness(trace.tangent_boundary_touch_dropped)
                continue;
            }
            // A SINGULAR start that cannot take a step at a seed (a band
            // tangent to the partner along the authored edge the seed lies
            // on) is decided after every pair is traced: when a traced arc of
            // the SAME pair starts or ends at the SAME seed (the seed chord
            // along that edge), the curve network carries the contact and
            // the faces are not condemned (gridshell sliver5_edge_only; F1
            // power_unit m012 knot 10). Identity, not distance.
            let short_stall = stop == MarchStop::StepFloor
                && !success
                && (marched.points.len() <= 2 || marched.length <= tau_in);
            if (singular && !success && (marched.points.len() <= 2 || marched.length <= tau_in))
                || short_stall
            {
                let kind = if singular {
                    TraceResidualKind::Singular
                } else {
                    TraceResidualKind::Degenerate
                };
                let make_residual = || TraceResidual {
                    kind,
                    distance: Some(marched.eta),
                    detail: format!(
                        "{}:{} x {}:{} trace stopped {} after {} points, eta {:.6e}",
                        pair.0 .0,
                        pair.0 .1,
                        pair.1 .0,
                        pair.1 .1,
                        typed_stop,
                        marched.points.len(),
                        marched.eta
                    ),
                };
                if let Some(seed) = start.seed {
                    deferred_singular.push((pair, seed, make_residual()));
                    continue;
                } else if face_on_one_side_near(left_data, start.uv_left, right_data)
                    || face_on_one_side_near(right_data, start.uv_right, left_data)
                {
                    // An interior seed on a pure one-sided tangency (e.g. a
                    // concentric sphere inscribed in a tilted equal-radius
                    // cylinder) has no transversal branch to march.
                    crate::boolean::witness::event("trace", "singular_point_touch_dropped"); // @witness(trace.singular_point_touch_dropped)
                    continue;
                } else if !short_stall {
                    // Defer interior singular starts too: at a transverse
                    // figure-8 / Steinmetz tangency away from seams, an
                    // interior seed can land dead-center on the singular
                    // crossing while boundary-seeded arcs of the same pair
                    // already trace all branches through it.
                    deferred_interior_singular.push((
                        pair,
                        start.uv_left,
                        start.uv_right,
                        make_residual(),
                    ));
                    continue;
                }
            }
            if singular
                && !success
                && (face_on_one_side_near(left_data, start.uv_left, right_data)
                    || face_on_one_side_near(right_data, start.uv_right, left_data))
            {
                crate::boolean::witness::event("trace", "singular_point_touch_dropped"); // @witness(trace.singular_point_touch_dropped)
                continue;
            }
            let residual_kind = if unmatched {
                Some(TraceResidualKind::UnmatchedExit)
            } else if singular {
                Some(TraceResidualKind::Singular)
            } else if stop == MarchStop::OffIntersection {
                Some(TraceResidualKind::OffIntersection)
            } else if !usable {
                Some(TraceResidualKind::Degenerate)
            } else {
                None
            };
            if let Some(kind) = residual_kind {
                if crate::boolean::diag::on("LOOK_RESIDUAL_XYZ") {
                    eprintln!(
                        "RESIDUAL {kind:?} pair={pair:?} stop={typed_stop} points={} start_model={:?} start_seed={:?} first_uv={:?}/{:?}",
                        marched.points.len(),
                        start.model,
                        start.seed,
                        left_points.first(),
                        right_points.first()
                    );
                }
                let residual = TraceResidual {
                    kind,
                    distance: Some(marched.eta),
                    detail: format!(
                        "{}:{} x {}:{} trace stopped {} after {} points, eta {:.6e}",
                        pair.0 .0,
                        pair.0 .1,
                        pair.1 .0,
                        pair.1 .1,
                        typed_stop,
                        marched.points.len(),
                        marched.eta
                    ),
                };
                outcome
                    .per_face_residuals
                    .entry(pair.0)
                    .or_default()
                    .push(residual.clone());
                outcome
                    .per_face_residuals
                    .entry(pair.1)
                    .or_default()
                    .push(residual);
            }
            if !usable {
                // A start that cannot take one step (a point contact, or a
                // near-tangent start) is decided after every pair is traced:
                // when its point is already an endpoint of a traced arc on one
                // of its faces, the curve network carries it and the faces are
                // not condemned (ladder/16: the hoop stay ends flush on skin
                // face 2885; face 141 meets it in one point).
                if residual_kind == Some(TraceResidualKind::Degenerate) && marched.points.len() <= 1
                {
                    deferred_starts.push((pair, start.model));
                } else {
                    outcome.bad_faces.insert(pair.0);
                    outcome.bad_faces.insert(pair.1);
                }
                continue;
            }
            // A curve that only grazes a face along its border (a plane
            // touching a rim at one point meets the surface in a curve tangent
            // to the border there) is followed within tolerance of that border
            // and leaves where no seed waits. The contact is the point, not
            // the arc: an unmatched arc lying on one border side of either
            // face is dropped.
            if unmatched {
                let hugs = |domain: UvDomain, points: &[[f64; 2]]| {
                    let span = (domain.u[1] - domain.u[0])
                        .abs()
                        .max((domain.v[1] - domain.v[0]).abs());
                    domain.side_of_points(points, 1.0e-5 * span).is_some()
                };
                if hugs(left_data.domain, &left_points) || hugs(right_data.domain, &right_points) {
                    crate::boolean::witness::event("trace", "border_graze_dropped"); // @witness(trace.border_graze_dropped)
                    continue;
                }
            }
            if left_points.first() == left_points.last() && left_points.len() > 2 {
                left_points.pop();
            }
            if right_points.first() == right_points.last() && right_points.len() > 2 {
                right_points.pop();
            }
            outcome
                .per_face
                .entry(pair.0)
                .or_default()
                .push(left_points.clone());
            outcome
                .per_face
                .entry(pair.1)
                .or_default()
                .push(right_points.clone());
            outcome.report.max_eta = outcome.report.max_eta.max(marched.eta);
            outcome.report.arcs += 1;
            outcome.arcs.push(TraceArc {
                pair,
                left_points,
                right_points,
                start: start.seed,
                end: matched.map(|seed| seed.id),
                closed,
                unmatched,
                stop: typed_stop,
                eta: marched.eta,
            });
        }
    }
    // A pair left with exactly two seeds that no non-degenerate arc of the
    // pair uses gets the chord between them as its arc, when the chord's
    // midpoint lies on both surfaces within tau_in. A curve this short is its
    // own chord far inside tolerance; the marcher cannot take it when its
    // first corrector fails (ladder/16: stay face 141 is a triangle carried as
    // a quad with a collapsed edge, and the 0.006 mm curve where the skin
    // plane x=-1980 cuts it, between seeds on its edges 74-76 and 74-77, was
    // emitted only as a zero-length arc; the face then had no arc at all).
    // The arcs of each pair (arcs this loop adds belong to the pair being
    // processed, never revisited) and each face's seeds (`uv_on(face)` holds
    // exactly for the seeds SeedFaceIndex lists): the same arcs and seeds,
    // in the same order, without scanning all of them per pair.
    let mut arcs_by_pair: BTreeMap<(FaceKey, FaceKey), Vec<usize>> = BTreeMap::new();
    for (index, arc) in outcome.arcs.iter().enumerate() {
        arcs_by_pair.entry(arc.pair).or_default().push(index);
    }
    for pair in &traced_pairs {
        if tangent_pairs.contains(pair)
            || tangent_end_pairs.contains(pair)
            || inscribed_tangent.contains(pair)
        {
            continue;
        }
        // A coplanar pair meets in an area: its two free seeds are edges of
        // one leaf lying in the other's plane, not the ends of a curve (the
        // marcher skips the pair for the same reason). Chording them made a
        // line across the shared plane that crosses real arcs at points no
        // other face has (suspension_rear m000: faces 3:1 and 6:1, offsets
        // 1.4e-10 mm apart, got arc 2573 from seed 0x185 to 0x584).
        if let (Some(left), Some(right)) = (
            data.get(&pair.0).and_then(|face| face.surface.as_ref()),
            data.get(&pair.1).and_then(|face| face.surface.as_ref()),
        ) {
            if coplanar_planar(left, right) {
                crate::boolean::witness::event("trace", "chord_coplanar_pair_skipped"); // @witness(trace.chord_coplanar_pair_skipped)
                continue;
            }
        }
        let used: BTreeSet<SeedId> = arcs_by_pair
            .get(pair)
            .into_iter()
            .flatten()
            .filter_map(|&index| outcome.arcs.get(index))
            // An arc from a seed back to the same seed is degenerate (a point
            // contact); its seed is not used by a curve.
            .filter(|arc| arc.start.is_none() || arc.start != arc.end)
            .flat_map(|arc| [arc.start, arc.end])
            .flatten()
            .collect();
        let free: Vec<&EdgeFaceSeed> = seed_index
            .touching(pair.0)
            .iter()
            .filter_map(|&index| seeds.get(index))
            .filter(|seed| seed.uv_on(pair.0).is_some() && seed.uv_on(pair.1).is_some())
            .filter(|seed| !used.contains(&seed.id))
            .collect();
        let chord_trace = std::env::var("LOOK_CHORD_TRACE").as_deref() == Ok("1");
        if chord_trace && !free.is_empty() {
            eprintln!(
                "CHORD pair={:?} free={:?}",
                pair,
                free.iter()
                    .map(|seed| (seed.id.key(), seed.model))
                    .collect::<Vec<_>>()
            );
        }
        // Two seeds at one point are one point (H-3, below): an edge-edge
        // crossing seeded from both edges (the band's own edge E against the
        // face, and the face's edge against the band, root_onto_side) must
        // not make the pair look odd.
        let free: Vec<&EdgeFaceSeed> = {
            let mut kept: Vec<&EdgeFaceSeed> = Vec::new();
            for seed in free {
                if kept.iter().any(|k| {
                    distance(point3(k.model), point3(seed.model))
                        <= super::incidence::same_point(&[k.model, seed.model])
                }) {
                    crate::boolean::witness::event("trace", "free_seed_coincident"); // @witness(trace.free_seed_coincident)
                    continue;
                }
                kept.push(seed);
            }
            kept
        };
        let [a, b] = free.as_slice() else {
            crate::boolean::witness::event_if(
                "trace",
                "chord_pair_odd",
                free.len() == 1 || free.len() > 2,
            ); // @witness(trace.chord_pair_odd)
            continue;
        };
        let (Some(a0), Some(a1), Some(b0), Some(b1)) = (
            a.uv_on(pair.0),
            a.uv_on(pair.1),
            b.uv_on(pair.0),
            b.uv_on(pair.1),
        ) else {
            continue;
        };
        // Two seeds at one point (an edge-edge crossing) are not a curve.
        // H-3: dimensionless fraction of tau_in, far below any traced step.
        if distance(point3(a.model), point3(b.model))
            <= super::incidence::same_point(&[a.model, b.model])
        {
            crate::boolean::witness::event("trace", "chord_pair_coincident"); // @witness(trace.chord_pair_coincident)
            continue;
        }
        let (Some(left), Some(right)) = (
            data.get(&pair.0).and_then(|face| face.surface.as_ref()),
            data.get(&pair.1).and_then(|face| face.surface.as_ref()),
        ) else {
            continue;
        };
        let middle = point3([
            0.5 * (a.model[0] + b.model[0]),
            0.5 * (a.model[1] + b.model[1]),
            0.5 * (a.model[2] + b.model[2]),
        ]);
        let mid = |p: [f64; 2], q: [f64; 2]| [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
        let gaps = (
            surface_point(left, mid(a0, b0)).map(|point| distance(point, middle)),
            surface_point(right, mid(a1, b1)).map(|point| distance(point, middle)),
        );
        let (Some(gap_left), Some(gap_right)) = gaps else {
            continue;
        };
        crate::boolean::witness::margin("trace.chord_arc", gap_left.max(gap_right), tau_in); // @witness(trace.chord_arc)
        if chord_trace {
            eprintln!(
                "CHORD pair={:?} gaps=({:.3e},{:.3e}) uv_left {:?}->{:?} uv_right {:?}->{:?}",
                pair, gap_left, gap_right, a0, b0, a1, b1
            );
        }
        let (mut left_pts, mut right_pts, mut chord_gap) =
            (vec![a0, b0], vec![a1, b1], gap_left.max(gap_right));
        if chord_gap > tau_in {
            // A straight 3D segment lying on both surfaces (e.g. a cylinder
            // generator tangent to a planar triangle chart whose bilinear UV
            // map is non-affine) can have a large UV-midpoint bow even though
            // the 3D line lies on both surfaces to machine precision. Subdivide
            // the 3D chord and invert each sample onto both charts; accept only
            // when every sample and every sub-segment UV midpoint stays within
            // `tau_in` of the 3D line.
            const SUB: usize = 8;
            let project_line = |surf: &SharedSurface, u_start: [f64; 2], u_end: [f64; 2]| {
                let mut pts = Vec::with_capacity(SUB + 1);
                pts.push(u_start);
                let mut max_gap = 0.0f64;
                for k in 1..SUB {
                    let t = k as f64 / SUB as f64;
                    let target = point3([
                        a.model[0] + t * (b.model[0] - a.model[0]),
                        a.model[1] + t * (b.model[1] - a.model[1]),
                        a.model[2] + t * (b.model[2] - a.model[2]),
                    ]);
                    let hint = [
                        u_start[0] + t * (u_end[0] - u_start[0]),
                        u_start[1] + t * (u_end[1] - u_start[1]),
                    ];
                    let (u, v) = surf
                        .search_nearest_parameter(target, Some((hint[0], hint[1])), 20)
                        .or_else(|| surf.search_nearest_parameter(target, None, 20))?;
                    let dom = surface_domain_of(surf);
                    let u_pad = 1.0e-6 * (dom.u[1] - dom.u[0]).abs(); // H-3: dimensionless UV domain margin
                    let v_pad = 1.0e-6 * (dom.v[1] - dom.v[0]).abs(); // H-3: dimensionless UV domain margin
                    if !(dom.u[0] - u_pad..=dom.u[1] + u_pad).contains(&u)
                        || !(dom.v[0] - v_pad..=dom.v[1] + v_pad).contains(&v)
                    {
                        return None;
                    }
                    let uv = [u.clamp(dom.u[0], dom.u[1]), v.clamp(dom.v[0], dom.v[1])];
                    let pt = surface_point(surf, uv)?;
                    let g = distance(pt, target);
                    if g > tau_in {
                        return None;
                    }
                    max_gap = max_gap.max(g);
                    pts.push(uv);
                }
                pts.push(u_end);
                for (k, (&p0, &p1)) in pts.iter().zip(pts.iter().skip(1)).enumerate() {
                    let t = (k as f64 + 0.5) / SUB as f64;
                    let target = point3([
                        a.model[0] + t * (b.model[0] - a.model[0]),
                        a.model[1] + t * (b.model[1] - a.model[1]),
                        a.model[2] + t * (b.model[2] - a.model[2]),
                    ]);
                    let pt = surface_point(surf, mid(p0, p1))?;
                    let g = distance(pt, target);
                    if g > tau_in {
                        return None;
                    }
                    max_gap = max_gap.max(g);
                }
                Some((pts, max_gap))
            };
            if let (Some((lp, gl)), Some((rp, gr))) =
                (project_line(left, a0, b0), project_line(right, a1, b1))
            {
                left_pts = lp;
                right_pts = rp;
                chord_gap = gl.max(gr);
            }
        }
        if chord_gap > tau_in {
            crate::boolean::witness::event("trace", "chord_arc_refused"); // @witness(trace.chord_arc_refused)
            continue;
        }
        crate::boolean::witness::event("trace", "chord_arc_added"); // @witness(trace.chord_arc_added)
        outcome
            .per_face
            .entry(pair.0)
            .or_default()
            .push(left_pts.clone());
        outcome
            .per_face
            .entry(pair.1)
            .or_default()
            .push(right_pts.clone());
        *degree.entry(a.id).or_insert(0) += 1;
        *degree.entry(b.id).or_insert(0) += 1;
        outcome.report.open_curves += 1;
        outcome.report.max_eta = outcome.report.max_eta.max(chord_gap);
        outcome.report.arcs += 1;
        outcome.arcs.push(TraceArc {
            pair: *pair,
            left_points: left_pts,
            right_points: right_pts,
            start: Some(a.id),
            end: Some(b.id),
            closed: false,
            unmatched: false,
            stop: "seed_chord",
            eta: chord_gap,
        });
        // A face condemned only by the failed start of this pair is
        // re-admitted below when the chord covers that start.
    }
    crate::boolean::witness::stage_time(
        "R3.trace.march_and_chords",
        march_started,
        &format!(
            "arcs={} match_exit_s={:.3} closed_scan_s={:.3} closed_checks={} closed_points={} loop_s={:.3}",
            outcome.arcs.len(),
            match_ns as f64 * 1e-9,
            closed_ns as f64 * 1e-9,
            closed_checks,
            closed_model_points.iter().map(Vec::len).sum::<usize>(),
            loop_started.elapsed().as_secs_f64()
        ),
    );
    let seed_model: BTreeMap<SeedId, [f64; 3]> = seeds.iter().map(|s| (s.id, s.model)).collect();
    for (pair, seed, residual) in deferred_singular {
        // The same seed, or a seed at the same point (H-3 coincidence).
        let at = seed_model.get(&seed).copied();
        let same = |other: Option<SeedId>| {
            other.is_some_and(|other| {
                other == seed
                    || at.zip(seed_model.get(&other)).is_some_and(|(p, q)| {
                        distance(point3(p), point3(*q)) <= super::incidence::same_point(&[p, *q])
                    })
            })
        };
        let covered = outcome
            .arcs
            .iter()
            .any(|arc| arc.pair == pair && (same(arc.start) || same(arc.end)));
        // A face that meets the partner only at the seed point: a plane
        // through a loft apex touches the apex faces on its sides at the
        // pole and nowhere else, so no curve starts there. Decided by the
        // face lying strictly on one side of the partner's surface on rings
        // around the seed in its chart.
        let point_touch = !covered
            && seeds.iter().find(|s| s.id == seed).is_some_and(|s| {
                let (Some(left), Some(right)) = (data.get(&pair.0), data.get(&pair.1)) else {
                    return false;
                };
                s.uv_on(pair.0)
                    .is_some_and(|uv| face_on_one_side_near(left, uv, right))
                    || s.uv_on(pair.1)
                        .is_some_and(|uv| face_on_one_side_near(right, uv, left))
            });
        if covered {
            crate::boolean::witness::event("trace", "singular_start_covered"); // @witness(trace.singular_start_covered)
        } else if point_touch {
            crate::boolean::witness::event("trace", "singular_point_touch_dropped");
        // @witness(trace.singular_point_touch_dropped)
        } else {
            crate::boolean::witness::event("trace", "singular_start_condemns"); // @witness(trace.singular_start_condemns)
            if crate::boolean::diag::on("LOOK_RESIDUAL_XYZ") {
                eprintln!(
                    "RESIDUAL deferred singular pair={pair:?} seed={seed:?} at={at:?} {}",
                    residual.detail
                );
            }
            outcome
                .per_face_residuals
                .entry(pair.0)
                .or_default()
                .push(residual.clone());
            outcome
                .per_face_residuals
                .entry(pair.1)
                .or_default()
                .push(residual);
            outcome.bad_faces.insert(pair.0);
            outcome.bad_faces.insert(pair.1);
        }
    }
    let pt_to_poly_uv = |p: [f64; 2], poly: &[[f64; 2]]| -> f64 {
        let mut best = f64::INFINITY;
        for (&a, &b) in poly.iter().zip(poly.iter().skip(1)) {
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d = (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy));
            if d < best {
                best = d;
            }
        }
        best
    };
    for (pair, uv_l, uv_r, residual) in deferred_interior_singular {
        let uv_covered_periodic =
            |uv: [f64; 2], poly: &[[f64; 2]], surf: Option<&SharedSurface>| {
                let tol = 5.0e-3; // H-3: dimensionless UV proximity threshold
                if pt_to_poly_uv(uv, poly) <= tol {
                    return true;
                }
                let Some(s) = surf else {
                    return false;
                };
                let du = s.u_period().into_iter().flat_map(|p| [-p, 0.0, p]);
                let dv: Vec<f64> = s.v_period().map_or_else(|| vec![0.0], |p| vec![-p, 0.0, p]);
                for su in du.chain(std::iter::once(0.0)) {
                    for &sv in &dv {
                        if pt_to_poly_uv([uv[0] + su, uv[1] + sv], poly) <= tol {
                            return true;
                        }
                    }
                }
                false
            };
        let l_surf = data.get(&pair.0).and_then(|d| d.surface.as_ref());
        let r_surf = data.get(&pair.1).and_then(|d| d.surface.as_ref());
        let covered = outcome.arcs.iter().any(|arc| {
            arc.pair == pair
                && uv_covered_periodic(uv_l, &arc.left_points, l_surf)
                && uv_covered_periodic(uv_r, &arc.right_points, r_surf)
        });
        let point_touch = !covered
            && data
                .get(&pair.0)
                .zip(data.get(&pair.1))
                .is_some_and(|(left, right)| {
                    face_on_one_side_near(left, uv_l, right)
                        || face_on_one_side_near(right, uv_r, left)
                });
        if covered {
            crate::boolean::witness::event("trace", "singular_interior_covered");
        } else if point_touch {
            crate::boolean::witness::event("trace", "singular_point_touch_dropped");
        } else {
            crate::boolean::witness::event("trace", "singular_start_condemns");
            outcome
                .per_face_residuals
                .entry(pair.0)
                .or_default()
                .push(residual.clone());
            outcome
                .per_face_residuals
                .entry(pair.1)
                .or_default()
                .push(residual);
            outcome.bad_faces.insert(pair.0);
            outcome.bad_faces.insert(pair.1);
        }
    }
    for (pair, model) in deferred_starts {
        let covered = outcome.arcs.iter().any(|arc| {
            [arc.pair.0, arc.pair.1]
                .iter()
                .enumerate()
                .any(|(side, key)| {
                    if *key != pair.0 && *key != pair.1 {
                        return false;
                    }
                    let points = if side == 0 {
                        &arc.left_points
                    } else {
                        &arc.right_points
                    };
                    let Some(surface) = data.get(key).and_then(|face| face.surface.as_ref()) else {
                        return false;
                    };
                    [points.first(), points.last()]
                        .into_iter()
                        .flatten()
                        .filter_map(|uv| surface_point(surface, *uv))
                        .any(|end| {
                            let end_arr = [end.x, end.y, end.z];
                            let tol = if arc.pair == pair {
                                tau_in
                            } else {
                                super::incidence::same_point(&[model, end_arr])
                            };
                            distance(end, point3(model)) <= tol
                        })
                })
        });
        if covered {
            crate::boolean::witness::event("trace", "failed_start_covered"); // @witness(trace.failed_start_covered)
        } else {
            crate::boolean::witness::event("trace", "failed_start_condemns"); // @witness(trace.failed_start_condemns)
            outcome.bad_faces.insert(pair.0);
            outcome.bad_faces.insert(pair.1);
        }
    }
    for seed in &seeds {
        let count = degree.get(&seed.id).copied().unwrap_or(0);
        *outcome.report.degree_hist.entry(count).or_insert(0) += 1;
        if count != 2 {
            outcome.report.degree_items.push(format!(
                "degree={} seed=({},{},{},{},{},{}) gap={:.6e} tau={:.6e}",
                count,
                seed.id.edge_leaf,
                seed.id.edge_lo,
                seed.id.edge_hi,
                seed.id.other_leaf,
                seed.id.other_face,
                seed.id.root,
                seed.edge_side_gap,
                seed.tau
            ));
        }
    }
    outcome.seeds = seeds;
    // G-8: print the read-only corrected-order census once per process.
    static G8_PRINTED: std::sync::Once = std::sync::Once::new();
    G8_PRINTED.call_once(|| {
        eprintln!(
            "G-8 corrected_loop_uv differs={}",
            G8_CORRECTED_LOOP_UV_DIFFERS.load(std::sync::atomic::Ordering::Relaxed)
        );
    });
    outcome
}

/// The seeds touching each face, by index in ascending order: a seed whose
/// edge has the face among its incident faces, or that was solved against
/// the face. `match_exit_seed` only ever considers such seeds for its exit or
/// staying face, so it visits these lists instead of every seed (same
/// candidates, same order).
pub(crate) struct SeedFaceIndex {
    by_face: BTreeMap<FaceKey, Vec<usize>>,
}

impl SeedFaceIndex {
    pub(crate) fn new(seeds: &[EdgeFaceSeed]) -> Self {
        let mut by_face: BTreeMap<FaceKey, Vec<usize>> = BTreeMap::new();
        for (index, seed) in seeds.iter().enumerate() {
            for (key, _) in &seed.uv_incident {
                by_face.entry(*key).or_default().push(index);
            }
            by_face
                .entry((seed.id.other_leaf, seed.id.other_face))
                .or_default()
                .push(index);
        }
        for list in by_face.values_mut() {
            list.sort_unstable();
            list.dedup();
        }
        Self { by_face }
    }

    fn touching(&self, face: FaceKey) -> &[usize] {
        self.by_face.get(&face).map_or(&[], Vec::as_slice)
    }
}

/// The seed a march's exit ends at.
///
/// A seed of the march's OWN pair (an edge-face root of one of the two faces
/// against the other, `pair_here` / `other_here`) is the exact solution of
/// the very curve end the march approximates: it names the end within
/// `tau_in` (the march's reach), and the caller moves the end's uv onto the
/// seed's on both faces, so the name has one place. A seed of ANOTHER pair
/// (the edge-edge `neighbour` and `mirror` cases: solved against a face the
/// march does not run on) is a different root that coincides with the exit
/// only if the two are one point, so it names the exit only within the
/// identity band. Beyond the band the exit keeps a fresh name at its true
/// position (the march point), and `beyond_band` is set so the caller does
/// not report the end as an unmatched exit.
fn match_exit_seed<'a>(
    pair: &(FaceKey, FaceKey),
    stop: MarchStop,
    marched: &MarchOutcome,
    seed_set: (&'a [EdgeFaceSeed], &SeedFaceIndex),
    surfaces: (&FaceData, &FaceData),
    tau_in: f64,
    beyond_band: &mut bool,
) -> Option<&'a EdgeFaceSeed> {
    let (seeds, index) = seed_set;
    let (left_data, right_data) = surfaces;
    super::witness::event("ran", "match_exit_seed"); // @witness(ran.match_exit_seed)
    *beyond_band = false;
    let exit_face = if stop == MarchStop::LeftDomain {
        pair.0
    } else {
        pair.1
    };
    let last = marched.points.last()?;
    let exit_uv = if exit_face == pair.0 {
        last.uv0
    } else {
        last.uv1
    };
    let exit_data = if exit_face == pair.0 {
        left_data
    } else {
        right_data
    };
    let partner_data = if exit_face == pair.0 {
        right_data
    } else {
        left_data
    };
    let exit_domain = exit_data.domain;
    let partner_domain = partner_data.domain;
    let edge = exit_domain.nearest_side(exit_uv);
    if crate::boolean::diag::on("LOOK_MATCH_TRACE") {
        eprintln!(
            "MATCHENTRY pair={pair:?} stop={stop:?} exit={exit_face:?} exit_uv={exit_uv:?} surface={} touching={}",
            exit_data.surface.is_some(),
            index.touching(exit_face).len()
        );
    }
    let exit_surface = exit_data.surface.as_ref()?;
    let exit_model = surface_point(exit_surface, exit_uv)?;
    // A march that rode a boundary side of the exit face (its last two points
    // on the same unit-square side) ends where the curve leaves that side or
    // the partner's trim; that position is ill-conditioned (the gap grows
    // quadratically off a tangential departure), so a seed on the same side,
    // ahead in the travel direction, is accepted within one march step
    // instead of tau_in. Only riding marches use the wider reach.
    let side_uv = |point: &MarchPoint| {
        if exit_face == pair.0 {
            point.uv0
        } else {
            point.uv1
        }
    };
    let previous_uv = marched
        .points
        .len()
        .checked_sub(2)
        .and_then(|index| marched.points.get(index))
        .map(side_uv);
    let riding = previous_uv.is_some_and(|previous| {
        exit_domain.distance_to_boundary(previous) <= 1.0e-9
            && exit_domain.distance_to_boundary(exit_uv) <= 1.0e-9
            && exit_domain.nearest_side(previous) == edge
    });
    let travel = previous_uv
        .and_then(|previous| surface_point(exit_surface, previous))
        .map(|previous_model| exit_model - previous_model);
    let ride_reach = travel.map_or(0.0, |vector| 1.5 * vector.magnitude());
    let mut best: Option<(f64, &EdgeFaceSeed)> = None;
    let mut best_neighbour: Option<(f64, &EdgeFaceSeed)> = None;
    for seed in index
        .touching(exit_face)
        .iter()
        .filter_map(|&i| seeds.get(i))
    {
        let other = (seed.id.other_leaf, seed.id.other_face);
        let incident_here = seed.uv_incident.iter().any(|(key, _)| *key == exit_face);
        let other_here = other == exit_face
            && seed
                .uv_incident
                .iter()
                .any(|(key, _)| *key == if exit_face == pair.0 { pair.1 } else { pair.0 });
        let pair_here = incident_here && other == if exit_face == pair.0 { pair.1 } else { pair.0 };
        // Edge-edge crossing: the march left the partner's domain on the same
        // step (its last partner uv is outside or on the partner's square),
        // so the exit point lies on an edge of each leaf. The partner itself
        // has no root there (its strict inside test rejects its own border);
        // the seeds recorded at that point name the partner's neighbours of
        // the same leaf, and seed_identities gives every seed at one model
        // point one identity. Such a seed on the exit edge is accepted, still
        // within tau_in.
        let partner_key = if exit_face == pair.0 { pair.1 } else { pair.0 };
        let partner_uv = if exit_face == pair.0 {
            last.uv1
        } else {
            last.uv0
        };
        let partner_exits = partner_domain.distance_to_boundary(partner_uv) <= 1.0e-9
            || !partner_domain.contains(partner_uv);
        // Only for a march that rode the partner's boundary (its last two
        // partner points on one side): the coincident-edge case. A plain
        // unmatched exit keeps the existing retrace / truncation handling.
        let partner_previous = marched
            .points
            .len()
            .checked_sub(2)
            .and_then(|index| marched.points.get(index))
            .map(|point| {
                if exit_face == pair.0 {
                    point.uv1
                } else {
                    point.uv0
                }
            });
        let partner_rode = partner_previous.is_some_and(|previous| {
            partner_domain.distance_to_boundary(previous) <= 1.0e-9
                && partner_domain.distance_to_boundary(partner_uv) <= 1.0e-9
                && partner_domain.nearest_side(previous) == partner_domain.nearest_side(partner_uv)
        });
        let neighbour_here =
            partner_exits && partner_rode && incident_here && other.0 == partner_key.0;
        if crate::boolean::diag::on("LOOK_MATCH_TRACE") {
            if let (Some(uv), Some(_)) = (seed.uv_on(exit_face), Some(())) {
                if let Some(seed_model) = surface_point(exit_surface, uv) {
                    let gap = distance(seed_model, exit_model);
                    if gap <= tau_in {
                        eprintln!(
                            "MATCHTRACE pair={pair:?} exit={exit_face:?} seed={:?} gap={gap:e} pair_here={pair_here} other_here={other_here} neighbour_here={neighbour_here} partner_exits={partner_exits} partner_rode={partner_rode} incident_here={incident_here} uv={uv:?} exit_uv={exit_uv:?} on_edge={}",
                            seed.id.key(),
                            if seed.id.edge_leaf == exit_face.0 { exit_data.uv_on_authored_edge(seed.id.edge_lo, seed.id.edge_hi, uv) } else { exit_domain.distance_to_boundary(uv) <= 1.0e-9 && exit_domain.nearest_side(uv) == edge }
                        );
                    }
                }
            }
        }
        if !pair_here && !other_here && !neighbour_here {
            continue;
        }
        let Some(uv) = seed.uv_on(exit_face) else {
            continue;
        };
        // Match on the seed's authored edge when it lies on the exit face: a
        // spoke edge is not a unit-square side, so the old square-edge/1e-9
        // test rejected a seed that is within `tau_in` on the same edge.
        let edge_ok = if seed.id.edge_leaf == exit_face.0 {
            exit_data.uv_on_authored_edge(seed.id.edge_lo, seed.id.edge_hi, uv)
        } else {
            exit_domain.distance_to_boundary(uv) <= 1.0e-9 && exit_domain.nearest_side(uv) == edge
        };
        if !edge_ok {
            continue;
        }
        let Some(seed_model) = surface_point(exit_surface, uv) else {
            continue;
        };
        let distance = distance(seed_model, exit_model);
        let ahead = travel.is_some_and(|vector| vector.dot(seed_model - exit_model) >= 0.0);
        let ridden = riding
            && ahead
            && distance <= ride_reach
            && exit_domain.distance_to_boundary(uv) <= 1.0e-9;
        let ridden = ridden && (pair_here || other_here);
        let close_or_ridden = distance <= tau_in || ridden;
        if !close_or_ridden {
            continue;
        }
        // A cross-pair seed names the exit only within the band. An own-pair
        // seed keeps tau_in even on another edge of the exit face: an arc that
        // runs along one edge into a corner ends at the own-pair root on the
        // next edge, and that root is its true end.
        if !(pair_here || other_here)
            && distance
                > super::incidence::band_between(
                    seed.model,
                    [exit_model.x, exit_model.y, exit_model.z],
                )
        {
            super::witness::event("trace", "exit_cross_pair_beyond_band"); // @witness(trace.exit_cross_pair_beyond_band)
            *beyond_band = true;
            continue;
        }
        // A neighbour's seed (edge-edge crossing) is a last resort: any seed
        // of the pair itself wins, however much farther it is.
        let slot = if pair_here || other_here {
            &mut best
        } else {
            &mut best_neighbour
        };
        if slot.is_none_or(|(current, _)| distance < current) {
            *slot = Some((distance, seed));
        }
    }
    // The mirror edge-edge case: the march leaves the PARTNER's domain at a
    // corner of the partner where the curve crosses an authored edge of the
    // face it stays on. The seed there was solved against the partner's
    // neighbour (the face across that corner), so it has no uv on the
    // partner; it lies on the staying face's authored edge, against a face of
    // the partner's leaf, within tau_in of the exit point. Last resort only.
    if best.is_none() && best_neighbour.is_none() {
        let stay_face = if exit_face == pair.0 { pair.1 } else { pair.0 };
        let stay_data = if exit_face == pair.0 {
            right_data
        } else {
            left_data
        };
        let stay_uv = if exit_face == pair.0 {
            last.uv1
        } else {
            last.uv0
        };
        // The march's last step can overshoot the staying face's square by
        // ~1e-9 (drivetrain m017: v = 1.000000001, 1.00000008e-9 past the
        // side, so the on-edge test failed on one retry and passed on the
        // next). Overshoot up to 1e-8 is clamped, as
        // clamp_arc_points_onto_square does in the cover.
        let stay_clamped = stay_data.domain.clamp_overshoot(stay_uv, 1.0e-8);
        let exits_here =
            exit_domain.distance_to_boundary(exit_uv) <= 1.0e-9 || !exit_domain.contains(exit_uv);
        if exits_here {
            for seed in index
                .touching(stay_face)
                .iter()
                .filter_map(|&i| seeds.get(i))
            {
                if crate::boolean::diag::on("LOOK_MATCH_TRACE") {
                    let gap = distance(point3(seed.model), exit_model);
                    if gap <= tau_in {
                        eprintln!(
                            "MIRRORTRACE pair={pair:?} exit={exit_face:?} seed={:?} gap={gap:e} other_ok={} edge_ok={} incident_ok={} seed_on_edge={:?} stay_on_edge={} stay_uv={stay_uv:?}",
                            seed.id.key(),
                            seed.id.other_leaf == exit_face.0,
                            seed.id.edge_leaf == stay_face.0,
                            seed.uv_incident.iter().any(|(key, _)| *key == stay_face),
                            seed.uv_on(stay_face).map(|uv| stay_data.uv_on_authored_edge(seed.id.edge_lo, seed.id.edge_hi, uv)),
                            stay_data.uv_on_authored_edge(seed.id.edge_lo, seed.id.edge_hi, stay_uv)
                        );
                    }
                }
                if seed.id.other_leaf != exit_face.0
                    || seed.id.edge_leaf != stay_face.0
                    || !seed.uv_incident.iter().any(|(key, _)| *key == stay_face)
                {
                    continue;
                }
                let Some(uv) = seed.uv_on(stay_face) else {
                    continue;
                };
                // Both the seed and the march's own last point on the
                // staying face lie on that authored edge: the march really
                // ended where the curve crosses it.
                if !stay_data.uv_on_authored_edge(seed.id.edge_lo, seed.id.edge_hi, uv)
                    || !stay_data.uv_on_authored_edge(
                        seed.id.edge_lo,
                        seed.id.edge_hi,
                        stay_clamped,
                    )
                {
                    continue;
                }
                let gap = distance(point3(seed.model), exit_model);
                // The mirror seed is another pair's root: band only.
                if gap <= tau_in
                    && gap
                        > super::incidence::band_between(
                            seed.model,
                            [exit_model.x, exit_model.y, exit_model.z],
                        )
                {
                    super::witness::event("trace", "exit_mirror_beyond_band"); // @witness(trace.exit_mirror_beyond_band)
                    *beyond_band = true;
                    continue;
                }
                if gap <= tau_in && best_neighbour.is_none_or(|(current, _)| gap < current) {
                    best_neighbour = Some((gap, seed));
                }
            }
            if best_neighbour.is_some() {
                crate::boolean::witness::event("trace", "edge_edge_partner_exit_matched");
                // @witness(trace.edge_edge_partner_exit_matched)
            }
        }
    }
    if best.is_none() {
        if best_neighbour.is_some() {
            crate::boolean::witness::event("trace", "edge_edge_exit_matched"); // @witness(trace.edge_edge_exit_matched)
        }
        best = best_neighbour;
    }
    if best.is_none() && crate::boolean::diag::on("LOOK_MATCH_TRACE") {
        for seed in seeds {
            let gap = distance(point3(seed.model), exit_model);
            if gap <= 10.0 * tau_in {
                eprintln!(
                    "NEARSEED pair={pair:?} exit={exit_face:?} exit_model={exit_model:?} seed={:?} at={:?} gap={gap:e} incident={:?}",
                    seed.id.key(),
                    seed.model,
                    seed.uv_incident
                        .iter()
                        .map(|(key, _)| *key)
                        .collect::<Vec<_>>()
                );
            }
        }
    }
    if best.is_some_and(|(distance, _)| distance > tau_in) {
        crate::boolean::witness::event("trace", "ridden_exit_matched"); // @witness(trace.ridden_exit_matched)
    }
    if crate::boolean::diag::on("LOOK_MATCH_TRACE") {
        eprintln!(
            "MATCHRESULT pair={pair:?} exit_model={exit_model:?} result={:?}",
            best.map(|(gap, seed)| (gap, seed.id.key()))
        );
    }
    best.map(|(_, seed)| seed)
}

/// The mirror exit's overshoot clamp: a staying-face parameter just past a
/// square side (within 1e-8) is the side itself. The decision tests this
/// clamped value; diagnostics that print the raw parameter are not the
/// decision.
#[cfg(test)]
pub(super) fn clamp_overshoot(value: f64) -> f64 {
    UvDomain::clamp_axis_overshoot(value, [0.0, 1.0], 1.0e-8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::float_march::MarchPoint;
    use crate::boolean::nary::{CarrierClass, LeafBoundary, PairOutcome, TraceFailure};
    use truck_base::cgmath64::Vector4;
    use truck_geometry::prelude::{
        BSplineSurface, KnotVec, NurbsSurface, ParametricSurface, Plane,
    };

    #[test]
    fn a_tangent_cubic_line_with_a_third_root_in_the_span_crosses() {
        // Bernstein coefficients of A t^3 + B t^2 + C t + D.
        let bernstein =
            |[a, b, c, d]: [f64; 4]| [d, d + c / 3.0, d + 2.0 * c / 3.0 + b / 3.0, a + b + c + d];
        // (t - 0.3)^2 (t - r) = t^3 - (0.6 + r) t^2 + (0.09 + 0.6 r) t - 0.09 r
        let touching = |r: f64| bernstein([1.0, -(0.6 + r), 0.09 + 0.6 * r, -0.09 * r]);
        assert!(cubic_crosses_beyond_double_root(
            touching(0.8),
            0.3,
            1.0e-12
        ));
        assert!(!cubic_crosses_beyond_double_root(
            touching(1.5),
            0.3,
            1.0e-12
        ));
        assert!(!cubic_crosses_beyond_double_root(
            touching(-0.4),
            0.3,
            1.0e-12
        ));
        // A degree-elevated quadratic (t - 0.3)^2: no third root.
        let quadratic = bernstein([0.0, 1.0, -0.6, 0.09]);
        assert!(!cubic_crosses_beyond_double_root(quadratic, 0.3, 1.0e-12));
    }

    #[test]
    fn a_ruling_clips_to_one_span_of_a_non_convex_trim() {
        // An L-shaped trim: the notch at x > 1, y > 1 is outside.
        let ell = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        // Vertical ruling at x = 0.5 from y = -1 to y = 3: inside for y in [0, 2].
        let mut range = [0.0, 1.0];
        assert!(clip_segment_to_trim(&ell, &[], [[0.5, -1.0], [0.5, 3.0]], &mut range).is_some());
        assert!(
            (range[0] - 0.25).abs() < 1e-12 && (range[1] - 0.75).abs() < 1e-12,
            "{range:?}"
        );
        // The same ruling through the notch column, x = 1.5: inside for y in [0, 1].
        let mut range = [0.0, 1.0];
        assert!(clip_segment_to_trim(&ell, &[], [[1.5, -1.0], [1.5, 3.0]], &mut range).is_some());
        assert!(
            (range[0] - 0.25).abs() < 1e-12 && (range[1] - 0.5).abs() < 1e-12,
            "{range:?}"
        );
        // A ruling along the reflex side y = 1 is on the boundary: closed trim keeps it.
        let mut range = [0.0, 1.0];
        assert!(clip_segment_to_trim(&ell, &[], [[0.0, 1.0], [2.0, 1.0]], &mut range).is_some());
        assert_eq!(range.map(f64::to_bits), [0.0_f64, 1.0].map(f64::to_bits));
    }

    #[test]
    fn a_ruling_that_leaves_and_reenters_a_trim_gives_no_single_span() {
        // A U-shaped trim: a horizontal ruling at y = 1.5 crosses both arms.
        let u = [
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 2.0],
            [2.0, 2.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let mut range = [0.0, 1.0];
        assert!(clip_segment_to_trim(&u, &[], [[-1.0, 1.5], [4.0, 1.5]], &mut range).is_none());
        // A hole across the ruling splits it too.
        let square = [[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]];
        let hole = vec![[1.0, 1.0], [1.0, 3.0], [3.0, 3.0], [3.0, 1.0]];
        let mut range = [0.0, 1.0];
        assert!(clip_segment_to_trim(
            &square,
            std::slice::from_ref(&hole),
            [[2.0, -1.0], [2.0, 5.0]],
            &mut range
        )
        .is_none());
        // Beside the hole the ruling is one span.
        let mut range = [0.0, 1.0];
        assert!(clip_segment_to_trim(
            &square,
            std::slice::from_ref(&hole),
            [[0.5, -1.0], [0.5, 5.0]],
            &mut range
        )
        .is_some());
        assert!((range[0] - 1.0 / 6.0).abs() < 1e-12 && (range[1] - 5.0 / 6.0).abs() < 1e-12);
    }

    fn box_boundary(lo: [f64; 3], hi: [f64; 3]) -> Result<LeafBoundary, String> {
        let corners = [
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        LeafBoundary::from_parts(
            corners.to_vec(),
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .ok_or_else(|| "the synthetic box is closed and oriented".to_string())
    }

    fn box_leaf(lo: [f64; 3], hi: [f64; 3]) -> Result<LeafSolid, String> {
        Ok(LeafSolid::from_boundary(0, box_boundary(lo, hi)?))
    }

    fn synthetic_pair(left: FaceRef, right: FaceRef) -> FacePairContact {
        FacePairContact::new(
            left,
            right,
            PairOutcome::Unresolved(TraceFailure::new("test", "synthetic broadphase pair")),
        )
    }

    fn plane_surface() -> NurbsSurface<Vector4> {
        let homogeneous = |x: f64, y: f64| Vector4::new(x, y, 0.0, 1.0);
        let control = vec![
            vec![homogeneous(0.0, 0.0), homogeneous(0.0, 1.0)],
            vec![homogeneous(1.0, 0.0), homogeneous(1.0, 1.0)],
        ];
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            control,
        ))
    }

    /// A root a few ulps outside a seam (corner_rl m007: a groove wall edge
    /// ending on the seam of two disc sectors) is the boundary point and is
    /// kept; a root clearly outside the face stays outside.
    #[test]
    fn a_root_rounded_past_the_parameter_seam_is_snapped_onto_it() {
        let over = 1.0 + 4.0 * f64::EPSILON;
        assert!(!inside_square([over, 0.25]));
        assert_eq!(
            snap_onto_square([over, 0.25]).map(f64::to_bits),
            [1.0_f64, 0.25].map(f64::to_bits)
        );
        assert_eq!(
            snap_onto_square([0.5, -1.0e-15]).map(f64::to_bits), // H-3: unit test UV probe
            [0.5_f64, 0.0].map(f64::to_bits)
        );
        // A corner is the face's own vertex: the root is left outside.
        assert_eq!(snap_onto_square([-2.0e-16, over]), [-2.0e-16, over]);
        assert_eq!(
            snap_onto_square([over, 0.0]).map(f64::to_bits),
            [over, 0.0_f64].map(f64::to_bits)
        );
        assert!(!inside_square(snap_onto_square([1.0 + 1.0e-6, 0.5])));
        assert!(!inside_square(snap_onto_square([0.5, -1.0e-8])));
    }

    /// A spoke edge is a diagonal in face parameters. A seed on it within
    /// `tau_in` matches even though the old unit-square test rejected it; the
    /// same seed with a different partner face refuses the merge.
    #[test]
    fn an_exit_matches_a_seed_on_its_authored_edge_and_refuses_a_partner_change() {
        let pentagon = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.5, 0.5], [0.0, 1.0]];
        let data = FaceData {
            surface: Some(SharedSurface::from_nurbs(plane_surface())),
            domain: UvDomain::UNIT,
            trim: Some(FaceTrim {
                polygon: pentagon.clone(),
                holes: Vec::new(),
            }),
            loop_vertices: vec![10, 11, 12, 13, 14],
            side_start_uv: pentagon.clone(),
            loop_uv: pentagon,
        };
        let fine = [0.75, 0.75]; // H-3: lies on the diagonal authored edge 12->13
        let exit = MarchOutcome {
            points: vec![MarchPoint {
                uv0: fine,
                uv1: [0.5, 0.5],
                residual: 0.0, // H-3: exact synthetic point
            }],
            stop: MarchStop::LeftDomain,
            eta: 0.0, // H-3: exact synthetic point
            length: 0.0,
            steps: 0,
        };
        let seed = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 0,
                edge_lo: 12,
                edge_hi: 13,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            tau: 0.0,                 // H-3: measured fixture parameter
            model: [0.75, 0.75, 0.0], // H-3: the exit's model point
            uv_incident: vec![((0, 0), fine)],
            uv_other: [0.5, 0.5], // H-3: fixture partner parameter
            edge_side_gap: 0.0,   // H-3: measured fixture gap
            broadphase_miss: false,
            other_crossed: true,
        };
        let pair = ((0usize, 0u32), (1usize, 0u32));
        let tau_in = truck_epistemics::Policy::default_construction().tau_in;
        let seeds = [seed.clone()];
        let matched = match_exit_seed(
            &pair,
            MarchStop::LeftDomain,
            &exit,
            (&seeds, &SeedFaceIndex::new(&seeds)),
            (&data, &data),
            tau_in,
            &mut false,
        );
        assert_eq!(matched.map(|seed| seed.id), Some(seed.id));

        let mut changed = seed;
        changed.id.other_face = 2; // H-3: a different partner face
        let changed = [changed];
        let refused = match_exit_seed(
            &pair,
            MarchStop::LeftDomain,
            &exit,
            (&changed, &SeedFaceIndex::new(&changed)),
            (&data, &data),
            tau_in,
            &mut false,
        );
        assert!(
            refused.is_none(),
            "a seed naming a different partner face must not merge"
        );
    }

    fn all_crossed(leaves: &[LeafSolid]) -> Vec<Vec<u8>> {
        leaves
            .iter()
            .map(|leaf| vec![2u8; leaf.boundary().faces().len()])
            .collect()
    }

    #[test]
    fn a_plane_through_a_box_has_two_edge_face_points_per_crossed_face() -> Result<(), String> {
        let a = box_leaf([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])?;
        // B's x = 0.5 face is the cutting plane; all its other faces are far.
        let b = box_leaf([0.5, -10.0, -10.0], [10.0, 10.0, 10.0])?;
        let leaves = [a, b];
        let pairs = vec![synthetic_pair(FaceRef::new(0, 0), FaceRef::new(1, 5))];
        let outcome = trace_operands(&leaves, &pairs, &all_crossed(&leaves));
        assert_eq!(outcome.report.seeds, 4, "four cube edges meet the plane");
        assert_eq!(
            outcome.report.degree_hist.get(&2),
            Some(&4),
            "every seed lies on an edge shared by two faces: degree 2"
        );
        assert_eq!(outcome.report.unmatched_exit, 0);
        assert_eq!(outcome.report.arcs, 4, "one arc per crossed face");
        let expected = [
            [0.5, 0.0, 0.0],
            [0.5, 1.0, 0.0],
            [0.5, 0.0, 1.0],
            [0.5, 1.0, 1.0],
        ];
        for point in expected {
            assert!(
                outcome
                    .seeds
                    .iter()
                    .any(|seed| distance(point3(seed.model), point3(point)) <= 1.0e-9),
                "the edge–face point is at {point:?}"
            );
        }
        // The four pair arcs form one closed curve in model space.
        let mut endpoints: Vec<[f64; 3]> = Vec::new();
        for seed in &outcome.seeds {
            endpoints.push(seed.model);
        }
        assert_eq!(endpoints.len(), 4);
        Ok(())
    }

    fn bowl_surface() -> NurbsSurface<Vector4> {
        let mut control = Vec::new();
        for i in 0..3usize {
            let mut row = Vec::new();
            for j in 0..3usize {
                let u = i as f64 / 2.0;
                let v = j as f64 / 2.0;
                let z = 1.0 - ((u - 0.5).powi(2) + (v - 0.5).powi(2));
                row.push(Vector4::new(u, v, z, 1.0));
            }
            control.push(row);
        }
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(2)),
            control,
        ))
    }

    fn cylinder_leaf(sides: usize, radius: f64, z0: f64, z1: f64) -> Result<LeafSolid, String> {
        let mut vertices = Vec::with_capacity(2 * sides);
        for z in [z0, z1] {
            for index in 0..sides {
                let theta = index as f64 * std::f64::consts::TAU / sides as f64;
                vertices.push([radius * theta.cos(), radius * theta.sin(), z]);
            }
        }
        type FaceBoundaryList = Vec<(Vec<usize>, Vec<CarrierClass>)>;
        let mut faces: FaceBoundaryList = Vec::new();
        // Bottom cap (reversed) and top cap.
        let bottom: Vec<usize> = (0..sides).rev().collect();
        let top: Vec<usize> = (sides..2 * sides).collect();
        faces.push((bottom, vec![CarrierClass::Line; sides]));
        faces.push((top, vec![CarrierClass::Line; sides]));
        for index in 0..sides {
            let next = (index + 1) % sides;
            faces.push((
                vec![index, next, sides + next, sides + index],
                vec![CarrierClass::Line; 4],
            ));
        }
        Ok(LeafSolid::from_boundary(
            0,
            LeafBoundary::from_parts(vertices, faces).ok_or_else(|| {
                "the synthetic polygonal cylinder is closed and oriented".to_string()
            })?,
        ))
    }

    #[test]
    fn a_cylinder_passes_a_shared_edge_at_one_seed_of_degree_two() -> Result<(), String> {
        let cylinder = cylinder_leaf(32, 1.0, -1.0, 1.0)?;
        // The box corner edge y = 0.5, z = 0 crosses the cylinder at x ~ 0.866;
        // it is shared by the two adjacent planar faces y = 0.5 and z = 0.
        let box_leaf = box_leaf([0.0, 0.5, 0.0], [10.0, 10.0, 1.0])?;
        let leaves = [cylinder, box_leaf];
        let pairs = vec![synthetic_pair(FaceRef::new(0, 0), FaceRef::new(1, 0))];
        let outcome = trace_operands(&leaves, &pairs, &all_crossed(&leaves));
        let shared: Vec<&EdgeFaceSeed> = outcome
            .seeds
            .iter()
            .filter(|seed| {
                seed.id.edge_leaf == 1
                    && (seed.model[1] - 0.5).abs() <= 1.0e-9
                    && seed.model[2].abs() <= 1.0e-9
                    && (0.5..1.0).contains(&seed.model[0])
            })
            .collect();
        let [only_seed] = shared.as_slice() else {
            return Err("the curve passes the shared box edge at exactly one point".to_string());
        };
        let key = format!(
            "({},{},{},{},{},{})",
            only_seed.id.edge_leaf,
            only_seed.id.edge_lo,
            only_seed.id.edge_hi,
            only_seed.id.other_leaf,
            only_seed.id.other_face,
            only_seed.id.root
        );
        assert!(
            !outcome
                .report
                .degree_items
                .iter()
                .any(|item| item.contains(&key)),
            "the shared-edge seed has degree 2: {key}"
        );
        Ok(())
    }

    #[test]
    fn a_closed_loop_inside_the_trim_is_found_by_interior_seeds() -> Result<(), String> {
        let bowl = bowl_surface();
        let plane = Plane::new(
            Point3::new(0.0, 0.0, 0.7),
            Point3::new(1.0, 0.0, 0.7),
            Point3::new(0.0, 1.0, 0.7),
        );
        assert!(
            !loop_free(&bowl, &plane),
            "the dome's normal range winds around the plane normal"
        );
        let seeds = interior_seeds(
            &bowl,
            &plane,
            inside_square,
            inside_square,
            |point| {
                plane
                    .search_nearest_parameter(point, None, 20)
                    .map(|(u, v)| [u, v])
            },
            0.1,
        );
        let start = *seeds
            .first()
            .ok_or_else(|| "the interior loop carries a start point".to_string())?;
        let direction = direction_into(
            &bowl,
            start.uv_left,
            &plane,
            start.uv_right,
            inside_square,
            inside_square,
        );
        let marched = march_intersection(
            &bowl,
            &plane,
            MarchStart {
                uv: (start.uv_left, start.uv_right),
                direction,
                tau_in: 0.1,
            },
            inside_square,
            inside_square,
            |_| false,
        );
        assert_eq!(
            marched.stop,
            MarchStop::ClosedLoop,
            "the interior start closes on itself"
        );
        assert!(marched.points.len() > 2);
        for point in &marched.points {
            let left = bowl.subs(point.uv0[0], point.uv0[1]);
            let right = plane.subs(point.uv1[0], point.uv1[1]);
            assert!(distance(left, right) <= 1.0e-9);
        }
        Ok(())
    }
    /// The cached presearch projection is bit-identical to truck's
    /// `search_nearest_parameter(point, None, 20)` on a curved rational patch
    /// and on a plane, over points on, off and beyond the surface.
    #[test]
    fn the_cached_presearch_projection_matches_truck_exactly() {
        use truck_geometry::prelude::{BSplineSurface, KnotVec};
        let knots = (KnotVec::bezier_knot(3), KnotVec::bezier_knot(2));
        let control = vec![
            vec![
                Vector4::new(0.0, 0.0, 1.0, 1.0),
                Vector4::new(1.0, -2.0, 2.0, 2.0),
                Vector4::new(1.0, 0.0, 1.0, 1.0),
            ],
            vec![
                Vector4::new(0.0, 2.0, 2.0, 2.0),
                Vector4::new(2.0, 4.0, 4.0, 4.0),
                Vector4::new(2.0, 2.0, 2.0, 2.0),
            ],
            vec![
                Vector4::new(0.0, 4.0, 2.0, 2.0),
                Vector4::new(2.0, 8.0, 4.0, 4.0),
                Vector4::new(2.0, 4.0, 2.0, 2.0),
            ],
            vec![
                Vector4::new(0.0, 3.0, 1.0, 1.0),
                Vector4::new(1.0, 7.0, 2.0, 2.0),
                Vector4::new(1.0, 3.0, 1.0, 1.0),
            ],
        ];
        let curved = NurbsSurface::new(BSplineSurface::new(knots, control));
        for surface in [curved, plane_surface()] {
            let data = FaceData {
                surface: Some(SharedSurface::from_nurbs(surface.clone())),
                domain: UvDomain::UNIT,
                trim: None,
                loop_vertices: Vec::new(),
                loop_uv: Vec::new(),
                side_start_uv: Vec::new(),
            };
            let project = data.project();
            let mut checked = 0usize;
            for i in 0..=12 {
                for j in 0..=12 {
                    for lift in [-0.7, 0.0, 0.3, 2.5] {
                        let point = Point3::new(
                            -0.5 + 0.25 * i as f64,
                            -1.0 + 0.8 * j as f64,
                            lift + 0.1 * (i * j) as f64,
                        );
                        let ours = project(point);
                        let truck = surface
                            .search_nearest_parameter(point, None, 20)
                            .map(|(u, v)| [u, v]);
                        assert_eq!(
                            ours.map(|uv| [uv[0].to_bits(), uv[1].to_bits()]),
                            truck.map(|uv| [uv[0].to_bits(), uv[1].to_bits()]),
                            "point {point:?}"
                        );
                        checked += 1;
                    }
                }
            }
            assert_eq!(checked, 13 * 13 * 4);
        }
    }
    /// A quarter of a circular cylinder about the z axis through `center`,
    /// quadratic in u, `stretch` scaling its section along x (1 is a circle).
    fn quarter_cylinder(center: [f64; 2], radius: f64, stretch: f64) -> SharedSurface {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let section = [(1.0, 0.0, 1.0), (1.0, 1.0, w), (0.0, 1.0, 1.0)];
        let control = section
            .iter()
            .map(|&(x, y, weight)| {
                [0.0, 1.0]
                    .iter()
                    .map(|&z| {
                        let (x, y) = (center[0] + stretch * radius * x, center[1] + radius * y);
                        Vector4::new(x * weight, y * weight, z * weight, weight)
                    })
                    .collect()
            })
            .collect();
        SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            control,
        )))
    }

    #[test]
    fn circular_sections_reject_only_circles_that_cannot_touch() {
        let z = Vector3::unit_z();
        let cannot = |a: &SharedSurface, b: &SharedSurface| {
            circular_sections_cannot_touch(a, true, b, true, z)
        };
        let outer = quarter_cylinder([0.0, 0.0], 2.0, 1.0);
        // Concentric shaft in a bore: the gap is the radius difference.
        assert!(cannot(&outer, &quarter_cylinder([0.0, 0.0], 1.0, 1.0)));
        // Touching from inside and from outside, also within a hair of
        // coincidence.
        assert!(!cannot(&outer, &quarter_cylinder([1.0, 0.0], 1.0, 1.0)));
        assert!(!cannot(&outer, &quarter_cylinder([4.0, 0.0], 2.0, 1.0)));
        assert!(!cannot(
            &outer,
            &quarter_cylinder([1.0e-7, 0.0], 2.0 - 1.0e-7, 1.0)
        ));
        // Two patches of one cylinder are co-surface.
        assert!(cannot(&outer, &quarter_cylinder([0.0, 0.0], 2.0, 1.0)));
        // Crossing circles meet transversally.
        assert!(cannot(&outer, &quarter_cylinder([1.0, 1.0], 2.0, 1.0)));
        // A section that is not a circle is not decided here.
        assert!(!cannot(&outer, &quarter_cylinder([0.0, 0.0], 1.0, 1.5)));
    }

    #[test]
    fn t15_root_dedup_preserves_thin_wall_on_long_edge() -> Result<(), String> {
        // 1000 mm planar edge x=(0..1000) dipped through a 5e-5 mm thin bump
        // centered at tau=0.5 (dtau = 5e-8 < ROOT_TAU_TOL). Both // H-3: test comment
        // crossings must stay distinct rather than collapsing under ROOT_TAU_TOL.
        let edge = BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(0.0, 0.0, 0.0, 1.0),
                    Vector4::new(0.0, 1.0, 0.0, 1.0),
                ],
                vec![
                    Vector4::new(1000.0, 0.0, 0.0, 1.0),
                    Vector4::new(1000.0, 1.0, 0.0, 1.0),
                ],
            ],
        );
        let h = 0.0125_f64 * 0.0125_f64;
        let b0 = 0.25 - h;
        let b1 = -0.25 - h;
        let b2 = 0.25 - h;
        let other = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(499.999, 0.0, b0, 1.0),
                    Vector4::new(499.999, 1.0, b0, 1.0),
                ],
                vec![
                    Vector4::new(500.000, 0.0, b1, 1.0),
                    Vector4::new(500.000, 1.0, b1, 1.0),
                ],
                vec![
                    Vector4::new(500.001, 0.0, b2, 1.0),
                    Vector4::new(500.001, 1.0, b2, 1.0),
                ],
            ],
        ));
        let edge_nurbs = NurbsSurface::new(edge);
        let roots = super::super::incidence::with_optional_model_extent(Some(1000.0), || {
            edge_face_roots(
                &edge_nurbs,
                [0.0, 0.5],
                [1.0, 0.5],
                &other,
                |uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
                |p| {
                    other
                        .search_nearest_parameter(p, None, 20)
                        .map(|(u, v)| [u, v])
                },
                0.1,
            )
        });
        let [first_root, second_root] = roots.as_slice() else {
            return Err(format!(
                "5e-5 mm crossing pair must stay distinct: {roots:?}"
            ));
        };
        assert!((first_root.0 - 0.499_999_975).abs() < 1.0e-10); // H-3: test tolerance
        assert!((second_root.0 - 0.500_000_025).abs() < 1.0e-10); // H-3: test tolerance
        Ok(())
    }

    #[test]
    fn edge_face_roots_corner_tangent_converges_without_premature_near2() -> Result<(), String> {
        let r = 3.0_f64;
        let d = 1.0e-6_f64; // H-3: corner-tangent penetration depth
        let s2 = std::f64::consts::SQRT_2;
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let cx = 5.0 + (r - d) / s2;
        let cy = 5.0 + (r - d) / s2;
        let cyl_patch = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(cx - r, cy, -8.0, 1.0),
                    Vector4::new(cx - r, cy, 8.0, 1.0),
                ],
                vec![
                    Vector4::new((cx - r) * w, (cy - r) * w, -8.0 * w, w),
                    Vector4::new((cx - r) * w, (cy - r) * w, 8.0 * w, w),
                ],
                vec![
                    Vector4::new(cx, cy - r, -8.0, 1.0),
                    Vector4::new(cx, cy - r, 8.0, 1.0),
                ],
            ],
        ));
        let box_top = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(-5.0, -5.0, 5.0, 1.0),
                    Vector4::new(-5.0, 5.0, 5.0, 1.0),
                ],
                vec![
                    Vector4::new(5.0, -5.0, 5.0, 1.0),
                    Vector4::new(5.0, 5.0, 5.0, 1.0),
                ],
            ],
        ));
        let roots = super::super::incidence::with_optional_model_extent(Some(10.0), || {
            edge_face_roots(
                &box_top,
                [0.0, 1.0],
                [1.0, 1.0],
                &cyl_patch,
                |uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
                |p| {
                    cyl_patch
                        .search_nearest_parameter(p, None, 20)
                        .map(|(u, v)| [u, v])
                },
                0.1,
            )
        });
        let x_exact = cx - (r * r - (5.0 - cy) * (5.0 - cy)).sqrt();
        let tau_exact = (x_exact + 5.0) / 10.0;
        let [root] = roots.as_slice() else {
            return Err(format!("expected 1 root, got {roots:?}"));
        };
        let root_tol = 1.0e-13; // H-3: dimensionless machine-precision root convergence check
        assert!(
            (root.0 - tau_exact).abs() <= root_tol,
            "tau={} vs exact={} (err={:e})",
            root.0,
            tau_exact,
            (root.0 - tau_exact).abs()
        );
        assert!(
            root.3 <= root_tol,
            "residual gap {:e} exceeds {root_tol:e}",
            root.3
        );
        Ok(())
    }

    #[test]
    fn edge_face_roots_isolates_shallow_wave_crest_inside_subsample_step() -> Result<(), String> {
        // 0.1 mm cubic Bezier span with a 5.0e-8 mm / 120 nm crest centered at
        // u_c = 0.5019, strictly between SUBSAMPLES = 8 stations 0.500000 and
        // 0.503788 (379 nm step), evaluated through edge_face_roots without
        // 1-D Bernstein hints.
        let h = 5.0e-8_f64; // H-3: wave crest height at d1e-06 above band_at=1.6e-8
        let u_c = 0.5019_f64;
        let half_w_u = 6.0e-4_f64; // H-3: 120 nm crest width across 0.1 mm span
        let c = h / (half_w_u * half_w_u);
        let a_quad = -c;
        let b_quad = 2.0 * c * u_c;
        let d_quad = h - c * u_c * u_c;
        let q0 = d_quad;
        let q1 = d_quad + 0.5 * b_quad;
        let q2 = d_quad + b_quad + a_quad;
        let yb = [q0, (q0 + 2.0 * q1) / 3.0, (2.0 * q1 + q2) / 3.0, q2];
        let xb = [-0.05, -0.05 + 0.1 / 3.0, -0.05 + 0.2 / 3.0, 0.05];
        let edge_patch = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(3), KnotVec::bezier_knot(1)),
            xb.iter()
                .zip(yb.iter())
                .map(|(&x, &y)| vec![Vector4::new(x, y, 0.0, 1.0), Vector4::new(x, y, 5.0, 1.0)])
                .collect(),
        ));
        let plane_patch = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(-1.0, 0.0, -1.0, 1.0),
                    Vector4::new(-1.0, 0.0, 6.0, 1.0),
                ],
                vec![
                    Vector4::new(1.0, 0.0, -1.0, 1.0),
                    Vector4::new(1.0, 0.0, 6.0, 1.0),
                ],
            ],
        ));
        let roots = super::super::incidence::with_optional_model_extent(Some(15.0), || {
            edge_face_roots(
                &edge_patch,
                [0.0, 0.0],
                [1.0, 0.0],
                &plane_patch,
                |uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]),
                |p| {
                    plane_patch
                        .search_nearest_parameter(p, None, 20)
                        .map(|(u, v)| [u, v])
                },
                0.1,
            )
        });
        let [left_root, right_root] = roots.as_slice() else {
            return Err(format!(
                "120 nm / 50 nm shallow wave crest inside one SUBSAMPLES=8 step must yield 2 roots, got {roots:?}"
            ));
        };
        let root_tau_tol = 1.0e-9_f64; // H-3: dimensionless parameter convergence tolerance
        let gap_tol = 1.0e-12_f64; // H-3: exact model-space residual tolerance
        assert!(
            (left_root.0 - (u_c - half_w_u)).abs() <= root_tau_tol,
            "left root tau={} vs exact={}",
            left_root.0,
            u_c - half_w_u
        );
        assert!(
            (right_root.0 - (u_c + half_w_u)).abs() <= root_tau_tol,
            "right root tau={} vs exact={}",
            right_root.0,
            u_c + half_w_u
        );
        assert!(
            left_root.3 <= gap_tol && right_root.3 <= gap_tol,
            "residual gaps exceed {gap_tol:e}: {:?}",
            [left_root.3, right_root.3]
        );
        Ok(())
    }
}

/// Every point of a march lies on one side of the unit parameter square.
fn border_run(points: &[[f64; 2]]) -> bool {
    const EPS: f64 = 1.0e-9;
    !points.is_empty()
        && [|p: &[f64; 2]| p[0], |p: &[f64; 2]| p[1]]
            .into_iter()
            .any(|coord| {
                [0.0, 1.0]
                    .iter()
                    .any(|side| points.iter().all(|p| (coord(p) - side).abs() <= EPS))
            })
}
