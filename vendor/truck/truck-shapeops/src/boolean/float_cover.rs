#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! G-2: the float cover for crossed faces.
//!
//! R2's certified curve finder is a fixed seed grid; it cannot trace a real
//! transversal intersection that the grid misses. This module supplies the
//! upstream truck Boolean SSI as the float curve source: it converts each
//! authored rational patch to an exact truck NURBS surface (no fitting), meshes
//! both patches, runs [`intersection_curves`](crate::transversal::intersection_curve::intersection_curves),
//! and turns each refined polyline into face-parameter arcs. The certified
//! chain pieces override the float pieces where the pair carries Graph cells.
//!
//! Ends within `tau_in` of the face boundary are joined as `FloatDecided`
//! vertices with the distance recorded; an end farther away is an itemized
//! typed residual. The arcs then go through the TT-6 DCEL in float mode and
//! every bounded DCEL face lifts to a graded `RegularLeaf`.

use std::collections::{BTreeMap, BTreeSet};

use truck_base::cgmath64::{Point3, Vector4};
use truck_epistemics::{P2Grade, Policy};
use truck_geometry::prelude::{
    BSplineSurface, BoundedCurve, BoundedSurface, KnotVec, NurbsSurface, ParametricCurve,
    ParametricSurface, SearchNearestParameter,
};
use truck_meshalgo::prelude::{Collision, PolygonMesh, StructuredMesh};

use crate::transversal::intersection_curve::{
    intersection_curves, IntersectionCurveWithParameters,
};

use super::nary::{
    CertifiedTraceChain, ChainCell, FacePairContact, FaceRef, IntersectionCover, LeafSolid,
    PairOutcome, RegularLeaf, TraceFailure, CARRIER_LINK,
};
use crate::face_arrangement::{
    assemble_float, lift_float_leaves, ArcDraft, FaceArrangementRefusal, POINT_TOL,
};

/// The branch budget of one patch mesh. The mesh only has to seed the SSI; the
/// refined curve points are then projected onto both exact surfaces.
const MESH_DIVISIONS: f64 = 24.0;

/// The maximum number of samples kept from one refined float polyline.
const MAX_CURVE_SAMPLES: usize = 64;

/// Why one crossed face could not be covered by the float path.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FloatResidualKind {
    /// The authored face carries no exact patch the conversion can read.
    Patch,
    /// The patch mesh could not be built.
    Mesh,
    /// The SSI returned no curve (`None`).
    NoCurve,
    /// The SSI returned a curve whose points could not be projected.
    Projection,
    /// A curve point lies outside the face domain by more than `tau_in`.
    OutsideDomain,
    /// A curve end is farther than `tau_in` from the face boundary.
    FarEnd,
    /// A curve collapsed to fewer than two distinct points.
    Degenerate,
    /// The face's DCEL assembly refused.
    Arrangement,
    /// The arrangement built but produced no bounded face.
    NoFaces,
    /// No float curve reached the face (for example a certified-only pair).
    NoArcs,
}

impl FloatResidualKind {
    /// The stable machine slug.
    pub const fn label(self) -> &'static str {
        match self {
            FloatResidualKind::Patch => "patch",
            FloatResidualKind::Mesh => "mesh",
            FloatResidualKind::NoCurve => "no_curve",
            FloatResidualKind::Projection => "projection",
            FloatResidualKind::OutsideDomain => "outside_domain",
            FloatResidualKind::FarEnd => "far_end",
            FloatResidualKind::Degenerate => "degenerate",
            FloatResidualKind::Arrangement => "arrangement",
            FloatResidualKind::NoFaces => "no_faces",
            FloatResidualKind::NoArcs => "no_arcs",
        }
    }
}

/// One itemized float residual. It is never silently dropped: a face that
/// cannot be covered carries its residuals into the typed R2 witness.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatResidual {
    /// The residual class.
    pub kind: FloatResidualKind,
    /// The pair the residual came from, when there is one.
    pub pair: Option<(FaceRef, FaceRef)>,
    /// The measured parameter-space distance, for end residuals.
    pub distance: Option<f64>,
    /// The human-readable detail.
    pub detail: String,
}

impl FloatResidual {
    fn new(
        kind: FloatResidualKind,
        pair: Option<(FaceRef, FaceRef)>,
        distance: Option<f64>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            pair,
            distance,
            detail: detail.into(),
        }
    }
}

/// The per-pair L2/L3 record of the float path.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatPairRecord {
    /// The face pair.
    pub pair: (FaceRef, FaceRef),
    /// Whether the pair outcome is `Certified` (true) or `Unresolved` (false).
    pub certified: bool,
    /// Whether the pair carried Graph cells used as the certified override.
    pub certified_override: bool,
    /// The number of SSI curves returned.
    pub curves: usize,
    /// The number of float arcs kept on either face.
    pub arcs_kept: usize,
    /// The number of curve ends joined to the face boundary.
    pub ends_joined: usize,
    /// The maximum joined distance on either face.
    pub max_joined_distance: f64,
    /// The number of curve ends left as residuals.
    pub residual_ends: usize,
    /// The first typed failure, when the pair produced no usable float data.
    pub failure: Option<String>,
}

/// The L1-L5 counters of one float-cover run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FloatCoverReport {
    /// Crossed faces considered.
    pub faces: usize,
    /// Crossed faces with an exact patch conversion that passed the grid check.
    pub converted_faces: usize,
    /// Crossed faces whose patch conversion failed.
    pub conversion_failures: usize,
    /// Non-refused pairs tried.
    pub pairs_tried: usize,
    /// Pairs whose SSI returned at least one curve.
    pub pairs_with_curves: usize,
    /// Pairs whose SSI returned no curve.
    pub pairs_no_curve: usize,
    /// Pairs carrying a certified Graph override.
    pub pairs_with_certified_override: usize,
    /// SSI curves found in total.
    pub curves_found: usize,
    /// Curve ends joined to a face boundary.
    pub ends_joined: usize,
    /// The maximum joined parameter-space distance.
    pub max_joined_distance: f64,
    /// Curve ends left as `FarEnd` residuals.
    pub residual_ends: usize,
    /// Crossed faces whose DCEL assembled.
    pub arrangements_built: usize,
    /// Crossed faces whose DCEL refused.
    pub arrangement_failures: usize,
    /// Bounded DCEL faces seen over the assembled arrangements.
    pub dcel_faces: usize,
    /// Crossed faces successfully covered by graded leaves.
    pub faces_covered: usize,
    /// Crossed faces that remained excluded.
    pub faces_failed: usize,
    /// Regular leaves emitted (all float-derived or certified-override).
    pub leaves: usize,
    /// Float-decided leaves.
    pub float_leaves: usize,
    /// Certified leaves from the certified override.
    pub certified_leaves: usize,
    /// The `tau_in` value used for joining.
    pub tau_in: f64,
    /// The itemized residual count per cause label.
    pub residual_kinds: BTreeMap<&'static str, usize>,
}

impl FloatCoverReport {
    /// The deterministic L1-L5 summary line.
    pub fn summary_line(&self) -> String {
        let residuals = self
            .residual_kinds
            .iter()
            .map(|(label, count)| format!("{label}={count}"))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "G-2 float cover: tau_in={:.6e} faces={} converted={} conversion_failures={} \
             pairs_tried={} pairs_with_curves={} pairs_no_curve={} certified_override_pairs={} \
             curves={} ends_joined={} max_joined={:.6e} residual_ends={} residual_kinds=[{}] \
             arrangements={} arrangement_failures={} dcel_faces={} covered_faces={} failed_faces={} \
             leaves={} certified_leaves={} float_decided_leaves={}",
            self.tau_in,
            self.faces,
            self.converted_faces,
            self.conversion_failures,
            self.pairs_tried,
            self.pairs_with_curves,
            self.pairs_no_curve,
            self.pairs_with_certified_override,
            self.curves_found,
            self.ends_joined,
            self.max_joined_distance,
            self.residual_ends,
            residuals,
            self.arrangements_built,
            self.arrangement_failures,
            self.dcel_faces,
            self.faces_covered,
            self.faces_failed,
            self.leaves,
            self.certified_leaves,
            self.float_leaves,
        )
    }
}

/// The float outcome of one crossed face.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatFaceOutcome {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// The graded regular leaves, empty when the face stays excluded.
    pub leaves: Vec<RegularLeaf>,
    /// The typed witness when the face stays excluded.
    pub failure: Option<TraceFailure>,
    /// The itemized residuals of this face.
    pub residuals: Vec<FloatResidual>,
    /// Whether the SSI found at least one float curve for an incident pair.
    /// A face with curve evidence is never restored as a whole-face cell when
    /// its curves could not be joined.
    pub curve_evidence: bool,
}

/// The whole float-cover result: per-face outcomes and the L1-L5 report.
#[derive(Clone, Debug, PartialEq)]
pub struct FloatCoverOutcome {
    /// One outcome per crossed face, in ascending `(leaf, face)` order.
    pub faces: Vec<FloatFaceOutcome>,
    /// The counters.
    pub report: FloatCoverReport,
    /// The per-pair L2/L3 table.
    pub pairs: Vec<FloatPairRecord>,
}

impl FloatCoverOutcome {
    /// The cover cells of every successfully covered face.
    pub fn regular(&self) -> Vec<RegularLeaf> {
        self.faces
            .iter()
            .flat_map(|face| face.leaves.iter().cloned())
            .collect()
    }
}

/// An exact truck NURBS surface for one authored face.
struct FaceSurface {
    surface: NurbsSurface<Vector4>,
}

/// Builds the exact NURBS surface of one authored face: the recorded rational
/// net (degree, knots, control points, weights) when present, otherwise the
/// exact bilinear corner net of a straight-edge quad (the same corner rule the
/// carrier's face-local patch uses).
fn face_surface(leaf: &LeafSolid, face: FaceRef) -> Result<FaceSurface, String> {
    let authored = leaf
        .boundary()
        .faces()
        .get(face.face() as usize)
        .ok_or_else(|| "the face index is outside the authored boundary".to_string())?;
    let surface = if let Some(net) = authored.net() {
        net_surface(net)?
    } else {
        quad_surface(leaf, face)?
    };
    // L1: the converted surface must evaluate identically to the carrier's
    // face-local rational patch. This is the check the producer records; it is
    // never skipped and never relaxed.
    let patch = super::nary::face_local_patch(leaf, face)
        .map_err(|cause| format!("the face-local patch refused: {cause:?}"))?;
    for (u, v) in [(0.1, 0.2), (0.25, 0.75), (0.5, 0.5), (0.8, 0.4), (0.9, 0.9)] {
        let a = surface.subs(u, v);
        let b = patch
            .eval(u, v)
            .map_err(|cause| format!("the face-local patch refused a grid point: {cause:?}"))?;
        let scale = 1.0 + a.x.abs() + a.y.abs() + a.z.abs();
        if (a.x - b[0]).abs() > 1.0e-12 * scale
            || (a.y - b[1]).abs() > 1.0e-12 * scale
            || (a.z - b[2]).abs() > 1.0e-12 * scale
        {
            return Err(format!(
                "the converted NURBS surface deviates from the face-local patch at ({u}, {v})"
            ));
        }
    }
    Ok(FaceSurface { surface })
}

/// Builds the NURBS surface of one recorded rational net.
fn net_surface(net: &super::nary::RationalNet) -> Result<NurbsSurface<Vector4>, String> {
    let (degree_u, degree_v) = net.degrees();
    let knots_u = net.knots_u();
    let knots_v = net.knots_v();
    let control_u = knots_u
        .len()
        .checked_sub(degree_u + 1)
        .ok_or_else(|| "the u knot vector is shorter than its degree".to_string())?;
    let control_v = knots_v
        .len()
        .checked_sub(degree_v + 1)
        .ok_or_else(|| "the v knot vector is shorter than its degree".to_string())?;
    let expected = control_u
        .checked_mul(control_v)
        .ok_or_else(|| "the control net size overflows".to_string())?;
    let points = net.points();
    let weights = net.weights();
    if points.len() != expected || weights.len() != expected {
        return Err("the recorded control net does not match its knots".to_string());
    }
    let mut control: Vec<Vec<Vector4>> = Vec::with_capacity(control_u);
    for i in 0..control_u {
        let mut row = Vec::with_capacity(control_v);
        for j in 0..control_v {
            let index = i + control_u * j;
            let point = *points
                .get(index)
                .ok_or_else(|| "the control point index is outside the net".to_string())?;
            let weight = *weights
                .get(index)
                .ok_or_else(|| "the control weight index is outside the net".to_string())?;
            if !weight.is_finite() || weight == 0.0 {
                return Err("the recorded net carries a non-finite or zero weight".to_string());
            }
            row.push(Vector4::new(
                point[0] * weight,
                point[1] * weight,
                point[2] * weight,
                weight,
            ));
        }
        control.push(row);
    }
    Ok(NurbsSurface::new(BSplineSurface::new(
        (
            KnotVec::from(knots_u.to_vec()),
            KnotVec::from(knots_v.to_vec()),
        ),
        control,
    )))
}

/// Builds the exact bilinear corner surface of a straight-edge quad face.
fn quad_surface(leaf: &LeafSolid, face: FaceRef) -> Result<NurbsSurface<Vector4>, String> {
    let authored = leaf
        .boundary()
        .faces()
        .get(face.face() as usize)
        .ok_or_else(|| "the face index is outside the authored boundary".to_string())?;
    let loop_ = authored.loop_();
    if loop_.len() != 4 {
        return Err("the face carries no rational net and is not a quad".to_string());
    }
    let mut corners = Vec::with_capacity(4);
    for index in loop_ {
        let point = leaf
            .boundary()
            .vertices()
            .get(*index)
            .copied()
            .ok_or_else(|| "the face loop names a vertex outside the boundary".to_string())?;
        corners.push(Point3::new(point[0], point[1], point[2]));
    }
    let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
    let control = vec![
        vec![homogeneous(corners[0]), homogeneous(corners[3])],
        vec![homogeneous(corners[1]), homogeneous(corners[2])],
    ];
    Ok(NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    )))
}

/// Meshes one exact surface with a resolution scaled to the face's authored
/// bounding box. The mesh is only the SSI seed; the curve refinement happens on
/// the exact surfaces.
fn mesh_face(
    surface: &NurbsSurface<Vector4>,
    leaf: &LeafSolid,
    face: FaceRef,
) -> Result<PolygonMesh, String> {
    let [lo, hi] = leaf
        .boundary()
        .face_bbox(face.face() as usize)
        .ok_or_else(|| "the face carries no bounding box".to_string())?;
    let diagonal =
        ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2) + (hi[2] - lo[2]).powi(2)).sqrt();
    if !diagonal.is_finite() || diagonal <= 0.0 {
        return Err("the face bounding box is degenerate".to_string());
    }
    let tolerance = (diagonal / MESH_DIVISIONS).max(1.0e-9);
    let range = surface.range_tuple();
    Ok(StructuredMesh::from_surface(surface, range, tolerance).destruct())
}

/// A polyline in one face's `(u, v)` parameter square.
type UvPolyline = Vec<[f64; 2]>;

/// The clipped and joined form of one float curve on one face.
#[derive(Debug)]
struct JoinedCurve {
    polyline: UvPolyline,
    /// The largest model-space distance of any tolerance join on the curve.
    joined_distance: f64,
    /// Whether any point was moved to the face boundary (a tolerance join).
    joined: bool,
}

/// Evaluates one exact face surface at a finite parameter point.
fn surface_point(surface: &NurbsSurface<Vector4>, uv: [f64; 2]) -> Option<Point3> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite()).then_some(point)
}

/// The model-space distance between two parameter points on one face.
fn model_distance(surface: &NurbsSurface<Vector4>, left: [f64; 2], right: [f64; 2]) -> Option<f64> {
    let left = surface_point(surface, left)?;
    let right = surface_point(surface, right)?;
    Some(
        ((left.x - right.x).powi(2) + (left.y - right.y).powi(2) + (left.z - right.z).powi(2))
            .sqrt(),
    )
}

/// Clips one refined curve to `[0, 1]^2`, joins ends within `tau_in` (model
/// space) of the face boundary, and itemizes an end that is farther away.
/// Returns `None` with the residual when the curve cannot be used. The uv
/// distance is a secondary diagnostic; every recorded eta is the 3D distance
/// between the curve end and the boundary point it joins to.
fn clip_and_join(
    raw: &[[f64; 2]],
    tau_in: f64,
    pair: (FaceRef, FaceRef),
    surface: &NurbsSurface<Vector4>,
) -> Result<Option<JoinedCurve>, FloatResidual> {
    if raw.len() < 2 {
        return Err(FloatResidual::new(
            FloatResidualKind::Degenerate,
            Some(pair),
            None,
            "the curve carries fewer than two parameter points",
        ));
    }
    let mut points: UvPolyline = Vec::with_capacity(raw.len());
    let mut joined_distance = 0.0_f64;
    let mut joined = false;
    let mut max_outside = 0.0_f64;
    for &uv in raw {
        if !uv[0].is_finite() || !uv[1].is_finite() {
            return Err(FloatResidual::new(
                FloatResidualKind::Projection,
                Some(pair),
                None,
                "the curve carries a non-finite parameter point",
            ));
        }
        let clamped = [uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)];
        let outside = if clamped == uv {
            0.0
        } else {
            model_distance(surface, uv, clamped).ok_or_else(|| {
                FloatResidual::new(
                    FloatResidualKind::Projection,
                    Some(pair),
                    None,
                    "the exact surface cannot evaluate a curve point outside the domain",
                )
            })?
        };
        if outside > tau_in {
            max_outside = max_outside.max(outside);
            continue;
        }
        if outside > 0.0 {
            joined = true;
        }
        joined_distance = joined_distance.max(outside);
        points.push(clamped);
    }
    if max_outside > tau_in {
        return Err(FloatResidual::new(
            FloatResidualKind::OutsideDomain,
            Some(pair),
            Some(max_outside),
            format!(
                "the curve leaves the face domain by {max_outside:.6e} model units (> tau_in {tau_in:.6e})"
            ),
        ));
    }
    points.dedup_by(|left, right| {
        (left[0] - right[0]).abs() <= POINT_TOL && (left[1] - right[1]).abs() <= POINT_TOL
    });
    if points.len() < 2 {
        return Err(FloatResidual::new(
            FloatResidualKind::Degenerate,
            Some(pair),
            None,
            "the clipped curve collapses to fewer than two distinct points",
        ));
    }
    let closed = (points[0][0] - points[points.len() - 1][0]).abs() <= POINT_TOL
        && (points[0][1] - points[points.len() - 1][1]).abs() <= POINT_TOL;
    if !closed {
        for end in [0usize, 1usize] {
            let Some(point) = points.get_mut(end) else {
                continue;
            };
            let target = nearest_boundary_point(*point);
            let uv_distance = boundary_distance(*point);
            if uv_distance <= POINT_TOL {
                continue;
            }
            let distance = model_distance(surface, *point, target).ok_or_else(|| {
                FloatResidual::new(
                    FloatResidualKind::Projection,
                    Some(pair),
                    None,
                    "the exact surface cannot evaluate a curve end or its boundary target",
                )
            })?;
            if distance > tau_in {
                return Err(FloatResidual::new(
                    FloatResidualKind::FarEnd,
                    Some(pair),
                    Some(distance),
                    format!(
                        "a curve end is {distance:.6e} model units from the face boundary (> tau_in {tau_in:.6e}); uv distance {uv_distance:.6e}"
                    ),
                ));
            }
            joined = true;
            joined_distance = joined_distance.max(distance);
            *point = target;
        }
        points.dedup_by(|left, right| {
            (left[0] - right[0]).abs() <= POINT_TOL && (left[1] - right[1]).abs() <= POINT_TOL
        });
    }
    if points.len() < 2 {
        return Err(FloatResidual::new(
            FloatResidualKind::Degenerate,
            Some(pair),
            None,
            "the joined curve collapses to fewer than two distinct points",
        ));
    }
    Ok(Some(JoinedCurve {
        polyline: points,
        joined_distance,
        joined,
    }))
}

/// The parameter-space distance from a point to the boundary of `[0,1]^2`.
fn boundary_distance(point: [f64; 2]) -> f64 {
    let mut distance = f64::INFINITY;
    for axis in 0..2usize {
        distance = distance
            .min(point[axis].abs())
            .min((1.0 - point[axis]).abs());
    }
    distance.max(0.0)
}

/// The nearest point on the boundary of `[0,1]^2`.
fn nearest_boundary_point(point: [f64; 2]) -> [f64; 2] {
    let candidates = [
        [0.0, point[1]],
        [1.0, point[1]],
        [point[0], 0.0],
        [point[0], 1.0],
    ];
    let mut best = candidates[0];
    let mut best_distance = f64::INFINITY;
    for candidate in candidates {
        let distance = (candidate[0] - point[0]).powi(2) + (candidate[1] - point[1]).powi(2);
        if distance < best_distance {
            best_distance = distance;
            best = candidate;
        }
    }
    best
}

/// Projects the refined 3D curve onto both exact surfaces and returns the
/// parameter polylines on `(left, right)`.
fn project_curve(
    curve: &IntersectionCurveWithParameters<NurbsSurface<Vector4>, NurbsSurface<Vector4>>,
    left: &NurbsSurface<Vector4>,
    right: &NurbsSurface<Vector4>,
    sample_hint: usize,
) -> (UvPolyline, UvPolyline) {
    let (t0, t1) = curve.range_tuple();
    if !t0.is_finite() || !t1.is_finite() || !(t1 > t0) {
        return (Vec::new(), Vec::new());
    }
    let samples = sample_hint.clamp(4, MAX_CURVE_SAMPLES);
    let mut left_uv = Vec::with_capacity(samples + 1);
    let mut right_uv = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let t = t0 + (t1 - t0) * i as f64 / samples as f64;
        let point = curve.subs(t);
        let l = left.search_nearest_parameter(point, None, 20);
        let r = right.search_nearest_parameter(point, None, 20);
        if let (Some(l), Some(r)) = (l, r) {
            left_uv.push([l.0, l.1]);
            right_uv.push([r.0, r.1]);
        }
    }
    (left_uv, right_uv)
}

/// The certified Graph-cell override arcs of one side of a chain: every maximal
/// chain of Graph cells projects to a straight segment along its longer
/// projected axis, exactly as the certified TT-6 producer reads a Graph run.
fn certified_arcs(
    chain: &CertifiedTraceChain,
    right: bool,
    next_run: &mut usize,
    _tau_in: f64,
) -> Vec<ArcDraft> {
    let mut out = Vec::new();
    for links in chain.maximal_chains() {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut cells = 0usize;
        for &link in &links {
            let Some(ChainCell::Graph(cell)) = chain.cells().get(link) else {
                continue;
            };
            let chart = cell.chart_box();
            let box_ = if right {
                [chart[2], chart[3]]
            } else {
                [chart[0], chart[1]]
            };
            let mut clipped = [[0.0; 2]; 2];
            for axis in 0..2usize {
                clipped[axis] = [box_[axis][0].max(0.0), box_[axis][1].min(1.0)];
                if clipped[axis][0] >= clipped[axis][1] {
                    clipped[axis] = [0.0, 0.0];
                }
                lo[axis] = lo[axis].min(clipped[axis][0]);
                hi[axis] = hi[axis].max(clipped[axis][1]);
            }
            cells += 1;
        }
        if cells == 0 {
            continue;
        }
        let width_u = hi[0] - lo[0];
        let width_v = hi[1] - lo[1];
        if width_u <= POINT_TOL && width_v <= POINT_TOL {
            continue;
        }
        let vertices = if width_v >= width_u {
            let u = 0.5 * lo[0] + 0.5 * hi[0];
            vec![[u, lo[1]], [u, hi[1]]]
        } else {
            let v = 0.5 * lo[1] + 0.5 * hi[1];
            vec![[lo[0], v], [hi[0], v]]
        };
        out.push(ArcDraft {
            run: *next_run,
            preimages: Vec::new(),
            vertices,
            tube_radius: POINT_TOL,
        });
        *next_run = next_run.saturating_add(1);
    }
    out
}

/// Appends the certified Graph-cell override arcs of one pair when the float
/// SSI supplied no curve. The runs are recorded as certified so a leaf bounded
/// only by them keeps the certified constructor.
#[allow(clippy::too_many_arguments)]
fn append_certified_fallback(
    chain: &CertifiedTraceChain,
    keys: [(usize, u32); 2],
    wanted: [bool; 2],
    crossed_set: &BTreeSet<(usize, u32)>,
    next_run: &mut usize,
    arcs: &mut BTreeMap<(usize, u32), Vec<ArcDraft>>,
    certified_runs: &mut BTreeMap<(usize, u32), Vec<usize>>,
    joined_runs: &mut BTreeMap<(usize, u32), Vec<usize>>,
    surfaces: &BTreeMap<(usize, u32), NurbsSurface<Vector4>>,
    residuals: &mut BTreeMap<(usize, u32), Vec<FloatResidual>>,
    pair: (FaceRef, FaceRef),
    record: &mut FloatPairRecord,
    report: &mut FloatCoverReport,
    tau_in: f64,
) {
    for (slot, (key, is_right)) in [(keys[0], false), (keys[1], true)].into_iter().enumerate() {
        if !crossed_set.contains(&key) || !wanted[slot] {
            continue;
        }
        let side_arcs = certified_arcs(chain, is_right, next_run, tau_in);
        if side_arcs.is_empty() {
            continue;
        }
        let Some(surface) = surfaces.get(&key) else {
            residuals.entry(key).or_default().push(FloatResidual::new(
                FloatResidualKind::Patch,
                Some(pair),
                None,
                "the certified override has no exact patch to measure its joins",
            ));
            continue;
        };
        let mut kept = Vec::with_capacity(side_arcs.len());
        for mut arc in side_arcs {
            let raw = arc.vertices.clone();
            match clip_and_join(&raw, tau_in, pair, surface) {
                Ok(Some(joined)) => {
                    arc.vertices = joined.polyline;
                    if joined.joined {
                        joined_runs.entry(key).or_default().push(arc.run);
                    }
                    kept.push(arc);
                }
                Ok(None) => {}
                Err(residual) => {
                    record.residual_ends += 1;
                    report.residual_ends += 1;
                    residuals.entry(key).or_default().push(residual);
                    // The certified piece is not fabricated into a join; it is
                    // kept as an unjoined interior segment and itemized.
                    kept.push(arc);
                }
            }
        }
        if kept.is_empty() {
            continue;
        }
        record.arcs_kept += kept.len();
        let runs: Vec<usize> = kept.iter().map(|arc| arc.run).collect();
        arcs.entry(key).or_default().append(&mut kept);
        certified_runs.entry(key).or_default().extend(runs);
    }
    if record.arcs_kept > 0 {
        record.certified_override = true;
        report.pairs_with_certified_override += 1;
    }
}

/// Builds a typed R2 witness from a face's residual list.
fn failure_witness(leaf: usize, face: u32, residuals: &[FloatResidual]) -> TraceFailure {
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for residual in residuals {
        *counts.entry(residual.kind.label()).or_insert(0) += 1;
    }
    let histogram = counts
        .iter()
        .map(|(label, count)| format!("{label}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    let details = residuals
        .iter()
        .take(8)
        .map(|residual| format!("{}:{}", residual.kind.label(), residual.detail))
        .collect::<Vec<_>>()
        .join("; ");
    TraceFailure::new(
        CARRIER_LINK,
        format!(
            "cover leaf {leaf} face {face}: the float cover left the cell excluded \
             (residuals={} [{histogram}]): {details}",
            residuals.len()
        ),
    )
}

/// Runs the G-2 float cover over every crossed face.
///
/// `trace_state[leaf][face]` is R2's crossed-face marker (`1` certified, `2`
/// unresolved); only faces with a nonzero marker are considered. The returned
/// per-face outcomes are in ascending `(leaf, face)` order and deterministic.
pub fn float_cover(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    trace_state: &[Vec<u8>],
) -> FloatCoverOutcome {
    let tau_in = Policy::default_construction().tau_in;
    let mut report = FloatCoverReport {
        tau_in,
        ..FloatCoverReport::default()
    };
    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();
    let crossed_set: BTreeSet<(usize, u32)> = crossed.iter().copied().collect();
    report.faces = crossed.len();

    let mut surfaces: BTreeMap<(usize, u32), NurbsSurface<Vector4>> = BTreeMap::new();
    let mut residuals: BTreeMap<(usize, u32), Vec<FloatResidual>> = BTreeMap::new();
    for &(leaf, face) in &crossed {
        let reference = FaceRef::new(leaf, face);
        let Some(leaf_solid) = leaves.get(leaf) else {
            report.conversion_failures += 1;
            residuals
                .entry((leaf, face))
                .or_default()
                .push(FloatResidual::new(
                    FloatResidualKind::Patch,
                    None,
                    None,
                    "the crossed face names a leaf outside the input",
                ));
            continue;
        };
        match face_surface(leaf_solid, reference) {
            Ok(converted) => {
                report.converted_faces += 1;
                surfaces.insert((leaf, face), converted.surface);
            }
            Err(detail) => {
                report.conversion_failures += 1;
                residuals
                    .entry((leaf, face))
                    .or_default()
                    .push(FloatResidual::new(
                        FloatResidualKind::Patch,
                        None,
                        None,
                        detail,
                    ));
            }
        }
    }

    let mut arcs: BTreeMap<(usize, u32), Vec<ArcDraft>> = BTreeMap::new();
    let mut certified_runs: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    let mut joined_runs: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    let mut curve_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut meshes: BTreeMap<(usize, u32), PolygonMesh> = BTreeMap::new();
    let mut next_run = 0usize;
    let mut pair_records = Vec::new();

    for pair in pairs {
        let left = pair.left();
        let right = pair.right();
        let left_key = (left.leaf(), left.face());
        let right_key = (right.leaf(), right.face());
        let left_crossed = crossed_set.contains(&left_key);
        let right_crossed = crossed_set.contains(&right_key);
        if !left_crossed && !right_crossed {
            continue;
        }
        // A refused pair contributes no trace; the trace-state marker is zero
        // for it, so this is defensive only.
        let certified = matches!(pair.outcome(), PairOutcome::Certified(_));
        if !certified && !matches!(pair.outcome(), PairOutcome::Unresolved(_)) {
            continue;
        }
        report.pairs_tried += 1;
        let mut record = FloatPairRecord {
            pair: (left, right),
            certified,
            certified_override: false,
            curves: 0,
            arcs_kept: 0,
            ends_joined: 0,
            max_joined_distance: 0.0,
            residual_ends: 0,
            failure: None,
        };
        let chain = pair.outcome().chain();
        let has_graph = chain.is_some_and(|chain| chain.graph_cell_count() > 0);
        let pair_refs = Some((left, right));
        let (Some(left_surface), Some(right_surface)) =
            (surfaces.get(&left_key), surfaces.get(&right_key))
        else {
            let detail = "one side carries no exact converted patch";
            record.failure = Some(detail.to_string());
            for key in [left_key, right_key] {
                if crossed_set.contains(&key) {
                    residuals.entry(key).or_default().push(FloatResidual::new(
                        FloatResidualKind::Patch,
                        pair_refs,
                        None,
                        detail,
                    ));
                }
            }
            if let (true, Some(chain)) = (has_graph, chain) {
                append_certified_fallback(
                    chain,
                    [left_key, right_key],
                    [true, true],
                    &crossed_set,
                    &mut next_run,
                    &mut arcs,
                    &mut certified_runs,
                    &mut joined_runs,
                    &surfaces,
                    &mut residuals,
                    (left, right),
                    &mut record,
                    &mut report,
                    tau_in,
                );
            }
            pair_records.push(record);
            continue;
        };
        if !meshes.contains_key(&left_key) {
            match mesh_face(left_surface, &leaves[left.leaf()], left) {
                Ok(mesh) => {
                    meshes.insert(left_key, mesh);
                }
                Err(detail) => {
                    record.failure = Some(detail.clone());
                    residuals
                        .entry(left_key)
                        .or_default()
                        .push(FloatResidual::new(
                            FloatResidualKind::Mesh,
                            pair_refs,
                            None,
                            detail,
                        ));
                }
            }
        }
        if !meshes.contains_key(&right_key) {
            match mesh_face(right_surface, &leaves[right.leaf()], right) {
                Ok(mesh) => {
                    meshes.insert(right_key, mesh);
                }
                Err(detail) => {
                    record.failure = Some(detail.clone());
                    residuals
                        .entry(right_key)
                        .or_default()
                        .push(FloatResidual::new(
                            FloatResidualKind::Mesh,
                            pair_refs,
                            None,
                            detail,
                        ));
                }
            }
        }
        let (Some(left_mesh), Some(right_mesh)) = (meshes.get(&left_key), meshes.get(&right_key))
        else {
            if let (true, Some(chain)) = (has_graph, chain) {
                append_certified_fallback(
                    chain,
                    [left_key, right_key],
                    [true, true],
                    &crossed_set,
                    &mut next_run,
                    &mut arcs,
                    &mut certified_runs,
                    &mut joined_runs,
                    &surfaces,
                    &mut residuals,
                    (left, right),
                    &mut record,
                    &mut report,
                    tau_in,
                );
            }
            pair_records.push(record);
            continue;
        };
        let interference = left_mesh.extract_interference(right_mesh);
        let Some(curves) = intersection_curves(
            left_surface.clone(),
            left_mesh,
            right_surface.clone(),
            right_mesh,
        ) else {
            record.failure = Some("intersection_curves returned None".to_string());
            report.pairs_no_curve += 1;
            for key in [left_key, right_key] {
                if crossed_set.contains(&key) {
                    residuals.entry(key).or_default().push(FloatResidual::new(
                        FloatResidualKind::NoCurve,
                        pair_refs,
                        None,
                        format!(
                            "the SSI returned no curve ({} mesh interference segments)",
                            interference.len()
                        ),
                    ));
                }
            }
            if let (true, Some(chain)) = (has_graph, chain) {
                append_certified_fallback(
                    chain,
                    [left_key, right_key],
                    [true, true],
                    &crossed_set,
                    &mut next_run,
                    &mut arcs,
                    &mut certified_runs,
                    &mut joined_runs,
                    &surfaces,
                    &mut residuals,
                    (left, right),
                    &mut record,
                    &mut report,
                    tau_in,
                );
            }
            pair_records.push(record);
            continue;
        };
        record.curves = curves.len();
        report.curves_found += curves.len();
        if !curves.is_empty() {
            for key in [left_key, right_key] {
                if crossed_set.contains(&key) {
                    curve_faces.insert(key);
                }
            }
        }
        if curves.is_empty() {
            report.pairs_no_curve += 1;
            record.failure = Some("intersection_curves returned an empty curve list".to_string());
            for key in [left_key, right_key] {
                if crossed_set.contains(&key) {
                    residuals.entry(key).or_default().push(FloatResidual::new(
                        FloatResidualKind::NoCurve,
                        pair_refs,
                        None,
                        "the SSI returned an empty curve list",
                    ));
                }
            }
            if let (true, Some(chain)) = (has_graph, chain) {
                append_certified_fallback(
                    chain,
                    [left_key, right_key],
                    [true, true],
                    &crossed_set,
                    &mut next_run,
                    &mut arcs,
                    &mut certified_runs,
                    &mut joined_runs,
                    &surfaces,
                    &mut residuals,
                    (left, right),
                    &mut record,
                    &mut report,
                    tau_in,
                );
            }
            pair_records.push(record);
            continue;
        }
        report.pairs_with_curves += 1;
        let mut float_added = [false, false];
        for (raw, curve) in curves {
            let hint = raw.len().saturating_sub(1);
            let (left_raw, right_raw) = project_curve(&curve, left_surface, right_surface, hint);
            if left_raw.is_empty() || right_raw.is_empty() {
                record.failure =
                    Some("a refined curve point did not project to both faces".to_string());
                for key in [left_key, right_key] {
                    if crossed_set.contains(&key) {
                        residuals.entry(key).or_default().push(FloatResidual::new(
                            FloatResidualKind::Projection,
                            pair_refs,
                            None,
                            "a refined curve point did not project to both faces",
                        ));
                    }
                }
                continue;
            }
            for (slot, (key, raw)) in [(left_key, &left_raw), (right_key, &right_raw)]
                .into_iter()
                .enumerate()
            {
                let Some(surface) = surfaces.get(&key) else {
                    continue;
                };
                match clip_and_join(raw, tau_in, (left, right), surface) {
                    Ok(Some(joined)) => {
                        let run = next_run;
                        next_run = next_run.saturating_add(1);
                        let joined_flag = joined.joined;
                        let joined_distance = joined.joined_distance;
                        arcs.entry(key).or_default().push(ArcDraft {
                            run,
                            preimages: Vec::new(),
                            vertices: joined.polyline,
                            tube_radius: POINT_TOL,
                        });
                        if joined_flag {
                            joined_runs.entry(key).or_default().push(run);
                        }
                        record.arcs_kept += 1;
                        float_added[slot] = true;
                        record.ends_joined += 2;
                        record.max_joined_distance =
                            record.max_joined_distance.max(joined_distance);
                        report.ends_joined += 2;
                        report.max_joined_distance =
                            report.max_joined_distance.max(joined_distance);
                    }
                    Ok(None) => {}
                    Err(residual) => {
                        record.residual_ends += 1;
                        report.residual_ends += 1;
                        residuals.entry(key).or_default().push(residual);
                    }
                }
            }
        }
        if has_graph && (!float_added[0] || !float_added[1]) {
            if let Some(chain) = chain {
                append_certified_fallback(
                    chain,
                    [left_key, right_key],
                    [!float_added[0], !float_added[1]],
                    &crossed_set,
                    &mut next_run,
                    &mut arcs,
                    &mut certified_runs,
                    &mut joined_runs,
                    &surfaces,
                    &mut residuals,
                    (left, right),
                    &mut record,
                    &mut report,
                    tau_in,
                );
            }
        }
        pair_records.push(record);
    }

    let mut faces = Vec::with_capacity(crossed.len());
    for &(leaf, face) in &crossed {
        let key = (leaf, face);
        let mut face_residuals = residuals.remove(&key).unwrap_or_default();
        let face_arcs = arcs.remove(&key).unwrap_or_default();
        let certified = certified_runs.remove(&key).unwrap_or_default();
        let joined = joined_runs.remove(&key).unwrap_or_default();
        if face_arcs.is_empty() {
            if face_residuals.is_empty() {
                face_residuals.push(FloatResidual::new(
                    FloatResidualKind::NoArcs,
                    None,
                    None,
                    "no float curve reached the face",
                ));
            }
            report.faces_failed += 1;
            let failure = failure_witness(leaf, face, &face_residuals);
            faces.push(FloatFaceOutcome {
                leaf,
                face,
                leaves: Vec::new(),
                failure: Some(failure),
                residuals: face_residuals,
                curve_evidence: curve_faces.contains(&key),
            });
            continue;
        }
        match assemble_float([[0.0, 0.0], [1.0, 1.0]], face_arcs) {
            Ok(certificate) => {
                report.arrangements_built += 1;
                report.dcel_faces += certificate
                    .dcel
                    .faces
                    .iter()
                    .filter(|dcel_face| dcel_face.bounded)
                    .count();
                let Some(leaf_solid) = leaves.get(leaf) else {
                    report.faces_failed += 1;
                    let failure = failure_witness(leaf, face, &face_residuals);
                    faces.push(FloatFaceOutcome {
                        leaf,
                        face,
                        leaves: Vec::new(),
                        failure: Some(failure),
                        residuals: face_residuals,
                        curve_evidence: curve_faces.contains(&key),
                    });
                    continue;
                };
                let cells = lift_float_leaves(
                    &certificate,
                    leaf_solid,
                    FaceRef::new(leaf, face),
                    &certified,
                    &joined,
                );
                if cells.is_empty() {
                    report.faces_failed += 1;
                    face_residuals.push(FloatResidual::new(
                        FloatResidualKind::NoFaces,
                        None,
                        None,
                        "the float arrangement produced no liftable bounded face",
                    ));
                    let failure = failure_witness(leaf, face, &face_residuals);
                    faces.push(FloatFaceOutcome {
                        leaf,
                        face,
                        leaves: Vec::new(),
                        failure: Some(failure),
                        residuals: face_residuals,
                        curve_evidence: curve_faces.contains(&key),
                    });
                } else {
                    report.faces_covered += 1;
                    for cell in &cells {
                        report.leaves += 1;
                        if matches!(cell.grade(), P2Grade::Certified) {
                            report.certified_leaves += 1;
                        } else {
                            report.float_leaves += 1;
                        }
                    }
                    faces.push(FloatFaceOutcome {
                        leaf,
                        face,
                        leaves: cells,
                        failure: None,
                        residuals: face_residuals,
                        curve_evidence: curve_faces.contains(&key),
                    });
                }
            }
            Err(refusal) => {
                report.arrangement_failures += 1;
                face_residuals.push(FloatResidual::new(
                    FloatResidualKind::Arrangement,
                    None,
                    None,
                    format!("the float DCEL refused: {}", refusal_code(&refusal)),
                ));
                report.faces_failed += 1;
                let failure = failure_witness(leaf, face, &face_residuals);
                faces.push(FloatFaceOutcome {
                    leaf,
                    face,
                    leaves: Vec::new(),
                    failure: Some(failure),
                    residuals: face_residuals,
                    curve_evidence: curve_faces.contains(&key),
                });
            }
        }
    }

    for face in &faces {
        for residual in &face.residuals {
            *report
                .residual_kinds
                .entry(residual.kind.label())
                .or_insert(0) += 1;
        }
    }
    if std::env::var("LOOK_G2_FACES").as_deref() == Ok("1") {
        for face in &faces {
            if !face.residuals.is_empty() {
                let kinds: Vec<&str> = face
                    .residuals
                    .iter()
                    .map(|residual| residual.kind.label())
                    .collect();
                eprintln!(
                    "G-2 face {}:{} leaves={} curve_evidence={} residuals={:?}",
                    face.leaf,
                    face.face,
                    face.leaves.len(),
                    face.curve_evidence,
                    kinds
                );
            }
        }
    }
    eprintln!("{}", report.summary_line());
    if std::env::var("LOOK_G2_PAIRS").as_deref() == Ok("1") {
        for record in &pair_records {
            eprintln!(
                "G-2 pair {}:{} x {}:{} certified={} override={} curves={} arcs={} joined={} \
                 max_joined={:.6e} residual_ends={} failure={}",
                record.pair.0.leaf(),
                record.pair.0.face(),
                record.pair.1.leaf(),
                record.pair.1.face(),
                record.certified,
                record.certified_override,
                record.curves,
                record.arcs_kept,
                record.ends_joined,
                record.max_joined_distance,
                record.residual_ends,
                record.failure.clone().unwrap_or_default(),
            );
        }
    }
    FloatCoverOutcome {
        faces,
        report,
        pairs: pair_records,
    }
}

/// The stable label of an arrangement refusal.
fn refusal_code(refusal: &FaceArrangementRefusal) -> &'static str {
    refusal.code()
}

/// Builds a cover from a certified `Contacts` cover and the float outcomes:
/// whole-face certified cells stay untouched, each correctly covered crossed
/// face contributes its graded leaves, and a face whose float arrangement
/// failed keeps a typed exclusion.
pub fn merge_float_cover(base: &IntersectionCover, float: &FloatCoverOutcome) -> IntersectionCover {
    let mut regular: Vec<RegularLeaf> = base.regular().to_vec();
    for face in &float.faces {
        regular.extend(face.leaves.iter().cloned());
    }
    let mut excluded = Vec::new();
    let mut covered: BTreeSet<(usize, u32)> = float
        .faces
        .iter()
        .filter(|face| !face.leaves.is_empty())
        .map(|face| (face.leaf, face.face))
        .collect();
    for cell in base.excluded() {
        let key = (cell.leaf(), cell.face());
        if covered.contains(&key) {
            continue;
        }
        if let Some(outcome) = float
            .faces
            .iter()
            .find(|face| face.leaf == key.0 && face.face == key.1)
        {
            if let Some(failure) = &outcome.failure {
                excluded.push(super::nary::ExcludedLeaf::new(
                    key.0,
                    key.1,
                    failure.clone(),
                ));
            } else {
                excluded.push(cell.clone());
            }
        } else {
            excluded.push(cell.clone());
        }
    }
    covered.clear();
    let tier = if excluded.is_empty() {
        super::nary::ExhaustivenessTier::Complete
    } else {
        super::nary::ExhaustivenessTier::Incomplete
    };
    IntersectionCover::from_parts_with_singular(
        regular,
        excluded,
        base.singular().to_vec(),
        base.face_incidence().to_vec(),
        tier,
    )
}

#[cfg(test)]
// H-1 bans unwrap/expect/panic on paths reachable from untrusted geometry.
// These tests assert on hand-built dyadic fixtures; the unwraps cannot fire.
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::boolean::nary::carrier_bspline::RationalPatch;
    use crate::boolean::nary::{CarrierClass, LeafBoundary};
    use truck_geometry::prelude::Point3;

    fn rational_net() -> super::super::nary::RationalNet {
        super::super::nary::RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            vec![
                [0.0, 0.0, 0.0],
                [0.5, 0.0, 0.5],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.5, 1.0, 0.5],
                [1.0, 1.0, 0.0],
            ],
            vec![1.0; 6],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .expect("the synthetic net is well formed")
    }

    #[test]
    fn conversion_evaluates_identically_on_a_grid() {
        let net = rational_net();
        let surface = net_surface(&net).expect("the net converts");
        let patch = RationalPatch::new(
            net.points().to_vec(),
            net.weights().to_vec(),
            net.degrees().0,
            net.degrees().1,
        )
        .expect("the rational patch admits");
        for i in 0..=8 {
            for j in 0..=8 {
                let u = i as f64 / 8.0;
                let v = j as f64 / 8.0;
                let a = surface.subs(u, v);
                let b = patch.eval(u, v).expect("the patch evaluates");
                let scale = 1.0 + a.x.abs() + a.y.abs() + a.z.abs();
                assert!((a.x - b[0]).abs() <= 1.0e-12 * scale);
                assert!((a.y - b[1]).abs() <= 1.0e-12 * scale);
                assert!((a.z - b[2]).abs() <= 1.0e-12 * scale);
            }
        }
    }

    fn cube_boundary() -> LeafBoundary {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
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
            vertices,
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .expect("the cube is closed and oriented")
    }

    #[test]
    fn a_float_leaf_is_never_certified() {
        let leaf = LeafSolid::from_boundary(0, cube_boundary());
        let arcs = vec![ArcDraft {
            run: 0,
            preimages: Vec::new(),
            vertices: vec![[0.5, 0.0], [0.5, 1.0]],
            tube_radius: POINT_TOL,
        }];
        let certificate =
            assemble_float([[0.0, 0.0], [1.0, 1.0]], arcs).expect("the float DCEL assembles");
        let cells = lift_float_leaves(&certificate, &leaf, FaceRef::new(0, 0), &[], &[]);
        assert!(!cells.is_empty(), "the float arrangement lifts faces");
        let bounded = certificate
            .dcel
            .faces
            .iter()
            .filter(|face| face.bounded)
            .count();
        assert_eq!(
            bounded, 2,
            "one chord splits the face into two bounded halves"
        );
        assert!(
            cells
                .iter()
                .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
            "no float-derived leaf is ever certified"
        );
    }

    fn unit_surface() -> NurbsSurface<Vector4> {
        let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
        let control = vec![
            vec![
                homogeneous(Point3::new(0.0, 0.0, 0.0)),
                homogeneous(Point3::new(0.0, 1.0, 0.0)),
            ],
            vec![
                homogeneous(Point3::new(1.0, 0.0, 0.0)),
                homogeneous(Point3::new(1.0, 1.0, 0.0)),
            ],
        ];
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            control,
        ))
    }

    #[test]
    fn a_tolerance_joined_vertex_is_float_decided() {
        let leaf = LeafSolid::from_boundary(0, cube_boundary());
        let arcs = vec![ArcDraft {
            run: 0,
            preimages: Vec::new(),
            vertices: vec![[0.5, 0.0], [0.5, 1.0]],
            tube_radius: POINT_TOL,
        }];
        let certificate =
            assemble_float([[0.0, 0.0], [1.0, 1.0]], arcs).expect("the float DCEL assembles");
        // The certified override names the run certified, but the run carries a
        // tolerance join: every leaf touching it must be FloatDecided.
        let cells = lift_float_leaves(&certificate, &leaf, FaceRef::new(0, 0), &[0], &[0]);
        assert!(!cells.is_empty(), "the arrangement lifts the certified run");
        assert!(
            cells
                .iter()
                .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
            "a tolerance-joined certified run makes the leaf FloatDecided"
        );
    }

    #[test]
    fn a_bridge_to_a_joined_vertex_is_float_decided() {
        let leaf = LeafSolid::from_boundary(0, cube_boundary());
        let arcs = vec![ArcDraft {
            run: 0,
            preimages: Vec::new(),
            vertices: vec![[0.5, 0.05], [0.5, 0.95]],
            tube_radius: 0.1,
        }];
        let certificate =
            assemble_float([[0.0, 0.0], [1.0, 1.0]], arcs).expect("the float DCEL assembles");
        // The DCEL bridges both interior ends to the boundary. Those bridge
        // edges are not original face-boundary edges, so a leaf bounded by one
        // is never certified even though the run itself is certified.
        let cells = lift_float_leaves(&certificate, &leaf, FaceRef::new(0, 0), &[0], &[]);
        assert!(!cells.is_empty(), "the arrangement lifts the bridged run");
        assert!(
            cells
                .iter()
                .all(|cell| !matches!(cell.grade(), P2Grade::Certified)),
            "a bridged tolerance vertex makes the leaf FloatDecided"
        );
    }

    #[test]
    fn no_intersection_yields_no_curve() {
        let left = quad_surface(
            &LeafSolid::from_boundary(0, cube_boundary()),
            FaceRef::new(0, 1),
        )
        .expect("the top face converts");
        let vertices = vec![
            [0.0, 0.0, 3.0],
            [1.0, 0.0, 3.0],
            [1.0, 1.0, 3.0],
            [0.0, 1.0, 3.0],
            [0.0, 0.0, 4.0],
            [1.0, 0.0, 4.0],
            [1.0, 1.0, 4.0],
            [0.0, 1.0, 4.0],
        ];
        let face = [0, 3, 2, 1];
        let _ = (vertices, face);
        let right = {
            let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
            let control = vec![
                vec![
                    homogeneous(Point3::new(0.0, 0.0, 3.0)),
                    homogeneous(Point3::new(0.0, 1.0, 3.0)),
                ],
                vec![
                    homogeneous(Point3::new(1.0, 0.0, 3.0)),
                    homogeneous(Point3::new(1.0, 1.0, 3.0)),
                ],
            ];
            NurbsSurface::new(BSplineSurface::new(
                (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
                control,
            ))
        };
        let left_range = left.range_tuple();
        let right_range = right.range_tuple();
        let left_mesh = StructuredMesh::from_surface(&left, left_range, 0.05).destruct();
        let right_mesh = StructuredMesh::from_surface(&right, right_range, 0.05).destruct();
        assert!(intersection_curves(left, &left_mesh, right, &right_mesh)
            .is_none_or(|curves| curves.is_empty()));
    }

    #[test]
    fn an_end_farther_than_tau_in_is_a_residual() {
        let residual = clip_and_join(
            &[[0.5, 0.5], [0.5, 0.8]],
            Policy::default_construction().tau_in,
            (FaceRef::new(0, 0), FaceRef::new(1, 0)),
            &unit_surface(),
        )
        .expect_err("an interior end is not joined");
        assert_eq!(residual.kind, FloatResidualKind::FarEnd);
        assert!(residual.distance.unwrap_or(0.0) > 0.1);
    }

    #[test]
    fn an_end_within_tau_in_is_joined_and_recorded() {
        let joined = clip_and_join(
            &[[0.5, 0.0], [0.5, 0.98]],
            Policy::default_construction().tau_in,
            (FaceRef::new(0, 0), FaceRef::new(1, 0)),
            &unit_surface(),
        )
        .expect("the curve clips")
        .expect("the curve survives");
        assert!(joined.joined_distance > 0.0);
        assert_eq!(joined.polyline.last().copied(), Some([0.5, 1.0]));
    }
}
