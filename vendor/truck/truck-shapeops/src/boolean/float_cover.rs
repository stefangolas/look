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

use super::float_march::{march_intersection, MarchOutcome, MarchStop};
use super::nary::{
    face_local_patch, CellSegment, CellSegmentSource, CertifiedTraceChain, ChainCell,
    FacePairContact, FaceRef, IntersectionCover, LeafSolid, PairOutcome, RegularLeaf, TraceFailure,
    CARRIER_LINK,
};
use super::nassemble::{
    local_vertex_identity, shared_arc_identity, shared_seed_identity, LOCAL_ID_BASE,
    SHARED_ARC_BASE, SHARED_ID_BASE,
};
use crate::face_arrangement::{
    assemble_float_owned, assemble_float_owned_in, dcel_dup_id_total, lift_float_leaves, ArcDraft,
    FaceArrangementRefusal, POINT_TOL,
};
use truck_base::cgmath64::{InnerSpace, Point3, Vector4};
use truck_epistemics::{P2Grade, Policy};
use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface, ParametricSurface};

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
    /// The exact marcher stopped without resolving a dangling end.
    March,
    /// A traced arc left through a trim edge with no matching edgeâ€“face point.
    UnmatchedExit,
    /// A traced arc reached a near-tangent contact.
    Singular,
    /// The two sides of a shared edge disagree by more than `tau_in`.
    EdgeSideGap,
    /// The trace start was not on the intersection.
    OffIntersection,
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
            FloatResidualKind::March => "march",
            FloatResidualKind::UnmatchedExit => "unmatched_exit",
            FloatResidualKind::Singular => "singular",
            FloatResidualKind::EdgeSideGap => "edge_side_gap",
            FloatResidualKind::OffIntersection => "off_intersection",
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
    /// Dangling ends before chaining, by class `[a, b, c, d]`.
    pub dangling_before: [usize; 4],
    /// Dangling ends after chaining, by class `[a, b, c, d]`.
    pub dangling_after: [usize; 4],
    /// Dangling ends entering the exact march, by class `[a, b, c, d]`
    /// (the G-2 chaining baseline).
    pub dangling_before_march: [usize; 4],
    /// Dangling ends after marching and re-chaining, by class `[a, b, c, d]`.
    pub dangling_after_march: [usize; 4],
    /// Dangling ends the exact marcher was started from (class c or d).
    pub march_ends: usize,
    /// The march outcome count per [`super::float_march::MarchStop`] label.
    pub march_outcomes: BTreeMap<&'static str, usize>,
    /// The largest Newton residual over all marched points, model units.
    pub march_max_eta: f64,
    /// The longest marched model-space arc.
    pub march_max_length: f64,
    /// The total accepted march steps.
    pub march_total_steps: usize,
    /// The largest accepted march step count.
    pub march_max_steps: usize,
    /// Arcs extended by the exact marcher.
    pub march_arcs: usize,
    /// Crossed faces excluded because a dangling end remained.
    pub faces_excluded_dangling: usize,
    /// Crossed faces split into more than one bounded DCEL face.
    pub faces_split: usize,
    /// The largest remaining (c) own-trim-far distance.
    pub max_owntrimfar_distance: f64,
    /// The largest remaining (d) interior distance.
    pub max_interior_distance: f64,
    /// Edgeâ€“face points found.
    pub seeds: usize,
    /// Per-seed degree histogram (`degree -> count`).
    pub degree_hist: BTreeMap<usize, usize>,
    /// Seeds whose pair is missing from the broadphase.
    pub broadphase_misses: usize,
    /// The largest edge-side disagreement.
    pub edge_side_gap_max: f64,
    /// Seeds landing on a non-crossed face.
    pub seeds_on_non_crossed: usize,
    /// Pairs tested by the sampled loop-free test.
    pub pairs_tested: usize,
    /// Pairs that passed the loop-free test.
    pub loop_free_pass: usize,
    /// Pairs that failed it.
    pub loop_free_fail: usize,
    /// Interior seeds found.
    pub interior_seeds: usize,
    /// Closed traced arcs.
    pub closed_curves: usize,
    /// Open traced arcs.
    pub open_curves: usize,
    /// Arcs whose exit did not match a seed.
    pub unmatched_exit: usize,
    /// The largest traced residual.
    pub trace_max_eta: f64,
    /// Near-tangent traced stops.
    pub trace_singular: usize,
    /// Traced arcs.
    pub trace_arcs: usize,
    /// Crossed faces restored as whole cells (no curve reached them).
    pub faces_restored: usize,
    /// Crossed faces excluded with a typed cause.
    pub faces_excluded: usize,
    /// Covered faces that produced more than one bounded DCEL face.
    pub faces_multi_leaf: usize,
    /// Certified arcs whose endpoints were checked against the seeds.
    pub certified_arcs_checked: usize,
    /// Certified arcs whose endpoints agree with a seed within `tau_in`.
    pub certified_agreements: usize,
    /// The smallest traced leaf measure.
    pub leaf_min_area: f64,
    /// The median traced leaf measure.
    pub leaf_median_area: f64,
    /// The largest traced leaf measure.
    pub leaf_max_area: f64,
    /// Traced leaves below `tau_in^2`.
    pub leaves_below_tau_in_squared: usize,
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
        let marches = self
            .march_outcomes
            .iter()
            .map(|(label, count)| format!("{label}={count}"))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "G-2 float cover: tau_in={:.6e} faces={} converted={} conversion_failures={} \
             pairs_tried={} pairs_with_curves={} pairs_no_curve={} certified_override_pairs={} \
             curves={} ends_joined={} max_joined={:.6e} residual_ends={} residual_kinds=[{}] \
             arrangements={} arrangement_failures={} dcel_faces={} covered_faces={} failed_faces={} \
             faces_split={} faces_excluded_dangling={} dangling_before=[a={},b={},c={},d={}] \
             dangling_after=[a={},b={},c={},d={}] \
             dangling_before_march=[a={},b={},c={},d={}] \
             dangling_after_march=[a={},b={},c={},d={}] \
             march_ends={} march_outcomes=[{}] march_max_eta={:.6e} \
             march_max_length={:.6e} march_steps_total={} march_steps_max={} march_arcs={} \
             max_owntrimfar={:.6e} max_interior={:.6e} \
             seeds={} degree_hist=[{}] broadphase_misses={} edge_side_gap_max={:.6e} \
             seeds_on_non_crossed={} pairs_tested={} loop_free_pass={} loop_free_fail={} \
             interior_seeds={} closed_curves={} open_curves={} unmatched_exit={} \
             trace_max_eta={:.6e} trace_singular={} trace_arcs={} \
             faces_restored={} faces_excluded={} faces_multi_leaf={}              certified_arcs_checked={} certified_agreements={}              leaf_area=[min={:.6e},median={:.6e},max={:.6e}] leaves_below_tau_in2={}              leaves={} certified_leaves={} float_decided_leaves={}",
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
            self.faces_split,
            self.faces_excluded_dangling,
            self.dangling_before[0],
            self.dangling_before[1],
            self.dangling_before[2],
            self.dangling_before[3],
            self.dangling_after[0],
            self.dangling_after[1],
            self.dangling_after[2],
            self.dangling_after[3],
            self.dangling_before_march[0],
            self.dangling_before_march[1],
            self.dangling_before_march[2],
            self.dangling_before_march[3],
            self.dangling_after_march[0],
            self.dangling_after_march[1],
            self.dangling_after_march[2],
            self.dangling_after_march[3],
            self.march_ends,
            marches,
            self.march_max_eta,
            self.march_max_length,
            self.march_total_steps,
            self.march_max_steps,
            self.march_arcs,
            self.max_owntrimfar_distance,
            self.max_interior_distance,
            self.seeds,
            self.degree_hist
                .iter()
                .map(|(degree, count)| format!("{degree}={count}"))
                .collect::<Vec<_>>()
                .join(","),
            self.broadphase_misses,
            self.edge_side_gap_max,
            self.seeds_on_non_crossed,
            self.pairs_tested,
            self.loop_free_pass,
            self.loop_free_fail,
            self.interior_seeds,
            self.closed_curves,
            self.open_curves,
            self.unmatched_exit,
            self.trace_max_eta,
            self.trace_singular,
            self.trace_arcs,
            self.faces_restored,
            self.faces_excluded,
            self.faces_multi_leaf,
            self.certified_arcs_checked,
            self.certified_agreements,
            self.leaf_min_area,
            self.leaf_median_area,
            self.leaf_max_area,
            self.leaves_below_tau_in_squared,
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
    /// Originally whole faces that acquired support subdivisions from the
    /// overlay. Their base cells must be replaced, including on failure.
    pub replaced_faces: BTreeSet<(usize, u32)>,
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

use super::fast_surface::SharedSurface;

/// An exact truck NURBS surface for one authored face (Arc-backed, preclassified).
pub(super) struct FaceSurface {
    pub(super) surface: SharedSurface,
}

/// Builds the exact NURBS surface of one authored face: the recorded rational
/// net (degree, knots, control points, weights) when present, otherwise the
/// exact bilinear corner net of a straight-edge quad (the same corner rule the
/// carrier's face-local patch uses).
pub(super) fn face_surface(leaf: &LeafSolid, face: FaceRef) -> Result<FaceSurface, String> {
    // A pure function of the leaf (interned by its witness digest) and the
    // face: built and L1-checked once per process, not once per call site.
    type Cache =
        std::sync::Mutex<std::collections::HashMap<(u64, u32, u64), Result<SharedSurface, String>>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = (
        leaf.witness(),
        face.face(),
        face_fingerprint(leaf, face.face()),
    );
    // This thread's copy first (no lock), then the process cache.
    type Local = std::collections::HashMap<(u64, u32, u64), Result<SharedSurface, String>>;
    thread_local! {
        static LOCAL: std::cell::RefCell<Local> = std::cell::RefCell::new(Local::new());
    }
    if let Some(hit) = LOCAL.with(|local| local.borrow().get(&key).cloned()) {
        super::witness::event("perf", "face_surface_cached"); // @witness(perf.face_surface_cached)
        return hit.map(|surface| FaceSurface { surface });
    }
    if let Some(hit) = cache.lock().ok().and_then(|map| map.get(&key).cloned()) {
        super::witness::event("perf", "face_surface_cached"); // @witness(perf.face_surface_cached)
        LOCAL.with(|local| local.borrow_mut().insert(key, hit.clone()));
        return hit.map(|surface| FaceSurface { surface });
    }
    let built = face_surface_uncached(leaf, face).map(|built| built.surface);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, built.clone());
    }
    LOCAL.with(|local| local.borrow_mut().insert(key, built.clone()));
    built.map(|surface| FaceSurface { surface })
}

/// A hash of one face's loop vertex coordinates (bits) and net presence: part
/// of the memo key, so two leaves that share a witness value but not geometry
/// (hand-built fixtures) never share an entry.
fn face_fingerprint(leaf: &LeafSolid, face: u32) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |x: u64| {
        h ^= x;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    let boundary = leaf.boundary();
    if let Some(f) = boundary.faces().get(face as usize) {
        eat(u64::from(f.net().is_some()));
        for &v in f.loop_() {
            if let Some(p) = boundary.vertices().get(v) {
                for c in p {
                    eat(c.to_bits());
                }
            }
        }
    }
    h
}

fn face_surface_uncached(leaf: &LeafSolid, face: FaceRef) -> Result<FaceSurface, String> {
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
    let patch = face_local_patch(leaf, face)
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
    Ok(FaceSurface {
        surface: SharedSurface::from_nurbs(surface),
    })
}

/// Builds the NURBS surface of one recorded rational net.
pub(super) fn net_surface(net: &super::nary::RationalNet) -> Result<NurbsSurface<Vector4>, String> {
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
    let mut corners = [[0.0f64; 3]; 4];
    for (slot, index) in corners.iter_mut().zip(loop_) {
        let point = leaf
            .boundary()
            .vertices()
            .get(*index)
            .copied()
            .ok_or_else(|| "the face loop names a vertex outside the boundary".to_string())?;
        *slot = point;
    }
    Ok(quad_surface_from_corners(corners))
}

/// The exact bilinear surface through four authored corners (loop order).
pub(super) fn quad_surface_from_corners(corners: [[f64; 3]; 4]) -> NurbsSurface<Vector4> {
    let homogeneous = |point: [f64; 3]| Vector4::new(point[0], point[1], point[2], 1.0);
    let control = vec![
        vec![homogeneous(corners[0]), homogeneous(corners[3])],
        vec![homogeneous(corners[1]), homogeneous(corners[2])],
    ];
    NurbsSurface::new(BSplineSurface::new(
        (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
        control,
    ))
}

/// A polyline in one face's `(u, v)` parameter square.
type UvPolyline = Vec<[f64; 2]>;

#[cfg(test)]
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
fn surface_point<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv: [f64; 2],
) -> Option<Point3> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let point = surface.subs(uv[0], uv[1]);
    (point.x.is_finite() && point.y.is_finite() && point.z.is_finite()).then_some(point)
}

/// The model-space distance between two parameter points on one face.
#[cfg(test)]
fn model_distance<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    left: [f64; 2],
    right: [f64; 2],
) -> Option<f64> {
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
#[cfg(test)]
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

/// Whether a parameter-space point lies on the boundary of `[0,1]^2`.
fn uv_on_square_boundary(uv: [f64; 2]) -> bool {
    uv[0].abs() <= POINT_TOL
        || (1.0 - uv[0]).abs() <= POINT_TOL
        || uv[1].abs() <= POINT_TOL
        || (1.0 - uv[1]).abs() <= POINT_TOL
}

/// The parameter-space distance from a point to the boundary of `[0,1]^2`.
#[cfg(test)]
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
#[cfg(test)]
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

/// The marched override arc of one maximal certified chain, on both faces.
struct CertifiedArc {
    left: Vec<[f64; 2]>,
    right: Vec<[f64; 2]>,
    eta: f64,
}

/// Why one certified chart did not become an arc.
#[derive(Debug)]
enum CertifiedMarchError {
    /// The seed did not converge or produced no transverse tangent.
    NotConverged(String),
    /// A half of the march stopped at an end that cannot be accepted. The arc
    /// is truncated, so it is not emitted.
    Truncated { stop: &'static str, length: f64 },
}

/// An accepted march end is a domain boundary, a met arc or a closed loop. Any
/// other stop means the arc was cut before it resolved and is a residual.
fn march_stop_is_accepted(stop: MarchStop) -> bool {
    matches!(
        stop,
        MarchStop::LeftDomain
            | MarchStop::PartnerDomain
            | MarchStop::MetArc
            | MarchStop::ClosedLoop
    )
}

/// Joins the two halves of one certified-seed march. The stops are checked
/// here: a non-accepted stop on either half is a typed `Truncated` residual and
/// the arc is not emitted, never silently shortened.
fn combine_certified_halves(
    forward: &MarchOutcome,
    backward: &MarchOutcome,
) -> Result<CertifiedArc, CertifiedMarchError> {
    if forward.points.is_empty() && backward.points.is_empty() {
        return Err(CertifiedMarchError::NotConverged(format!(
            "the certified seed did not converge (forward {} eta {:.6e}, backward {} eta {:.6e})",
            forward.stop.label(),
            forward.eta,
            backward.stop.label(),
            backward.eta
        )));
    }
    for half in [forward, backward] {
        if !march_stop_is_accepted(half.stop) {
            return Err(CertifiedMarchError::Truncated {
                stop: half.stop.label(),
                length: forward.length + backward.length,
            });
        }
    }
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut eta = 0.0_f64;
    for point in backward.points.iter().rev() {
        left.push(point.uv0);
        right.push(point.uv1);
        eta = eta.max(point.residual);
    }
    let skip = if backward.points.is_empty() { 0 } else { 1 };
    for point in forward.points.iter().skip(skip) {
        left.push(point.uv0);
        right.push(point.uv1);
        eta = eta.max(point.residual);
    }
    if left.len() < 2 || right.len() < 2 {
        return Err(CertifiedMarchError::NotConverged(
            "the certified seed march produced fewer than two points".to_string(),
        ));
    }
    Ok(CertifiedArc { left, right, eta })
}

/// Marches the exact intersection from one certified chart's parameter point in
/// both directions and joins the two halves. `Err` is a typed residual (the
/// seed did not converge or the march stopped at an unaccepted end); it is
/// never repaired into geometry.
fn march_certified_seed<S: truck_geometry::prelude::ParametricSurface3D>(
    left_surface: &S,
    right_surface: &S,
    seed_left: [f64; 2],
    seed_right: [f64; 2],
    left_trim: Option<&FaceTrim>,
    right_trim: Option<&FaceTrim>,
    tau_in: f64,
) -> Result<CertifiedArc, CertifiedMarchError> {
    let inside_left = |uv: [f64; 2]| {
        left_trim
            .as_ref()
            .map_or(true, |trim| trim.contains_strict(uv))
    };
    let inside_right = |uv: [f64; 2]| {
        right_trim
            .as_ref()
            .map_or(true, |trim| trim.contains_strict(uv))
    };
    let normal_left = left_surface
        .uder(seed_left[0], seed_left[1])
        .cross(left_surface.vder(seed_left[0], seed_left[1]));
    let normal_right = right_surface
        .uder(seed_right[0], seed_right[1])
        .cross(right_surface.vder(seed_right[0], seed_right[1]));
    let tangent = normal_left.cross(normal_right);
    if !tangent.magnitude().is_finite() || tangent.magnitude() < 1.0e-12 {
        return Err(CertifiedMarchError::NotConverged(
            "the certified seed has no transverse tangent".to_string(),
        ));
    }
    let forward = march_intersection(
        left_surface,
        right_surface,
        (seed_left, seed_right),
        tangent,
        &inside_left,
        &inside_right,
        |_| false,
        tau_in,
    );
    let backward = march_intersection(
        left_surface,
        right_surface,
        (seed_left, seed_right),
        -tangent,
        &inside_left,
        &inside_right,
        |_| false,
        tau_in,
    );
    combine_certified_halves(&forward, &backward)
}

/// The model-space distance from `point` to the segment `a`â€“`b`.
fn point_to_segment_distance(point: Point3, a: Point3, b: Point3) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let abz = b.z - a.z;
    let length_squared = abx * abx + aby * aby + abz * abz;
    let t = if length_squared > 0.0 {
        (((point.x - a.x) * abx + (point.y - a.y) * aby + (point.z - a.z) * abz) / length_squared)
            .clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = point.x - (a.x + abx * t);
    let dy = point.y - (a.y + aby * t);
    let dz = point.z - (a.z + abz * t);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Whether `point` lies within `tau_in` of the marched curve (not merely of a
/// marched vertex). Coverage is measured point-to-segment in model space, so a
/// chart between two vertices of a long segment is covered.
fn arc_covers_point<S: truck_geometry::prelude::ParametricSurface3D>(
    arc: &CertifiedArc,
    surface: &S,
    point: Point3,
    tau_in: f64,
) -> bool {
    let points: Vec<Point3> = arc
        .left
        .iter()
        .map(|uv| surface.subs(uv[0], uv[1]))
        .collect();
    match points.as_slice() {
        [] => false,
        [only] => {
            let d = *only - point;
            (d.x * d.x + d.y * d.y + d.z * d.z).sqrt() <= tau_in
        }
        _ => points.windows(2).any(|pair| {
            if let [a, b] = pair {
                point_to_segment_distance(point, *a, *b) <= tau_in
            } else {
                false
            }
        }),
    }
}

/// The certified Graph-cell override arcs of one pair: each maximal chain is
/// seeded from a certified chart's parameter point and marched along the exact
/// intersection in both directions, then the two halves are joined. A chart
/// already covered by an emitted arc of its chain is not marched again; an arc
/// that stops at an unaccepted end is a `March` residual, never geometry.
fn certified_arcs<S: truck_geometry::prelude::ParametricSurface3D>(
    chain: &CertifiedTraceChain,
    left_surface: &S,
    right_surface: &S,
    left_trim: Option<&FaceTrim>,
    right_trim: Option<&FaceTrim>,
    tau_in: f64,
    residuals: &mut Vec<String>,
) -> Vec<CertifiedArc> {
    let mut out = Vec::new();
    for links in chain.maximal_chains() {
        let mut chain_arcs: Vec<CertifiedArc> = Vec::new();
        let mut truncated = false;
        let residuals_before = residuals.len();
        let mut failed: Vec<(usize, Point3, String)> = Vec::new();
        for &link in &links {
            let Some(ChainCell::Graph(cell)) = chain.cells().get(link) else {
                continue;
            };
            let chart = cell.chart_box();
            let seed_left = [
                0.5 * (chart[0][0] + chart[0][1]),
                0.5 * (chart[1][0] + chart[1][1]),
            ];
            let seed_right = [
                0.5 * (chart[2][0] + chart[2][1]),
                0.5 * (chart[3][0] + chart[3][1]),
            ];
            let centre = left_surface.subs(seed_left[0], seed_left[1]);
            if chain_arcs
                .iter()
                .any(|arc| arc_covers_point(arc, left_surface, centre, tau_in))
            {
                continue;
            }
            match march_certified_seed(
                left_surface,
                right_surface,
                seed_left,
                seed_right,
                left_trim,
                right_trim,
                tau_in,
            ) {
                Ok(arc) => chain_arcs.push(arc),
                Err(CertifiedMarchError::Truncated { stop, length }) => {
                    residuals.push(format!(
                        "certified chart {link}: the march stopped {stop} after length {length:.6e}; the arc is not emitted"
                    ));
                    truncated = true;
                }
                Err(CertifiedMarchError::NotConverged(detail)) => {
                    failed.push((link, centre, detail));
                }
            }
        }
        // A failed chart is only a witness count when an emitted arc of its
        // chain covers it. Otherwise its detail is a March residual.
        for (link, centre, detail) in failed {
            if chain_arcs
                .iter()
                .any(|arc| arc_covers_point(arc, left_surface, centre, tau_in))
            {
                super::witness::event("cover", "certified_chart_failed");
                super::witness::event_by("cover", "certified_chart_failed_charts", 1);
            // @witness(cover.certified_chart_failed)
            } else if chain_arcs.is_empty() && !truncated {
                residuals.push(format!(
                    "a maximal certified chain produced no marchable chart: chart {link} {detail}"
                ));
            } else {
                residuals.push(format!("certified chart {link}: {detail}"));
            }
        }
        if chain_arcs.is_empty() && !truncated && residuals.len() == residuals_before {
            residuals.push("a maximal certified chain produced no marchable chart".to_string());
        }
        out.extend(chain_arcs);
    }
    out
}

/// Appends the certified Graph-cell override arcs of one pair to the raw
/// per-face arc list. Joins are decided later, across all pairs on the face.
#[allow(clippy::too_many_arguments)]
fn append_certified_fallback(
    chain: &CertifiedTraceChain,
    keys: [(usize, u32); 2],
    wanted: [bool; 2],
    crossed_set: &BTreeSet<(usize, u32)>,
    next_run: &mut usize,
    raw_arcs: &mut BTreeMap<(usize, u32), Vec<RawArc>>,
    leaves: &[LeafSolid],
    surfaces: &BTreeMap<(usize, u32), SharedSurface>,
    residuals: &mut BTreeMap<(usize, u32), Vec<FloatResidual>>,
    seeds: &[super::float_trace::EdgeFaceSeed],
    pair: (FaceRef, FaceRef),
    record: &mut FloatPairRecord,
    report: &mut FloatCoverReport,
    tau_in: f64,
    fallback_ids: &mut FallbackIds,
) {
    let wanted_left = wanted[0] && crossed_set.contains(&keys[0]);
    let wanted_right = wanted[1] && crossed_set.contains(&keys[1]);
    let stash = fallback_ids.stash;
    if wanted_left || wanted_right || stash.iter().any(|&s| s) {
        if let (Some(left_surface), Some(right_surface)) =
            (surfaces.get(&keys[0]), surfaces.get(&keys[1]))
        {
            let left_trim = leaves
                .get(keys[0].0)
                .and_then(|leaf| face_trim(leaf, FaceRef::new(keys[0].0, keys[0].1)));
            let right_trim = leaves
                .get(keys[1].0)
                .and_then(|leaf| face_trim(leaf, FaceRef::new(keys[1].0, keys[1].1)));
            let mut march_residuals = Vec::new();
            let arcs = certified_arcs(
                chain,
                left_surface,
                right_surface,
                left_trim.as_ref(),
                right_trim.as_ref(),
                tau_in,
                &mut march_residuals,
            );
            for detail in &march_residuals {
                for (key, wanted_key) in [(keys[0], wanted_left), (keys[1], wanted_right)] {
                    if wanted_key {
                        residuals.entry(key).or_default().push(FloatResidual::new(
                            FloatResidualKind::March,
                            Some(pair),
                            None,
                            detail.clone(),
                        ));
                    }
                }
            }
            if arcs.is_empty() && !march_residuals.is_empty() {
                record.failure = Some(march_residuals.join("; "));
            }
            for arc in arcs {
                super::witness::margin("cover.certified_fallback_eta", arc.eta, tau_in);
                if std::env::var("LOOK_FALLBACK_TRACE").as_deref() == Ok("1") {
                    let model_of = |key: (usize, u32), uv: Option<[f64; 2]>| {
                        uv.and_then(|uv| surfaces.get(&key).and_then(|s| surface_point(s, uv)))
                            .map(|p| [p.x, p.y, p.z])
                    };
                    eprintln!(
                        "FALLBACK arc pair={:?} wanted=[{wanted_left},{wanted_right}] n={} eta={:.3e} left {:?}->{:?} right {:?}->{:?} model {:?}->{:?}",
                        keys,
                        arc.left.len(),
                        arc.eta,
                        arc.left.first(),
                        arc.left.last(),
                        arc.right.first(),
                        arc.right.last(),
                        model_of(keys[0], arc.left.first().copied()),
                        model_of(keys[0], arc.left.last().copied()),
                    );
                }
                for (index, (key, ends)) in [
                    (
                        keys[0],
                        [arc.left.first().copied(), arc.left.last().copied()],
                    ),
                    (
                        keys[1],
                        [arc.right.first().copied(), arc.right.last().copied()],
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let Some(leaf_solid) = leaves.get(key.0) else {
                        continue;
                    };
                    let partner_leaf = if index == 0 { keys[1].0 } else { keys[0].0 };
                    for end in ends.into_iter().flatten() {
                        let end_model = surfaces
                            .get(&key)
                            .and_then(|surface| surface_point(surface, end));
                        let Some(end_model) = end_model else {
                            continue;
                        };
                        if let Some(edge) = fallback_end_edge_without_seed(
                            leaf_solid,
                            key,
                            end,
                            [end_model.x, end_model.y, end_model.z],
                            partner_leaf,
                            seeds,
                            tau_in,
                        ) {
                            super::witness::event("cover", "fallback_end_without_seed");
                            super::witness::event_by("cover", "fallback_end_without_seed_edges", 1); // @witness(cover.fallback_end_without_seed)
                            residuals.entry(key).or_default().push(FloatResidual::new(
                                FloatResidualKind::UnmatchedExit,
                                Some(pair),
                                None,
                                format!(
                                    "fallback arc end on authored edge ({}, {}) of leaf {} face {} has no seed",
                                    edge.0, edge.1, key.0, key.1
                                ),
                            ));
                        }
                    }
                }
                // Shared identities for both copies: interior points by
                // (run, index); ends by seed or synthetic edge crossing.
                let run = *next_run as u64;
                let count = arc.left.len().min(arc.right.len());
                let mut ids: Vec<u64> = Vec::with_capacity(count);
                let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(count);
                for (index, uv) in arc.left.iter().take(count).enumerate() {
                    let point = left_surface.subs(uv[0], uv[1]);
                    ids.push(
                        FALLBACK_POINT_BASE
                            | ((run & 0x00ff_ffff) << 24)
                            | (index as u64 & 0x00ff_ffff),
                    );
                    canonical.push([point.x, point.y, point.z]);
                }
                for end in [0, count.saturating_sub(1)] {
                    let (Some(&left_uv), Some(&right_uv), Some(&model)) =
                        (arc.left.get(end), arc.right.get(end), canonical.get(end))
                    else {
                        continue;
                    };
                    if let Some((id, point)) = fallback_ids.end_identity(
                        leaves,
                        seeds,
                        keys,
                        [left_uv, right_uv],
                        model,
                        tau_in,
                    ) {
                        if let (Some(slot), Some(coordinate)) =
                            (ids.get_mut(end), canonical.get_mut(end))
                        {
                            *slot = id;
                            *coordinate = point;
                        }
                    }
                }
                let aligned = count == arc.left.len() && count == arc.right.len();
                super::witness::event_if("cover", "fallback_copies_misaligned", !aligned); // @witness(cover.fallback_copies_misaligned)
                let (ids, canonical) = if aligned {
                    (ids, canonical)
                } else {
                    (Vec::new(), Vec::new())
                };
                let left_arc = RawArc {
                    pair,
                    points: arc.left,
                    ids: ids.clone(),
                    canonical: canonical.clone(),
                };
                let right_arc = RawArc {
                    pair,
                    points: arc.right,
                    ids,
                    canonical,
                };
                if wanted_left {
                    record.arcs_kept += 1;
                    raw_arcs.entry(keys[0]).or_default().push(left_arc);
                } else if stash[0] {
                    fallback_ids.pending.push((keys[0], left_arc));
                }
                if wanted_right {
                    record.arcs_kept += 1;
                    raw_arcs.entry(keys[1]).or_default().push(right_arc);
                } else if stash[1] {
                    fallback_ids.pending.push((keys[1], right_arc));
                }
                *next_run = next_run.saturating_add(1);
            }
        }
    }
    if record.arcs_kept > 0 {
        record.certified_override = true;
        report.pairs_with_certified_override += 1;
    }
    super::witness::event("cover", "certified_fallback");
    super::witness::event_by("cover", "certified_fallback_arcs", record.arcs_kept as u64);
    // @witness(cover.certified_fallback)
}

/// Builds a typed R2 witness from a face's residual list.
/// The residual detail of a face the cover carried arcs on but none of
/// which splits its interior (each a single point, or on the face's own
/// border). `cover_term` reads it as a zero-measure contact.
pub(super) const NO_INTERIOR_SPLIT: &str =
    "no arc on the face splits its interior (every arc is a point or on its own border)";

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

/// One pre-arrangement raw arc on one face. It is kept as a polyline until all
/// pair arcs on the face have been collected, so ends can be chained across
/// pair boundaries (amendment 2).
#[derive(Clone, Debug)]
struct RawArc {
    pair: (FaceRef, FaceRef),
    points: UvPolyline,
    /// Shared identities and canonical coordinates, aligned with `points`
    /// (both face copies of one certified arc carry the same lists).
    ids: Vec<u64>,
    canonical: Vec<[f64; 3]>,
}

/// The first identity of the certified-fallback point sub-namespace (inside
/// the shared range, above the triple points).
const FALLBACK_POINT_BASE: u64 = 0x7000_0000_0000_0000;
/// The first identity of the synthetic edge-crossing sub-namespace: a fallback
/// arc end on an authored edge with no edge-face seed.
const FALLBACK_EDGE_BASE: u64 = 0x7800_0000_0000_0000;

/// Whether an identity is a synthetic fallback edge crossing.
fn is_fallback_edge_id(id: u64) -> bool {
    (FALLBACK_EDGE_BASE..0x8000_0000_0000_0000).contains(&id)
}

/// Identity state for certified fallback arcs. A fallback arc used to carry no
/// identities, so every point was a face-private LOCAL id: its two face copies
/// could not weld, and an end on an authored edge split that edge on one face
/// only (ladder/11: the 0.05 mm curve of leaf 12 face 85 across skin edge
/// 1024-1025, kept on face 956 and absent on face 1024, an R3 sliver).
#[derive(Default)]
struct FallbackIds {
    seed_ids: BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    /// (leaf, edge lo, edge hi, partner face) to (model point, id).
    edge_points: BTreeMap<(usize, usize, usize, (usize, u32)), Vec<([f64; 3], u64)>>,
    next_edge: u64,
    /// Per call: which side stashes instead of keeping (see the call site).
    stash: [bool; 2],
    /// Stashed arcs per face, decided after every pair is seen.
    pending: Vec<((usize, u32), RawArc)>,
}

impl FallbackIds {
    /// The identity and coordinate of one fallback arc end: a seed within
    /// the band (W1; `tau_in` before) keeps the seed identity; an end on an authored edge of either
    /// face gets the synthetic edge-crossing id shared by every fallback end at
    /// that model point; otherwise `None` (the point keeps its arc id).
    fn end_identity(
        &mut self,
        leaves: &[LeafSolid],
        seeds: &[super::float_trace::EdgeFaceSeed],
        keys: [(usize, u32); 2],
        uv: [[f64; 2]; 2],
        model: [f64; 3],
        tau_in: f64,
    ) -> Option<(u64, [f64; 3])> {
        // A fallback end is a seed's point, or another fallback end's,
        // only within the identity band (one "same point"); beyond it the
        // end keeps its own name at its own position. `LOOK_NO_W1=1`: tau_in.
        let banded = !super::incidence::reconcile_off(super::incidence::Reconcile::W1);
        let near = |a: [f64; 3], b: [f64; 3]| {
            let reach = if banded {
                super::incidence::band_between(a, b)
            } else {
                tau_in
            };
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() <= reach
        };
        for seed in seeds {
            if near(seed.model, model) {
                if let (Some(&id), Some(&point)) =
                    (self.seed_ids.get(&seed.id), self.seed_models.get(&seed.id))
                {
                    super::witness::event("cover", "fallback_end_on_seed"); // @witness(cover.fallback_end_on_seed)
                    return Some((id, point));
                }
            }
        }
        for side in 0..2 {
            let (Some(&key), Some(&end), Some(&other)) =
                (keys.get(side), uv.get(side), keys.get(1 - side))
            else {
                continue;
            };
            let Some(leaf) = leaves.get(key.0) else {
                // @allow(R2-silent-loss): a key outside the leaf list has no authored edge; the end keeps its arc id
                continue;
            };
            let Some(((a, b), gap)) = authored_edge_for(leaf, FaceRef::new(key.0, key.1), end)
            else {
                continue;
            };
            if gap > POINT_TOL {
                continue;
            }
            let slot = self
                .edge_points
                .entry((key.0, a.min(b), a.max(b), other))
                .or_default();
            if let Some(&(point, id)) = slot.iter().find(|(point, _)| near(*point, model)) {
                super::witness::event("cover", "fallback_edge_id_shared"); // @witness(cover.fallback_edge_id_shared)
                return Some((id, point));
            }
            let id = FALLBACK_EDGE_BASE | (self.next_edge & 0x07ff_ffff_ffff_ffff);
            self.next_edge += 1;
            slot.push((model, id));
            super::witness::event("cover", "fallback_edge_id_minted"); // @witness(cover.fallback_edge_id_minted)
            return Some((id, model));
        }
        None
    }
}

/// The authored trim loop(s) of one face in its own `(u, v)` coordinates:
/// outer boundary loop plus optional interior hole loops.
#[derive(Clone, Debug)]
pub(super) struct FaceTrim {
    pub(super) polygon: Vec<[f64; 2]>,
    pub(super) holes: Vec<Vec<[f64; 2]>>,
}

impl FaceTrim {
    /// Classifies `point` against this multi-loop trim: `Boundary` if within
    /// `TRIM_BOUNDARY_UV` of any outer or hole side, `Inside` if strictly inside
    /// `polygon` and strictly outside every hole, else `Outside`.
    pub(super) fn side(&self, point: [f64; 2]) -> TrimSide {
        let on_loop = |lp: &[[f64; 2]]| {
            let count = lp.len();
            (0..count).any(|index| {
                point_segment_gap_uv(point, lp[index], lp[(index + 1) % count]) <= TRIM_BOUNDARY_UV
            })
        };
        if on_loop(&self.polygon) || self.holes.iter().any(|h| on_loop(h)) {
            return TrimSide::Boundary;
        }
        if in_trim_polygon(point, &self.polygon)
            && !self.holes.iter().any(|h| in_trim_polygon(point, h))
        {
            TrimSide::Inside
        } else {
            TrimSide::Outside
        }
    }

    /// Whether `point` lies strictly inside `polygon` and outside every hole.
    pub(super) fn contains_strict(&self, point: [f64; 2]) -> bool {
        in_trim_polygon(point, &self.polygon)
            && !self.holes.iter().any(|h| in_trim_polygon(point, h))
    }

    /// Whether `point` lies inside or on the boundary of this multi-loop trim.
    pub(super) fn contains_closed(&self, point: [f64; 2]) -> bool {
        self.side(point) != TrimSide::Outside
    }
}

/// Builds the authored trim loop(s) of one face. A face with a recorded net uses
/// the net's `loop_uv` (plus `hole_uvs` when present); a netless quad uses the
/// unit square in loop order.
pub(super) fn face_trim(leaf: &LeafSolid, face: FaceRef) -> Option<FaceTrim> {
    let authored = leaf.boundary().faces().get(face.face() as usize)?;
    let polygon: Vec<[f64; 2]> = if let Some(net) = authored.net() {
        net.loop_uv().to_vec()
    } else if authored.loop_().len() == 4 {
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    } else {
        return None;
    };
    if polygon.len() < 3 {
        return None;
    }
    let holes = authored.hole_uvs().to_vec();
    Some(FaceTrim { polygon, holes })
}

/// Where a uv point lies against an authored trim: inside, on its boundary
/// (within `TRIM_BOUNDARY_UV` of a segment), or outside. The one membership
/// test: the parity test alone decides a point on a trim side by its last
/// bit (refined run ends were dropped that way), so the boundary is decided
/// first and explicitly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrimSide {
    /// Strictly inside the polygon.
    Inside,
    /// On a polygon side, within `TRIM_BOUNDARY_UV`.
    Boundary,
    /// Outside the polygon.
    Outside,
}

/// The boundary band of [`trim_side`] in parameter units (the band the
/// existing border tests use).
pub(super) const TRIM_BOUNDARY_UV: f64 = 1.0e-9;

/// Classifies `point` against `polygon` (see [`TrimSide`]).
pub(super) fn trim_side(point: [f64; 2], polygon: &[[f64; 2]]) -> TrimSide {
    let count = polygon.len();
    if (0..count).any(|index| {
        point_segment_gap_uv(point, polygon[index], polygon[(index + 1) % count])
            <= TRIM_BOUNDARY_UV
    }) {
        TrimSide::Boundary
    } else if in_trim_polygon(point, polygon) {
        TrimSide::Inside
    } else {
        TrimSide::Outside
    }
}

/// Whether a uv point is inside the authored trim polygon.
pub(super) fn in_trim_polygon(point: [f64; 2], polygon: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let count = polygon.len();
    for index in 0..count {
        let current = polygon[index];
        let next = polygon[(index + 1) % count];
        if (current[1] > point[1]) != (next[1] > point[1]) {
            let intersection = current[0]
                + (point[1] - current[1]) * (next[0] - current[0]) / (next[1] - current[1]);
            if point[0] < intersection {
                inside = !inside;
            }
        }
    }
    inside
}

/// One per-face arc polyline with its cross-operand canonical identities.
#[derive(Clone, Debug, Default)]
pub(super) struct FaceArc {
    pub(super) points: Vec<[f64; 2]>,
    pub(super) ids: Vec<u64>,
    pub(super) canonical: Vec<[f64; 3]>,
    /// The other leaf of the arc's producing pair (TRACE-1), when known.
    pub(super) partner: Option<usize>,
    /// The trace arc ordinal and the face on the arc's other side, for a
    /// traced arc (the triple-point weld pairs the two copies of one arc).
    pub(super) origin: Option<(usize, (usize, u32))>,
    /// Other leaves this arc also stands for, per 1-cell (keyed by its sorted
    /// end identities): coincident copies of the same curve against those
    /// leaves were merged into it (drop_coincident_runs). Crossing such a
    /// 1-cell crosses every one of those leaves.
    pub(super) also: Vec<((u64, u64), usize)>,
}

fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn bits3(point: [f64; 3]) -> [u64; 3] {
    [point[0].to_bits(), point[1].to_bits(), point[2].to_bits()]
}

fn find_dcel_vertex(vertices: &[[f64; 2]], uv: [f64; 2]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, candidate) in vertices.iter().enumerate() {
        let dx = candidate[0] - uv[0];
        let dy = candidate[1] - uv[1];
        let distance = dx * dx + dy * dy;
        super::witness::margin("cover.find_dcel_vertex", distance.sqrt(), POINT_TOL); // @witness(cover.find_dcel_vertex)
        if distance <= POINT_TOL * POINT_TOL {
            match best {
                Some((_, best_distance)) if best_distance <= distance => {}
                _ => best = Some((index, distance)),
            }
        }
    }
    best.map(|(index, _)| index)
}

/// The DCEL vertices ordered by u (then index), for windowed lookups that
/// return exactly what [`find_dcel_vertex`]'s linear scan returns.
struct DcelVertexIndex {
    order: Vec<usize>,
}

impl DcelVertexIndex {
    fn new(vertices: &[[f64; 2]]) -> Self {
        let mut order: Vec<usize> = (0..vertices.len()).collect();
        order.sort_by(|&left, &right| {
            vertices[left][0]
                .total_cmp(&vertices[right][0])
                .then(left.cmp(&right))
        });
        Self { order }
    }

    /// The nearest vertex within POINT_TOL (ties to the lowest index), with
    /// the same witness margins: vertices outside the u window (more than
    /// twenty POINT_TOL away) are counted in the far bin.
    fn find(
        &self,
        vertices: &[[f64; 2]],
        uv: [f64; 2],
        margins: &mut super::witness::MarginRecord,
    ) -> Option<usize> {
        let window = 20.0 * POINT_TOL;
        let start = self
            .order
            .partition_point(|&index| vertices[index][0] < uv[0] - window);
        let end = self
            .order
            .partition_point(|&index| vertices[index][0] <= uv[0] + window);
        margins.record_far((self.order.len() - (end - start)) as u64);
        let mut best: Option<(usize, f64)> = None;
        for &index in &self.order[start..end] {
            let candidate = vertices[index];
            let dx = candidate[0] - uv[0];
            let dy = candidate[1] - uv[1];
            let distance = dx * dx + dy * dy;
            margins.record(distance.sqrt(), POINT_TOL); // @witness(cover.find_dcel_vertex)
            if distance <= POINT_TOL * POINT_TOL {
                match best {
                    Some((best_index, best_distance))
                        if best_distance < distance
                            || (best_distance == distance && best_index < index) => {}
                    _ => best = Some((index, distance)),
                }
            }
        }
        best.map(|(index, _)| index)
    }
}

/// The G-3C conformity counters of one float-cover run.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SeedConformity {
    corners: usize,
    corner_eta_max: f64,
    snapped: usize,
    duv_max: f64,
    non_axis: usize,
    snap_refused: usize,
    slits_dropped: usize,
    rebuild_rejected: usize,
    pub(super) residual_checked: usize,
    pub(super) residual_unverified: usize,
    pub(super) unverified_endpoints: usize,
    pub(super) residual_differing: usize,
    pub(super) residual_owned_better: usize,
    pub(super) residual_arc_better: usize,
    pub(super) residual_equal: usize,
}

impl SeedConformity {
    fn merge(&mut self, other: &Self) {
        self.corners += other.corners;
        self.corner_eta_max = self.corner_eta_max.max(other.corner_eta_max);
        self.snapped += other.snapped;
        self.duv_max = self.duv_max.max(other.duv_max);
        self.non_axis += other.non_axis;
        self.snap_refused += other.snap_refused;
        self.slits_dropped += other.slits_dropped;
        self.rebuild_rejected += other.rebuild_rejected;
        self.residual_checked += other.residual_checked;
        self.residual_unverified += other.residual_unverified;
        self.unverified_endpoints += other.unverified_endpoints;
        self.residual_differing += other.residual_differing;
        self.residual_owned_better += other.residual_owned_better;
        self.residual_arc_better += other.residual_arc_better;
        self.residual_equal += other.residual_equal;
    }
}

/// The largest chart-side travel a side snap may correct. The measured
/// off-side endpoints are below 1.8e-13; this bound only refuses a gross jump,
/// it never decides identity.
const SIDE_SNAP_TOL: f64 = 1.0e-9; // H-3: chart-side placement slack, far below any edge length

/// Whether joining the identity groups of `root_a` and `root_b` keeps every
/// identity at one place per face: a merged identity is one vertex, so on a
/// face both groups touch, their parameter positions must agree. Refusing a
/// join that would put one identity at two places on one face stops a chain
/// of individually-close merges from collapsing a feature (a sliver face
/// narrower than tau_in) in identity while the face's arrangement still
/// carries it.
fn seed_groups_agree(
    parent: &mut [usize],
    seeds: &[super::float_trace::EdgeFaceSeed],
    root_a: usize,
    root_b: usize,
) -> bool {
    let mut positions_a: Vec<((usize, u32), [f64; 2])> = Vec::new();
    let mut positions_b: Vec<((usize, u32), [f64; 2])> = Vec::new();
    let mut partner_a_b: Vec<(usize, (usize, u32), [f64; 3])> = Vec::new();
    for index in 0..seeds.len() {
        let root = find_seed_root(parent, index);
        let target = if root == root_a {
            &mut positions_a
        } else if root == root_b {
            &mut positions_b
        } else {
            continue;
        };
        target.extend(seeds[index].uv_incident.iter().copied());
        if !crate::boolean::diag::on("LOOK_NO_PARTNER_AGREE") {
            for (face, _) in &seeds[index].uv_incident {
                partner_a_b.push((root, *face, seeds[index].model));
            }
        }
        // The crossed (partner) face too: a class realized there at two
        // places is the K2 violation (proposition Â§9 R1: a merge must be
        // realizable at one place on every face the class appears on).
        if !crate::boolean::diag::on("LOOK_NO_PARTNER_AGREE") {
            let seed = &seeds[index];
            partner_a_b.push((root, (seed.id.other_leaf, seed.id.other_face), seed.model));
        }
    }
    // Realization bound on the crossed face (proposition Â§9 R1, graded
    // policy): the two groups' members on a shared crossed face are points of
    // that face; joining them is accepted only if they lie within
    // PARTNER_REALIZATION_BOUND of each other (Snapped). Measured: corner_fl
    // m009's wrong merges are >= 15 um apart, drivetrain m001's required
    // near-touch is 1.3 um. A chosen bound, not a derived one.
    for (root_x, face_x, model_x) in &partner_a_b {
        for (root_y, face_y, model_y) in &partner_a_b {
            if root_x == root_y || face_x != face_y || *root_x != root_a {
                continue;
            }
            let gap = ((model_x[0] - model_y[0]).powi(2)
                + (model_x[1] - model_y[1]).powi(2)
                + (model_x[2] - model_y[2]).powi(2))
            .sqrt();
            if gap > PARTNER_REALIZATION_BOUND {
                if crate::boolean::diag::on("LOOK_AGREE_TRACE") {
                    eprintln!(
                        "BOUND refused a={:?} b={:?} face={face_x:?} gap={gap:e}",
                        seeds[root_a].id, seeds[root_b].id
                    );
                }
                return false;
            }
        }
    }
    let agree = positions_a.iter().all(|(face_a, uv_a)| {
        positions_b.iter().all(|(face_b, uv_b)| {
            face_a != face_b
                || ((uv_a[0] - uv_b[0]).abs() <= 1.0e-6 && (uv_a[1] - uv_b[1]).abs() <= 1.0e-6)
        })
    });
    if !agree && crate::boolean::diag::on("LOOK_AGREE_TRACE") {
        // Model distance between the two groups' members on the face where
        // they disagree, and whether the incident-only rule refused too.
        let incident_only = |positions: &[((usize, u32), [f64; 2])]| positions.to_vec();
        let _ = incident_only;
        let mut worst = 0.0f64;
        for (ia, a) in seeds.iter().enumerate() {
            if find_seed_root(parent, ia) != root_a {
                continue;
            }
            for (ib, b) in seeds.iter().enumerate() {
                if find_seed_root(parent, ib) != root_b {
                    continue;
                }
                let d = ((a.model[0] - b.model[0]).powi(2)
                    + (a.model[1] - b.model[1]).powi(2)
                    + (a.model[2] - b.model[2]).powi(2))
                .sqrt();
                worst = worst.max(d);
            }
        }
        let mut incident_disagree = false;
        for (ia, a) in seeds.iter().enumerate() {
            if find_seed_root(parent, ia) != root_a {
                continue;
            }
            for (ib, b) in seeds.iter().enumerate() {
                if find_seed_root(parent, ib) != root_b {
                    continue;
                }
                for (fa, ua) in &a.uv_incident {
                    for (fb, ub) in &b.uv_incident {
                        if fa == fb
                            && ((ua[0] - ub[0]).abs() > 1.0e-6 || (ua[1] - ub[1]).abs() > 1.0e-6)
                        {
                            incident_disagree = true;
                        }
                    }
                }
            }
        }
        eprintln!(
            "AGREE refused a={:?} b={:?} model_gap_max={worst:e} incident_rule_also={incident_disagree}",
            seeds[root_a].id, seeds[root_b].id
        );
    }
    agree
}

/// The largest model distance (mm) between two realizations of one snapped
/// class on a shared crossed face (proposition Â§9 R1). A graded policy bound
/// (Snapped), chosen between the measured required merge (1.3e-3 mm,
/// drivetrain m001) and the measured wrong ones (>= 1.5e-2 mm, corner_fl m009).
const PARTNER_REALIZATION_BOUND: f64 = 1.0e-2;

// "Same point" across leaves is the identity band
// (`incidence::same_point`), scale-relative like the table's, so the
// cover and the table answer the question with one measure.
// `LOOK_NO_W2=1` restores the absolute 1e-6.
use super::incidence::{same_point, same_point_cell};

fn find_seed_root(parent: &mut [usize], mut index: usize) -> usize {
    while parent.get(index).copied().unwrap_or(index) != index {
        let grand = parent.get(parent[index]).copied().unwrap_or(index);
        if let Some(slot) = parent.get_mut(index) {
            *slot = grand;
        }
        index = grand;
    }
    index
}

/// Unifies edgeâ€“edge corners (S2) and assigns one shared identity per point of
/// `Z` on the 1-skeleton.
///
/// Two seeds are an edgeâ€“edge corner only when their leaves differ and their
/// other faces are mutually incident to the partner seed's edge. Identity is a
/// product-space incidence test plus the recorded `tau_in` snap, never a
/// model-space proximity merge. The representative is the smaller `SeedId::key`.
#[allow(clippy::type_complexity)]
fn seed_identities(
    seeds: &[super::float_trace::EdgeFaceSeed],
    tau_in: f64,
    stats: &mut SeedConformity,
) -> (
    BTreeMap<super::float_trace::SeedId, u64>,
    BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    BTreeMap<super::float_trace::SeedId, usize>,
    BTreeMap<usize, Vec<usize>>,
) {
    seed_identities_with(seeds, tau_in, stats, None, &[])
}

/// The model gap (mm) of a seed's point from a straight authored edge
/// `(leaf, lo, hi)`: the distance to the segment between its two vertices.
/// `None` when the edge is not a `Line` carrier on some face of its leaf
/// (a curved edge is not its chord, so no test is made).
/// An authored edge's exact side: the surface of the lowest-index face of
/// its leaf that carries it, its encloser, and the uv of the edge's `lo` and
/// `hi` vertices on that face.
struct EdgeSide {
    surface: SharedSurface,
    encloser: super::enclosure::FaceEncloser,
    lo_uv: [f64; 2],
    hi_uv: [f64; 2],
}

fn edge_side(leaves: &[LeafSolid], edge: (usize, usize, usize)) -> Option<EdgeSide> {
    let (leaf_index, lo, hi) = edge;
    let leaf = leaves.get(leaf_index)?;
    for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
        let loop_ = face.loop_();
        let n = loop_.len();
        for i in 0..n {
            let (x, y) = (loop_[i], loop_[(i + 1) % n]);
            if !((x == lo && y == hi) || (x == hi && y == lo)) {
                continue;
            }
            let reference = FaceRef::new(leaf_index, face_index as u32);
            let uvs = authored_loop_uv(leaf, reference)?;
            let surface = face_surface(leaf, reference).ok()?.surface;
            let encloser = super::enclosure::FaceEncloser::new(surface.nurbs())?;
            let (lo_uv, hi_uv) = if x == lo {
                (*uvs.get(i)?, *uvs.get((i + 1) % n)?)
            } else {
                (*uvs.get((i + 1) % n)?, *uvs.get(i)?)
            };
            return Some(EdgeSide {
                surface,
                encloser,
                lo_uv,
                hi_uv,
            });
        }
    }
    None
}

/// Whether two seeds on different edges are one point by the edges
/// themselves: the certified edge-edge predicate finds a transverse
/// crossing X of the two exact edges near the seeds, and both seeds lie
/// within `band` of X. Two independently solved roots of one crossing agree
/// only to the solver's accuracy, far coarser than exact coincidence; the
/// crossing of the exact edges is the reason that identifies them. Nearly
/// parallel (or overlapping) edges give no crossing reason: `false`.
fn seeds_at_one_edge_crossing(
    sides: &mut BTreeMap<(usize, usize, usize), Option<EdgeSide>>,
    leaves: &[LeafSolid],
    edges: [(usize, usize, usize); 2],
    seeds: [[f64; 3]; 2],
    band: f64,
) -> bool {
    use super::enclosure::{curves_meet, Decision, SideCurve};
    for edge in edges {
        sides.entry(edge).or_insert_with(|| edge_side(leaves, edge));
    }
    let (Some(Some(a)), Some(Some(b))) = (sides.get(&edges[0]), sides.get(&edges[1])) else {
        return false;
    };
    let mid = [
        0.5 * (seeds[0][0] + seeds[1][0]),
        0.5 * (seeds[0][1] + seeds[1][1]),
        0.5 * (seeds[0][2] + seeds[1][2]),
    ];
    // a window of each edge around the parameter nearest the seeds
    let window = |side: &EdgeSide| -> ([f64; 2], [f64; 2], [f64; 3]) {
        let uv = |t: f64| {
            [
                side.lo_uv[0] + t * (side.hi_uv[0] - side.lo_uv[0]),
                side.lo_uv[1] + t * (side.hi_uv[1] - side.lo_uv[1]),
            ]
        };
        let eval = |t: f64| {
            let q = uv(t);
            let p = side.surface.subs(q[0], q[1]);
            [p.x, p.y, p.z]
        };
        const SCAN: usize = 256;
        let best = (0..=SCAN)
            .map(|k| k as f64 / SCAN as f64)
            .min_by(|x, y| dist3(eval(*x), mid).total_cmp(&dist3(eval(*y), mid)))
            .unwrap_or(0.5);
        let (t0, t1) = (
            (best - 2.0 / SCAN as f64).max(0.0),
            (best + 2.0 / SCAN as f64).min(1.0),
        );
        let (p0, p1) = (eval(t0), eval(t1));
        (
            uv(t0),
            uv(t1),
            [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]],
        )
    };
    let (a0, a1, da) = window(a);
    let (b0, b1, db) = window(b);
    let cross = [
        da[1] * db[2] - da[2] * db[1],
        da[2] * db[0] - da[0] * db[2],
        da[0] * db[1] - da[1] * db[0],
    ];
    let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let (la, lb) = (norm(da), norm(db));
    if !(la > 0.0 && lb > 0.0) || norm(cross) < 1.0e-3 * la * lb {
        super::witness::event("cover", "seed_edges_parallel_no_crossing"); // @witness(cover.seed_edges_parallel_no_crossing)
        return false;
    }
    let side_a = SideCurve {
        encloser: &a.encloser,
        surface: a.surface.nurbs(),
        a: a0,
        b: a1,
    };
    let side_b = SideCurve {
        encloser: &b.encloser,
        surface: b.surface.nurbs(),
        a: b0,
        b: b1,
    };
    let exact = super::incidence::exact_at(&seeds);
    let (decision, at) = curves_meet(&side_a, &side_b, exact);
    match decision {
        Decision::On { .. } => {
            let near = dist3(seeds[0], at) <= band && dist3(seeds[1], at) <= band;
            super::witness::event_if("cover", "seed_edge_crossing_certified", near); // @witness(cover.seed_edge_crossing_certified)
            near
        }
        Decision::Off { .. } => {
            super::witness::event("cover", "seed_edges_certified_apart"); // @witness(cover.seed_edges_certified_apart)
            false
        }
        Decision::Unresolved { .. } => {
            super::witness::event("cover", "seed_edge_crossing_unresolved"); // @witness(cover.seed_edge_crossing_unresolved)
            false
        }
    }
}

/// The authored edge two faces of one leaf share, as `(leaf, lo, hi)`.
fn shared_face_edge(
    leaves: &[LeafSolid],
    a: (usize, u32),
    b: (usize, u32),
) -> Option<(usize, usize, usize)> {
    if a.0 != b.0 || a.1 == b.1 {
        return None;
    }
    let faces = leaves.get(a.0)?.boundary().faces();
    let edges = |face: u32| -> Option<Vec<(usize, usize)>> {
        let loop_ = faces.get(face as usize)?.loop_();
        let n = loop_.len();
        Some(
            (0..n)
                .map(|i| {
                    let (x, y) = (loop_[i], loop_[(i + 1) % n]);
                    (x.min(y), x.max(y))
                })
                .collect(),
        )
    };
    let (ea, eb) = (edges(a.1)?, edges(b.1)?);
    ea.into_iter()
        .find(|e| eb.contains(e))
        .map(|(lo, hi)| (a.0, lo, hi))
}

fn seed_gap_to_edge(
    leaves: &[LeafSolid],
    seed: &super::float_trace::EdgeFaceSeed,
    edge: (usize, usize, usize),
) -> Option<f64> {
    let leaf = leaves.get(edge.0)?;
    // Straight by carrier (Line) or by geometry: a degree-1 loft's edges
    // carry Spline and are straight (the plane overlay's side test). By
    // carrier alone, flat loft prisms 1e-3 apart (gridcaps d = -1e-3) had
    // their cap/side crossings corner-snapped across the gap within tau_in
    // and built wrong volumes. LOOK_CARRIER_STRAIGHT_ONLY=1 = carrier only.
    let geometric = !crate::boolean::diag::on("LOOK_CARRIER_STRAIGHT_ONLY");
    let straight = leaf
        .boundary()
        .faces()
        .iter()
        .enumerate()
        .any(|(face_index, face)| {
            let loop_ = face.loop_();
            let count = loop_.len();
            (0..count).any(|i| {
                let (x, y) = (loop_[i], loop_[(i + 1) % count]);
                ((x == edge.1 && y == edge.2) || (x == edge.2 && y == edge.1))
                    && (matches!(
                        face.carriers().get(i),
                        Some(super::nary::CarrierClass::Line)
                    ) || (geometric
                        && super::plane_overlay::side_is_straight(
                            leaves,
                            (edge.0, face_index as u32),
                            face,
                            edge.1,
                            edge.2,
                        ) == Some(true)))
            })
        });
    if !straight {
        return None;
    }
    let vertices = leaf.boundary().vertices();
    let (p, q) = (*vertices.get(edge.1)?, *vertices.get(edge.2)?);
    let m = seed.model;
    let e = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
    let e2 = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
    if !(e2 > 0.0) {
        return None;
    }
    let t =
        (((m[0] - p[0]) * e[0] + (m[1] - p[1]) * e[1] + (m[2] - p[2]) * e[2]) / e2).clamp(0.0, 1.0);
    let foot = [p[0] + t * e[0], p[1] + t * e[1], p[2] + t * e[2]];
    Some(((m[0] - foot[0]).powi(2) + (m[1] - foot[1]).powi(2) + (m[2] - foot[2]).powi(2)).sqrt())
}

/// Whether a face's authored polygon is exactly planar: every vertex
/// exactly on the plane of the largest triangle from its first vertex
/// (theory doc Â§2, truck_certified::formal::implicit).
fn exactly_planar_face(leaves: &[LeafSolid], face: (usize, u32)) -> bool {
    use truck_certified::formal::implicit::{ImplicitPoint, Plane};
    let Some(leaf) = leaves.get(face.0) else {
        return false;
    };
    let vertices = leaf.boundary().vertices();
    let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
        return false;
    };
    let points: Vec<[f64; 3]> = authored
        .loop_()
        .iter()
        .filter_map(|&v| vertices.get(v).copied())
        .collect();
    if points.len() < 3 {
        return false;
    }
    let a = points[0];
    let mut best = (0usize, 0usize, 0.0f64);
    for i in 1..points.len() {
        for j in i + 1..points.len() {
            let u = [
                points[i][0] - a[0],
                points[i][1] - a[1],
                points[i][2] - a[2],
            ];
            let w = [
                points[j][0] - a[0],
                points[j][1] - a[1],
                points[j][2] - a[2],
            ];
            let c = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            let area = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
            if area > best.2 {
                best = (i, j, area);
            }
        }
    }
    if best.2 == 0.0 {
        return false;
    }
    let plane = Plane::through(a, points[best.0], points[best.1]);
    let flat = points.iter().all(|&p| {
        plane.side(&ImplicitPoint::Explicit(p))
            == truck_certified::formal::exact::CertifiedSign::Zero
    });
    flat && {
        let (u, w) = (
            [
                points[best.0][0] - a[0],
                points[best.0][1] - a[1],
                points[best.0][2] - a[2],
            ],
            [
                points[best.1][0] - a[0],
                points[best.1][1] - a[1],
                points[best.1][2] - a[2],
            ],
        );
        let c = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        let len = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        let n = [c[0] / len, c[1] / len, c[2] / len];
        super::support_audit::net_on_plane(leaves, face, n, n[0] * a[0] + n[1] * a[1] + n[2] * a[2])
    }
}

/// Invariant K6 (proposition Â§9 R3, R8): every authored edge shared by two
/// faces is split at the same set of point ids on both faces. Census only;
/// decides nothing. Returns (edges checked, edges whose two faces disagree).
/// An id splits an edge on a face when an arc point carrying it lies on the
/// edge's chart segment (within 1e-9 uv), strictly between its corners.
fn subdivision_census(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> (usize, usize) {
    let mut cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // (leaf, lo, hi) -> face -> split ids
    let mut splits: BTreeMap<(usize, usize, usize), BTreeMap<(usize, u32), BTreeSet<u64>>> =
        BTreeMap::new();
    let mut faces: BTreeSet<(usize, u32)> = out.keys().copied().collect();
    // Include each face's neighbours across its authored edges (a face with
    // no arcs still carries the edge, unsplit).
    for &(leaf_index, face) in out.keys() {
        let Some(leaf) = leaves.get(leaf_index) else {
            continue;
        };
        let Some(authored) = leaf.boundary().faces().get(face as usize) else {
            continue;
        };
        let loop_ = authored.loop_();
        for (other_index, other) in leaf.boundary().faces().iter().enumerate() {
            let other_loop = other.loop_();
            let n = other_loop.len();
            let shares = (0..n).any(|i| {
                let (a, b) = (other_loop[i], other_loop[(i + 1) % n]);
                let m = loop_.len();
                (0..m).any(|j| {
                    let (c, d) = (loop_[j], loop_[(j + 1) % m]);
                    (a == c && b == d) || (a == d && b == c)
                })
            });
            if shares {
                faces.insert((leaf_index, other_index as u32));
            }
        }
    }
    for &key in &faces {
        let Some(leaf) = leaves.get(key.0) else {
            continue;
        };
        let Some(authored) = leaf.boundary().faces().get(key.1 as usize) else {
            continue;
        };
        let loop_ = authored.loop_().to_vec();
        let n = loop_.len();
        for i in 0..n {
            let (a, b) = (loop_[i], loop_[(i + 1) % n]);
            let (lo, hi) = (a.min(b), a.max(b));
            let entry = splits
                .entry((key.0, lo, hi))
                .or_default()
                .entry(key)
                .or_default();
            let Some((c_lo, c_hi)) = chart_edge_corners(leaves, key, lo, hi, &mut cache) else {
                continue;
            };
            let Some(arcs) = out.get(&key) else {
                continue;
            };
            let d = [c_hi[0] - c_lo[0], c_hi[1] - c_lo[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if !(len2 > 0.0) {
                continue;
            }
            for arc in arcs {
                for (id, uv) in arc.ids.iter().zip(arc.points.iter()) {
                    let t = ((uv[0] - c_lo[0]) * d[0] + (uv[1] - c_lo[1]) * d[1]) / len2;
                    if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                        continue;
                    }
                    let foot = [c_lo[0] + t * d[0], c_lo[1] + t * d[1]];
                    if (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9 {
                        entry.insert(*id);
                    }
                }
            }
        }
    }
    let (mut checked, mut disagree) = (0usize, 0usize);
    for (edge, per_face) in &splits {
        if per_face.len() != 2 {
            continue;
        }
        checked += 1;
        let mut sets = per_face.iter();
        let (Some((fa, a)), Some((fb, b))) = (sets.next(), sets.next()) else {
            continue;
        };
        if a != b {
            disagree += 1;
            if examples {
                let only = |x: &BTreeSet<u64>, y: &BTreeSet<u64>| {
                    x.difference(y)
                        .map(|id| format!("{id:#x}"))
                        .collect::<Vec<_>>()
                };
                eprintln!(
                    "INVARIANT_K6 edge={edge:?} {fa:?}_only={:?} {fb:?}_only={:?}",
                    only(a, b),
                    only(b, a)
                );
            }
        }
    }
    (checked, disagree)
}

/// Invariant K6, cross-leaf supports (proposition Â§10.5 step 1; census only,
/// decides nothing). Every arc on a face that runs along an authored edge E
/// of its partner leaf (an edge chord or an imprint chord) must carry the
/// same split points as E carries on the partner's own faces within the
/// arc's span. Returns (arcs checked, arcs whose split sets differ).
fn cross_leaf_subdivision_census(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> (usize, usize) {
    let (checked, missing) = cross_leaf_missing_splits(leaves, out, examples);
    (checked, missing.len())
}

/// One arc's missing cross-leaf split points: (host face, arc index, ids
/// with their model points) -- see [`cross_leaf_subdivision_census`].
type MissingSplits = Vec<((usize, u32), usize, Vec<(u64, [f64; 3])>)>;

/// The K6X scan, collecting what each arc is missing.
fn cross_leaf_missing_splits(
    leaves: &[LeafSolid],
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    examples: bool,
) -> (usize, MissingSplits) {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let dist = |a: P, b: P| dot(sub(a, b), sub(a, b)).sqrt();
    let mut cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // Split points of every authored edge on its own leaf's faces.
    let mut edge_points: BTreeMap<(usize, usize, usize), BTreeMap<u64, P>> = BTreeMap::new();
    for (&key, arcs) in out.iter() {
        let Some(face) = leaves
            .get(key.0)
            .and_then(|leaf| leaf.boundary().faces().get(key.1 as usize))
        else {
            continue;
        };
        let loop_ = face.loop_().to_vec();
        let n = loop_.len();
        for i in 0..n {
            let (a, b) = (loop_[i], loop_[(i + 1) % n]);
            let (lo, hi) = (a.min(b), a.max(b));
            let Some((c0, c1)) = chart_edge_corners(leaves, key, lo, hi, &mut cache) else {
                continue;
            };
            let d = [c1[0] - c0[0], c1[1] - c0[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            if !(len2 > 0.0) {
                continue;
            }
            for arc in arcs {
                for ((id, uv), model) in arc
                    .ids
                    .iter()
                    .zip(arc.points.iter())
                    .zip(arc.canonical.iter())
                {
                    let t = ((uv[0] - c0[0]) * d[0] + (uv[1] - c0[1]) * d[1]) / len2;
                    if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                        continue;
                    }
                    let foot = [c0[0] + t * d[0], c0[1] + t * d[1]];
                    if (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9 {
                        edge_points
                            .entry((key.0, lo, hi))
                            .or_default()
                            .insert(*id, *model);
                    }
                }
            }
        }
    }
    let mut checked = 0usize;
    let mut found: MissingSplits = Vec::new();
    for (&host, arcs) in out.iter() {
        for (arc_index, arc) in arcs.iter().enumerate() {
            let Some(partner) = arc.partner else {
                continue;
            };
            if partner == host.0 || arc.canonical.len() < 2 || arc.ids.len() != arc.canonical.len()
            {
                continue;
            }
            let (p0, p1) = (arc.canonical[0], arc.canonical[arc.canonical.len() - 1]);
            let chord = sub(p1, p0);
            let chord2 = dot(chord, chord);
            if !(chord2 > 0.0) {
                continue;
            }
            let Some(leaf) = leaves.get(partner) else {
                continue;
            };
            let vertices = leaf.boundary().vertices();
            // The partner edge every point of the arc lies on.
            let mut along: Option<(usize, usize)> = None;
            'faces: for face in leaf.boundary().faces() {
                let loop_ = face.loop_();
                let n = loop_.len();
                for i in 0..n {
                    let (a, b) = (loop_[i], loop_[(i + 1) % n]);
                    let (Some(&va), Some(&vb)) = (vertices.get(a), vertices.get(b)) else {
                        continue;
                    };
                    let e = sub(vb, va);
                    let e2 = dot(e, e);
                    if !(e2 > 0.0) {
                        continue;
                    }
                    let on = |x: &P| {
                        let t = dot(sub(*x, va), e) / e2;
                        (-1.0e-9..=1.0 + 1.0e-9).contains(&t)
                            && dist(*x, [va[0] + t * e[0], va[1] + t * e[1], va[2] + t * e[2]])
                                <= 1.0e-6
                    };
                    if arc.canonical.iter().all(on) {
                        along = Some((a.min(b), a.max(b)));
                        break 'faces;
                    }
                }
            }
            let Some((lo, hi)) = along else {
                continue;
            };
            checked += 1;
            let expected: BTreeMap<u64, P> = edge_points
                .get(&(partner, lo, hi))
                .map(|points| {
                    points
                        .iter()
                        .filter(|(_, model)| {
                            let s = dot(sub(**model, p0), chord) / chord2;
                            s > 1.0e-9 && s < 1.0 - 1.0e-9
                        })
                        .map(|(id, model)| (*id, *model))
                        .collect()
                })
                .unwrap_or_default();
            let carried: BTreeSet<u64> = arc.ids[1..arc.ids.len() - 1].iter().copied().collect();
            let missing: Vec<(u64, P)> = expected
                .into_iter()
                .filter(|(id, _)| !carried.contains(id) && !arc.ids.contains(id))
                .collect();
            if !missing.is_empty() {
                if examples {
                    eprintln!(
                        "INVARIANT_K6X host={host:?} origin={:?} along=({partner}, {lo}, {hi}) missing={:?}",
                        arc.origin,
                        missing.iter().map(|(id, _)| format!("{id:#x}")).collect::<Vec<_>>()
                    );
                }
                found.push((host, arc_index, missing));
            }
        }
    }
    (checked, found)
}

/// The end seeds of each traced arc that the trace proved distinct: an
/// open arc from one seed to another, farther apart than rounding. The
/// identity table must not merge them (slice 2, cannot-link).
pub(super) fn distinct_arc_ends(
    seeds: &[super::float_trace::EdgeFaceSeed],
    arcs: &[super::float_trace::TraceArc],
) -> Vec<(super::float_trace::SeedId, super::float_trace::SeedId)> {
    let model: BTreeMap<super::float_trace::SeedId, [f64; 3]> =
        seeds.iter().map(|seed| (seed.id, seed.model)).collect();
    let mut out = Vec::new();
    for arc in arcs {
        let (Some(start), Some(end)) = (arc.start, arc.end) else {
            continue;
        };
        if arc.closed || start == end {
            continue;
        }
        let (Some(a), Some(b)) = (model.get(&start), model.get(&end)) else {
            continue;
        };
        let gap = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        if gap > same_point(&[*a, *b]) {
            out.push((start, end));
        }
    }
    out
}

/// The rule that nominated a seed merge (identity table slice 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum UnionRule {
    Corner,
    SameEdgeOrVertex,
    Round,
}

#[allow(clippy::type_complexity)]
pub(super) fn seed_identities_with(
    seeds: &[super::float_trace::EdgeFaceSeed],
    tau_in: f64,
    stats: &mut SeedConformity,
    leaves: Option<&[LeafSolid]>,
    distinct: &[(super::float_trace::SeedId, super::float_trace::SeedId)],
) -> (
    BTreeMap<super::float_trace::SeedId, u64>,
    BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    BTreeMap<super::float_trace::SeedId, usize>,
    BTreeMap<usize, Vec<usize>>,
) {
    super::witness::event("ran", "seed_identities_with"); // @witness(ran.seed_identities_with)
    let corner_trace = crate::boolean::diag::on("LOOK_CORNER_EDGE_TRACE");
    let corner_gate = !crate::boolean::diag::on("LOOK_NO_CORNER_ON_EDGE");
    let mut parent: Vec<usize> = (0..seeds.len()).collect();
    let mut nominated: Vec<(usize, usize, f64, UnionRule)> = Vec::new();
    // built on first need: a corner candidate on a curved edge
    let mut curved_incidence: Option<super::incidence::Incidence> = None;
    let mut incident: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        for (key, _) in &seed.uv_incident {
            incident.entry(*key).or_default().push(index);
        }
    }
    for (a_index, a) in seeds.iter().enumerate() {
        let other_a = (a.id.other_leaf, a.id.other_face);
        let Some(candidates) = incident.get(&other_a) else {
            continue;
        };
        for &b_index in candidates {
            if b_index <= a_index {
                continue;
            }
            let b = &seeds[b_index];
            if a.id.edge_leaf == b.id.edge_leaf {
                continue;
            }
            let other_b = (b.id.other_leaf, b.id.other_face);
            if !a.uv_incident.iter().any(|(key, _)| *key == other_b) {
                continue;
            }
            let dx = a.model[0] - b.model[0];
            let dy = a.model[1] - b.model[1];
            let dz = a.model[2] - b.model[2];
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            super::witness::margin("cover.seed_corner", distance, tau_in); // @witness(cover.seed_corner)
            if distance > tau_in {
                continue;
            }
            if let Some(leaves) = leaves {
                // Each seed's point on the other's face must lie on the
                // other's edge: then both are the one crossing of the edges.
                let edge = |seed: &super::float_trace::EdgeFaceSeed| {
                    (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi)
                };
                let gap_b = seed_gap_to_edge(leaves, b, edge(a));
                let gap_a = seed_gap_to_edge(leaves, a, edge(b));
                if corner_trace {
                    eprintln!(
                        "CORNEREDGE a={:?} b={:?} distance={distance:e} gap_a={gap_a:?} gap_b={gap_b:?}",
                        a.id, b.id
                    );
                }
                // Theory Â§2.3 on planar input: two seeds of straight edges
                // against exactly planar facets are LPIs, the same point only
                // if equal, which f64 shows as rounding-level coincidence.
                // Beyond rounding (the audit's genuine 0.016-0.06 mm wrong
                // merges) they are two points. Curved-face seeds keep the
                // corner snap (corner_fl m003's near-misses are on its lofts).
                let planar_pair = gap_a.is_some()
                    && gap_b.is_some()
                    && exactly_planar_face(leaves, (a.id.other_leaf, a.id.other_face))
                    && exactly_planar_face(leaves, (b.id.other_leaf, b.id.other_face));
                let off = planar_pair && distance > same_point(&[a.model, b.model]);
                if corner_gate && off {
                    super::witness::event("cover", "seed_corner_off_edge_refused"); // @witness(cover.seed_corner_off_edge_refused)
                    continue;
                }
                // The corner union's incidence reason: two seeds are one corner only
                // if each lies on the OTHER's edge, within the identity band. Then the
                // class is one point on both edges and the edge table lists it on both.
                // Seeds within tau_in whose edges do not meet there are two points.
                // `LOOK_SEED_CORNER_TAU=1`: the tau_in-only corner rule (A/B).
                super::witness::event("considered", "seed_corner_union"); // @witness(considered.seed_corner_union)
                if !crate::boolean::diag::on("LOOK_SEED_CORNER_TAU") {
                    let scale = 1.0
                        + a.model
                            .iter()
                            .chain(b.model.iter())
                            .fold(0.0f64, |m, x| m.max(x.abs()));
                    let band = super::incidence::SAME_POINT * scale;
                    // straight edges by the chord (seed_gap_to_edge), curved
                    // ones on their exact curve (the incidence authority)
                    let mut exact_gap =
                        |seed: &super::float_trace::EdgeFaceSeed, e: (usize, usize, usize)| {
                            let incidence = curved_incidence
                                .get_or_insert_with(|| super::incidence::Incidence::build(leaves));
                            incidence
                                .edge(super::incidence::EdgeKey::new(e.0, e.1, e.2))
                                .map(|curve| curve.project(seed.model).gap)
                        };
                    let gap_a = gap_a.or_else(|| exact_gap(a, edge(b)));
                    let gap_b = gap_b.or_else(|| exact_gap(b, edge(a)));
                    let on_each_other =
                        gap_a.is_some_and(|g| g <= band) && gap_b.is_some_and(|g| g <= band);
                    if !on_each_other {
                        super::witness::event("cover", "seed_corner_not_on_each_others_edge"); // @witness(cover.seed_corner_not_on_each_others_edge)
                        continue;
                    }
                }
            }
            nominated.push((a_index, b_index, distance, UnionRule::Corner));
        }
    }
    // One authored edge crossing an edge of the other leaf meets both faces
    // of that edge at one point: two seeds on the same edge, against faces
    // of the same other leaf, within tau_in, are that one point (the edge
    // passes through one place once). Unmerged, the faces on either side of
    // the authored edge split it at two identities and its 1-cells never
    // pair.
    // Seeds on one edge against faces of DIFFERENT other leaves are one
    // point only when they coincide to rounding (the identity band (`incidence::same_point`)):
    // coplanar faces of two leaves crossed by one edge (corner_fl m015: leaf
    // 1 edge 3-23 through 0:254 and 19:22, 5e-15 apart in uv, two identities
    // at one point and a slit between their arcs on face 1:56).
    let mut by_edge: BTreeMap<(usize, usize, usize), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        by_edge
            .entry((
                seed.id.edge_leaf,
                seed.id.edge_lo,
                seed.id.edge_hi,
                // (the other leaf is compared per pair below)
            ))
            .or_default()
            .push(index);
    }
    // Likewise one vertex of a leaf lying on a face of the other leaf: every
    // edge of that leaf through the vertex crosses the face there, so seeds
    // of the same leaf against the same face within tau_in are that vertex.
    let mut by_face: BTreeMap<(usize, usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        by_face
            .entry((seed.id.edge_leaf, seed.id.other_leaf, seed.id.other_face))
            .or_default()
            .push(index);
    }
    for members in by_edge.values().chain(by_face.values()) {
        for (position, &a_index) in members.iter().enumerate() {
            for &b_index in &members[position + 1..] {
                let (a, b) = (&seeds[a_index], &seeds[b_index]);
                let same_edge = a.id.edge_lo == b.id.edge_lo && a.id.edge_hi == b.id.edge_hi;
                let same_other_leaf = a.id.other_leaf == b.id.other_leaf;
                if same_edge == (same_other_leaf && a.id.other_face == b.id.other_face) {
                    // same edge and same face: one root set, already deduped;
                    // different edge and different face: no shared feature.
                    continue;
                }
                // Different edges meet only at a vertex of their leaf: both
                // seeds must sit at a corner of their faces' parameter squares
                // (a short arc between two mid-edge seeds is not a vertex).
                let at_corner = |seed: &super::float_trace::EdgeFaceSeed| {
                    !seed.uv_incident.is_empty()
                        && seed.uv_incident.iter().all(|(_, uv)| {
                            let near =
                                |value: f64| value.abs() <= 1.0e-9 || (value - 1.0).abs() <= 1.0e-9;
                            near(uv[0]) && near(uv[1])
                        })
                };
                if !same_edge && !(at_corner(a) && at_corner(b)) {
                    continue;
                }
                let dx = a.model[0] - b.model[0];
                let dy = a.model[1] - b.model[1];
                let dz = a.model[2] - b.model[2];
                let limit = if same_other_leaf {
                    tau_in
                } else {
                    same_point(&[a.model, b.model])
                };
                let distance = (dx * dx + dy * dy + dz * dz).sqrt();
                if distance > limit {
                    continue;
                }
                nominated.push((a_index, b_index, distance, UnionRule::SameEdgeOrVertex));
            }
        }
    }
    // One point to rounding is one point: any two seeds whose model points
    // coincide within the identity band share an identity, whatever
    // their edges and faces (the identity census found 1855 seed-only and
    // 4306 seed-at-authored-vertex classes split at 1e-6 mm, and none in
    // constructed members). The two groups must still agree on every face
    // they share.
    // S9a amendment (owner, 2026-11-15): coincidence to rounding
    // (the identity band) is one point, graded Snapped with the
    // measured gap (margin cover.seed_round_union); nothing looser merges
    // without an incidence reason.
    {
        let cell = same_point_cell(seeds.iter().map(|seed| &seed.model));
        let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
        for (index, seed) in seeds.iter().enumerate() {
            let c = [
                (seed.model[0] / cell).floor() as i64,
                (seed.model[1] / cell).floor() as i64,
                (seed.model[2] / cell).floor() as i64,
            ];
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                            continue;
                        };
                        for &other in list.clone().iter() {
                            let b = &seeds[other];
                            let gap = ((seed.model[0] - b.model[0]).powi(2)
                                + (seed.model[1] - b.model[1]).powi(2)
                                + (seed.model[2] - b.model[2]).powi(2))
                            .sqrt();
                            if gap > same_point(&[seed.model, b.model]) {
                                continue;
                            }
                            let shares_vertex = seed.id.edge_leaf == b.id.edge_leaf
                                && (seed.id.edge_lo == b.id.edge_lo
                                    || seed.id.edge_lo == b.id.edge_hi
                                    || seed.id.edge_hi == b.id.edge_lo
                                    || seed.id.edge_hi == b.id.edge_hi);
                            let same_face = seed.id.other_leaf == b.id.other_leaf
                                && seed.id.other_face == b.id.other_face;
                            // Seeds of one leaf on two edges through one
                            // vertex against one face (the vertex lies on the
                            // face) stay with the by_face rule above, which
                            // unions them only at exact chart corners:
                            // unioned here, steering_rack m001 (leaf 1
                            // vertices on face 0:123) fails R6. Not yet
                            // understood; kept out of this pass.
                            if shares_vertex && same_face {
                                continue;
                            }
                            nominated.push((index, other, gap, UnionRule::Round));
                        }
                    }
                }
            }
            grid.entry(c).or_default().push(index);
        }
    }
    // Identity table slice 2 (theory doc Â§4): the rule passes above only
    // nominate merges. They are applied here, most certain first:
    // rounding-level coincidence (S9a) before any wider merge, then by
    // increasing distance, so a rounding-level class forms before any wider
    // snap can chain through it (drivetrain m028 builds). Optionally
    // (LOOK_CANNOT_LINK=1), a merge joining the two end seeds of one traced
    // arc is refused. LOOK_NO_ORDERED_UNION restores pass order (the previous
    // behaviour).
    let ordered = !crate::boolean::diag::on("LOOK_NO_ORDERED_UNION");
    if ordered {
        let rank = |c: &(usize, usize, f64, UnionRule)| {
            u8::from(c.2 > same_point(&[seeds[c.0].model, seeds[c.1].model]))
        };
        nominated.sort_by(|left, right| {
            rank(left)
                .cmp(&rank(right))
                .then(left.2.total_cmp(&right.2))
                .then(left.3.cmp(&right.3))
                .then(left.0.cmp(&right.0))
                .then(left.1.cmp(&right.1))
        });
    }
    let mut cannot: Vec<Vec<usize>> = vec![Vec::new(); seeds.len()];
    // Cannot-links are off by default: the trace's arc between two seeds does
    // not prove them distinct. A 1.3 um arc at a near-touching vertex
    // (drivetrain m001, x = -2880) is an artefact whose ends must merge, the
    // same configuration as m032's real 40-100 um arcs. LOOK_CANNOT_LINK=1
    // turns them on for study.
    if ordered && crate::boolean::diag::on("LOOK_CANNOT_LINK") {
        let index_of: BTreeMap<super::float_trace::SeedId, usize> = seeds
            .iter()
            .enumerate()
            .map(|(index, seed)| (seed.id, index))
            .collect();
        for (start, end) in distinct {
            let (Some(&i), Some(&j)) = (index_of.get(start), index_of.get(end)) else {
                continue;
            };
            if i != j {
                cannot[i].push(j);
                cannot[j].push(i);
            }
        }
    }
    let mut class_members: Vec<Vec<usize>> = (0..seeds.len()).map(|index| vec![index]).collect();
    let union_trace = crate::boolean::diag::on("LOOK_SEED_UNION_TRACE");
    let mut edge_sides: BTreeMap<(usize, usize, usize), Option<EdgeSide>> = BTreeMap::new();
    for &(a_index, b_index, distance, rule) in &nominated {
        let root_a = find_seed_root(&mut parent, a_index);
        let root_b = find_seed_root(&mut parent, b_index);
        if root_a == root_b {
            continue;
        }
        if !seed_groups_agree(&mut parent, seeds, root_a, root_b) {
            if rule == UnionRule::Round {
                super::witness::event("cover", "seed_round_union_refused"); // @witness(cover.seed_round_union_refused)
            } else {
                super::witness::event("cover", "seed_union_refused_two_places");
                // @witness(cover.seed_union_refused_two_places)
            }
            continue;
        }
        let mut separated = false;
        for &member in &class_members[root_a] {
            for &other in &cannot[member] {
                if find_seed_root(&mut parent, other) == root_b {
                    separated = true;
                }
            }
        }
        // An identity is ONE point: the merged class's diameter (the largest
        // distance between any two members' model points) must stay within the
        // identity band. Union-find is transitive, so pairwise tests alone can
        // chain neighbours into one class far wider than the band (a fan of
        // edges into one vertex, crossed near the vertex).
        // `LOOK_SEED_UNION_CHAIN=1`: no diameter bound.
        if !separated && !crate::boolean::diag::on("LOOK_SEED_UNION_CHAIN") {
            let mut diameter = 0.0f64;
            let mut scale = 0.0f64;
            for &m in &class_members[root_a] {
                for &o in &class_members[root_b] {
                    let (p, q) = (seeds[m].model, seeds[o].model);
                    diameter = diameter.max(
                        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2))
                            .sqrt(),
                    );
                    scale = scale.max(
                        p.iter()
                            .chain(q.iter())
                            .fold(0.0f64, |acc, x| acc.max(x.abs())),
                    );
                }
            }
            if diameter > super::incidence::SAME_POINT * (1.0 + scale) {
                super::witness::event("cover", "seed_union_refused_diameter"); // @witness(cover.seed_union_refused_diameter)
                if union_trace {
                    eprintln!("UNION refused_diameter rule={rule:?} a={a_index} b={b_index} distance={distance:e} diameter={diameter:e}");
                }
                continue;
            }
        }
        // Seeds merged without a common construction (the Round rule: any two
        // within the band; the Corner rule: each within the band of the other's
        // edge) are one point when they coincide exactly (1e-9 of scale), or
        // when they lie on different edges that the certified edge-edge
        // predicate shows crossing at one point near both (the roots of one
        // crossing agree only to the solver's accuracy). Two edges that pass
        // within the band without meeting give two roots that are two points;
        // merging them would give one name two places on a thin face.
        // `LOOK_NO_SEED_EXACT=1` / `LOOK_LEGACY_INCIDENCE=1`: the band.
        let (sa, sb) = (&seeds[a_index], &seeds[b_index]);
        let edge_of = |seed: &super::float_trace::EdgeFaceSeed| {
            (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi)
        };
        if (rule == UnionRule::Corner || rule == UnionRule::Round)
            && !super::incidence::legacy()
            && !crate::boolean::diag::on("LOOK_NO_SEED_EXACT")
            && distance > super::incidence::exact_at(&[sa.model, sb.model])
            && !leaves.is_some_and(|leaves| {
                // The edge whose crossing identifies the two roots: the other
                // seed's edge, or, for two roots of one edge against two faces
                // of one other leaf, the edge those two faces share.
                let partner = if edge_of(sa) != edge_of(sb) {
                    Some(edge_of(sb))
                } else {
                    shared_face_edge(
                        leaves,
                        (sa.id.other_leaf, sa.id.other_face),
                        (sb.id.other_leaf, sb.id.other_face),
                    )
                };
                partner.is_some_and(|partner| {
                    seeds_at_one_edge_crossing(
                        &mut edge_sides,
                        leaves,
                        [edge_of(sa), partner],
                        [sa.model, sb.model],
                        same_point(&[sa.model, sb.model]),
                    )
                })
            })
        {
            super::witness::event("cover", "seed_corner_snapped_kept_apart"); // @witness(cover.seed_corner_snapped_kept_apart)
            if union_trace {
                eprintln!(
                    "UNION refused_snapped_corner a={a_index} b={b_index} distance={distance:e}"
                );
            }
            continue;
        }
        if separated {
            super::witness::event("cover", "seed_union_refused_distinct"); // @witness(cover.seed_union_refused_distinct)
            if union_trace {
                eprintln!(
                    "UNION refused_distinct rule={rule:?} a={:?} b={:?} distance={distance:e}",
                    seeds[a_index].id, seeds[b_index].id
                );
            }
            continue;
        }
        let (keep, drop) = if seeds[root_a].id.key() <= seeds[root_b].id.key() {
            (root_a, root_b)
        } else {
            (root_b, root_a)
        };
        parent[drop] = keep;
        let moved = std::mem::take(&mut class_members[drop]);
        class_members[keep].extend(moved);
        if union_trace {
            eprintln!(
                "UNION {rule:?} keep={:?} drop={:?} a={:?} b={:?} distance={distance:e}",
                seeds[keep].id, seeds[drop].id, seeds[a_index].model, seeds[b_index].model
            );
        }
        match rule {
            UnionRule::Corner => {
                stats.corners += 1;
                stats.corner_eta_max = stats.corner_eta_max.max(distance);
            }
            UnionRule::SameEdgeOrVertex => {
                super::witness::event("cover", "seed_same_edge_merged"); // @witness(cover.seed_same_edge_merged)
            }
            UnionRule::Round => {
                super::witness::event("cover", "seed_round_union"); // @witness(cover.seed_round_union)
                super::witness::margin(
                    "cover.seed_round_union",
                    distance,
                    same_point(&[seeds[a_index].model, seeds[b_index].model]),
                );
            }
        }
    }
    let mut ids: BTreeMap<super::float_trace::SeedId, u64> = BTreeMap::new();
    let mut models: BTreeMap<super::float_trace::SeedId, [f64; 3]> = BTreeMap::new();
    let mut rep_of: BTreeMap<super::float_trace::SeedId, usize> = BTreeMap::new();
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        let root = find_seed_root(&mut parent, index);
        ids.insert(seed.id, shared_seed_identity(root as u64));
        models.insert(seed.id, seeds[root].model);
        rep_of.insert(seed.id, root);
        members.entry(root).or_default().push(index);
    }
    if let Ok(wanted) = std::env::var("LOOK_SEED_TRACE") {
        for (root, list) in &members {
            let identity = shared_seed_identity(*root as u64);
            if wanted != "all"
                && !wanted.split(',').any(|item| {
                    u64::from_str_radix(item.trim_start_matches("0x"), 16).ok() == Some(identity)
                })
            {
                continue;
            }
            for &index in list {
                let seed = &seeds[index];
                eprintln!(
                    "SEED {identity:#x} id={:?} model={:?} incident={:?}",
                    seed.id, seed.model, seed.uv_incident
                );
            }
        }
    }
    (ids, models, rep_of, members)
}

/// The arrangement-chart corners of one authored edge in one face, in the same
/// order `canonical_vertices` places them.
pub(super) fn chart_edge_corners(
    leaves: &[LeafSolid],
    key: (usize, u32),
    edge_lo: usize,
    edge_hi: usize,
    cache: &mut BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>>,
) -> Option<([f64; 2], [f64; 2])> {
    let parameters = match cache.get(&key) {
        Some(value) => value.clone(),
        None => {
            let value = leaves
                .get(key.0)
                .and_then(|leaf| authored_loop_uv(leaf, FaceRef::new(key.0, key.1)));
            cache.insert(key, value.clone());
            value
        }
    }?;
    let leaf = leaves.get(key.0)?;
    let face = leaf.boundary().faces().get(key.1 as usize)?;
    let loop_ = face.loop_();
    let count = loop_.len();
    if parameters.len() != count {
        return None;
    }
    for index in 0..count {
        let a = *loop_.get(index)?;
        let b = *loop_.get((index + 1) % count)?;
        if (a == edge_lo && b == edge_hi) || (a == edge_hi && b == edge_lo) {
            return Some((parameters[index], parameters[(index + 1) % count]));
        }
    }
    None
}

/// Places one arc endpoint exactly on the authored chart side (S1).
///
/// A coordinate that is a shared bound of both edge corners is set bit-exactly
/// to `0.0` or `1.0`. A non-axis side is counted, never snapped. A snap that
/// would move the point by more than [`SIDE_SNAP_TOL`] is refused and counted.
pub(super) fn snap_endpoint_to_side(
    uv: &mut [f64; 2],
    c_lo: [f64; 2],
    c_hi: [f64; 2],
    stats: &mut SeedConformity,
) {
    let mut bound: [Option<f64>; 2] = [None, None];
    for axis in 0..2 {
        // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so both reads are always present
        let lo = c_lo.get(axis).copied().unwrap_or(f64::NAN); // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so the read is always present
                                                              // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so both reads are always present
        let hi = c_hi.get(axis).copied().unwrap_or(f64::NAN); // @allow(R2-semantic-default): c_lo/c_hi are [f64; 2] and axis is 0..2, so the read is always present
        bound[axis] = if (lo - 0.0).abs() <= POINT_TOL && (hi - 0.0).abs() <= POINT_TOL {
            Some(0.0)
        } else if (lo - 1.0).abs() <= POINT_TOL && (hi - 1.0).abs() <= POINT_TOL {
            Some(1.0)
        } else {
            None
        };
    }
    if bound.iter().all(Option::is_none) {
        stats.non_axis += 1;
        return;
    }
    let mut candidate = *uv;
    let mut duv = 0.0_f64;
    for (axis, value) in bound.iter().enumerate() {
        if let Some(bound) = value {
            let delta = (uv[axis] - bound).abs();
            duv = duv.max(delta);
            candidate[axis] = *bound;
        }
    }
    if duv > SIDE_SNAP_TOL {
        stats.snap_refused += 1;
        return;
    }
    *uv = candidate;
    stats.snapped += 1;
    stats.duv_max = stats.duv_max.max(duv);
}

#[allow(clippy::too_many_arguments)]
fn snap_arc_endpoint(
    leaves: &[LeafSolid],
    key: (usize, u32),
    seed_id: super::float_trace::SeedId,
    uv: &mut [f64; 2],
    seeds: &[super::float_trace::EdgeFaceSeed],
    rep_of: &BTreeMap<super::float_trace::SeedId, usize>,
    members: &BTreeMap<usize, Vec<usize>>,
    cache: &mut BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>>,
    stats: &mut SeedConformity,
) {
    let Some(&representative) = rep_of.get(&seed_id) else {
        return;
    };
    let Some(group) = members.get(&representative) else {
        return;
    };
    for &index in group {
        let Some(seed) = seeds.get(index) else {
            continue;
        };
        if !seed.uv_incident.iter().any(|(face, _)| *face == key) {
            continue;
        }
        let Some((c_lo, c_hi)) =
            chart_edge_corners(leaves, key, seed.id.edge_lo, seed.id.edge_hi, cache)
        else {
            continue;
        };
        snap_endpoint_to_side(uv, c_lo, c_hi, stats);
        return;
    }
}

/// Builds the per-face arc lists from the trace, carrying the cross-operand
/// canonical identity and coordinate of every arc vertex.
///
/// The canonical identity of a seed endpoint is the seed's deterministic
/// ordinal; an interior point is `(arc ordinal, point index)`. All identities
/// live in the shared namespace [`super::nassemble::SHARED_ID_BASE`], so R6
/// welds them across operands. The canonical coordinate is evaluated once on
/// the pair's lower (canonical) face; seed endpoints use the seed's recorded
/// canonical model point, which is exactly the coordinate the two incident
/// authored faces of the edge share.
/// The largest point-to-chord distance an interior re-trace may keep from the
/// boundary-seeded arc it repeats, as a fraction of that arc's nearest segment
/// length (H-3: dimensionless; the measured chord sag between two independent
/// marches of one curve on ladder/02 leaf 3 face 314 is 9.0e-3 of the segment).
const INTERIOR_RETRACE_RATIO: f64 = 5.0e-2;

/// Whether `arc` is an interior-seeded march of an open curve already traced
/// from its boundary seeds. Interior starts exist to find closed components;
/// one that ends at a boundary seed another, boundary-seeded arc of the same
/// pair also ends at lies on an open component, and every open component is
/// traced from its boundary seeds first. Keeping both puts the curve into the
/// arrangement twice: the two polylines interleave by chord sag, cut slivers,
/// and each copy flips the partner's side bit, so R4 meets an odd T3 cycle.
/// The geometry must agree too: every point of `arc` lies within
/// [`INTERIOR_RETRACE_RATIO`] of the local segment length of the anchored arc
/// on both faces. Returns the largest ratio seen when it drops.
fn interior_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
    anchors: &super::sliver_cell::Anchors,
) -> Option<f64> {
    if arc.start.is_some() || arc.closed || arc.unmatched {
        return None;
    }
    let end = arc.end?;
    let candidates = anchors.get(&(arc.pair.0, arc.pair.1, end))?;
    for &index in candidates {
        if index == ordinal {
            continue;
        }
        let Some(anchored) = arcs.get(index) else {
            // @allow(R2-silent-loss): an anchor index outside the arc list names no arc to compare; the candidate is skipped and the arc is kept
            continue;
        };
        if anchored.start.is_none() || anchored.unmatched || anchored.pair != arc.pair {
            continue;
        }
        let left = chord_ratio(&arc.left_points, &anchored.left_points);
        let right = chord_ratio(&arc.right_points, &anchored.right_points);
        // One curve when the polylines coincide on either face (see
        // `unmatched_retrace`; sidepod m000 arcs 1096/1098 repeat arc 1092).
        if let (Some(left), Some(right)) = (left, right) {
            let ratio = left.min(right);
            if ratio <= INTERIOR_RETRACE_RATIO {
                return Some(ratio);
            }
        }
    }
    None
}

/// Whether `arc` is a march with no seed at either end (an interior start
/// that left the domain instead of closing) repeating an open curve already
/// traced between two seeds of the same pair. Interior starts exist to find
/// closed components, so an open one with no seed end that follows a seeded
/// arc is a re-trace: every point lies within [`INTERIOR_RETRACE_RATIO`] of
/// that arc on both faces, except one overshoot tail of at most one march
/// step past one of its ends (steering_rack m005: arc 168 on leaf 0 face 56
/// x leaf 2 face 6 starts on arc 167 and overshoots face 6 to v=1.013, then
/// meets face 56's border at no seed). Returns the largest ratio seen.
fn unseeded_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
) -> Option<f64> {
    if arc.start.is_some() || arc.end.is_some() || arc.closed {
        return None;
    }
    arcs.iter()
        .enumerate()
        .filter(|(index, anchored)| {
            *index != ordinal
                && anchored.pair == arc.pair
                && anchored.start.is_some()
                && anchored.end.is_some()
                && !anchored.unmatched
                && !anchored.closed
        })
        .find_map(|(_, anchored)| {
            [false, true].into_iter().find_map(|far_is_first| {
                let left = tail_chord_ratio(&arc.left_points, &anchored.left_points, far_is_first)?;
                let right =
                    tail_chord_ratio(&arc.right_points, &anchored.right_points, far_is_first)?;
                let ratio = left.max(right);
                (ratio <= INTERIOR_RETRACE_RATIO).then_some(ratio)
            })
        })
}

/// Whether an open march returns to the seed it started from while another
/// arc of the same pair leaves that seed: the march folded back on itself
/// (out along the other arc's curve and back), so it is no curve of its
/// own. A transverse intersection curve through a seed cannot come back to
/// that seed without closing (drivetrain m000 arc 10309: 49:135 x 50:33 out
/// 0.05 mm along arc 10310 and back to seed 49:74-82).
fn folded_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
) -> bool {
    let Some(seed) = arc.start else {
        return false;
    };
    // A point contact (a collapsed stub, `[first, first]`) also ends on its
    // start seed; only a march with an interior point folded.
    if arc.closed || arc.end != Some(seed) || arc.left_points.len() < 3 {
        return false;
    }
    arcs.iter().enumerate().any(|(index, other)| {
        index != ordinal
            && other.pair == arc.pair
            && other.start != other.end
            && (other.start == Some(seed) || other.end == Some(seed))
    })
}

/// One piece of an edge-side arc, point by point.
struct EdgeArcPiece {
    left: Vec<[f64; 2]>,
    right: Vec<[f64; 2]>,
    canonical: Vec<[f64; 3]>,
    ids: Vec<u64>,
}

/// A seed standing in for an arc point at an authored corner of the
/// edge-side face: its host uv, its uv on the edge-side face (the corner),
/// its identity and its model point.
#[derive(Clone, Copy)]
struct CornerSeed {
    index: usize,
    host_uv: [f64; 2],
    edge_uv: [f64; 2],
    identity: u64,
    model: [f64; 3],
}

/// Splits an edge-side arc at the authored corners of its edge-side face
/// that lie on it strictly between its ends and carry a seed (a seed whose
/// uv on that face is the corner, with an identity and a uv on the host).
/// The arc point nearest each corner is replaced by the seed. One piece when
/// there is none, so every arc without such a corner keeps its path.
fn split_edge_arc_at_corners(
    leaves: &[LeafSolid],
    (host, partner): ((usize, u32), (usize, u32)),
    side: usize,
    arc: EdgeArcPiece,
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
) -> Vec<EdgeArcPiece> {
    let count = arc.left.len();
    if count < 3
        || arc.right.len() != count
        || arc.canonical.len() != count
        || arc.ids.len() != count
    {
        return vec![arc];
    }
    let Some(corners) = leaves
        .get(partner.0)
        .and_then(|leaf| authored_loop_uv(leaf, FaceRef::new(partner.0, partner.1)))
    else {
        return vec![arc];
    };
    let edge: &[[f64; 2]] = if side == 1 { &arc.right } else { &arc.left };
    let near =
        |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() <= 1.0e-9 && (a[1] - b[1]).abs() <= 1.0e-9;
    let mut breaks: Vec<CornerSeed> = Vec::new();
    for corner in corners {
        if near(corner, edge[0]) || near(corner, edge[count - 1]) {
            continue;
        }
        let on_arc = edge
            .windows(2)
            .any(|pair| point_segment_gap_uv(corner, pair[0], pair[1]) <= 1.0e-9);
        if !on_arc {
            continue;
        }
        let found = seeds.iter().find_map(|seed| {
            if !seed.uv_on(partner).is_some_and(|uv| near(uv, corner)) {
                return None;
            }
            let host_uv = seed.uv_on(host)?;
            Some((
                *seed_ids.get(&seed.id)?,
                *seed_models.get(&seed.id)?,
                host_uv,
            ))
        });
        let Some((identity, model, host_uv)) = found else {
            continue;
        };
        let gap = |i: usize| (edge[i][0] - corner[0]).hypot(edge[i][1] - corner[1]);
        let Some(index) = (1..count - 1).min_by(|&a, &b| gap(a).total_cmp(&gap(b))) else {
            continue;
        };
        if !breaks.iter().any(|existing| existing.index == index) {
            breaks.push(CornerSeed {
                index,
                host_uv,
                edge_uv: corner,
                identity,
                model,
            });
        }
    }
    if breaks.is_empty() {
        return vec![arc];
    }
    breaks.sort_by_key(|item| item.index);
    let mut bounds: Vec<(usize, Option<CornerSeed>)> = vec![(0, None)];
    bounds.extend(breaks.iter().map(|item| (item.index, Some(*item))));
    bounds.push((count - 1, None));
    bounds
        .windows(2)
        .map(|pair| {
            let ((from, start), (to, end)) = (pair[0], pair[1]);
            let mut piece = EdgeArcPiece {
                left: arc.left[from..=to].to_vec(),
                right: arc.right[from..=to].to_vec(),
                canonical: arc.canonical[from..=to].to_vec(),
                ids: arc.ids[from..=to].to_vec(),
            };
            let last = to - from;
            for (position, corner) in [(0, start), (last, end)] {
                let Some(corner) = corner else {
                    continue;
                };
                let (host_points, edge_points) = if side == 1 {
                    (&mut piece.left, &mut piece.right)
                } else {
                    (&mut piece.right, &mut piece.left)
                };
                host_points[position] = corner.host_uv;
                edge_points[position] = corner.edge_uv;
                piece.canonical[position] = corner.model;
                piece.ids[position] = corner.identity;
            }
            piece
        })
        .collect()
}

/// The largest uv displacement from its start seed at which a march that
/// stopped without reaching a seed is a stub (one rounding-sized step, 1e-9
/// in corner_fl m007, before leaving the partner face at that same seed;
/// 4.7e-7 in drivetrain m015 arc 1503, 1.5e-6 mm, which split face 63's edge
/// at a phantom point next to seed 0x47d). 1e-6 uv is well under any real
/// march step (H_INIT = 0.05 mm).
const STUB_MARCH_UV: f64 = 1.0e-6;

/// A march from a seed that stops at no seed after moving less than
/// [`STUB_MARCH_UV`] on both faces is a point contact at that seed: the curve
/// leaves the partner face there (the seed is a corner of it). As a march it
/// ends at a new arc point 3e-8 mm from the seed, which becomes a one-face
/// chord splitting the edge at a phantom point (corner_fl m007 arcs 4146,
/// 4171, 4429). It becomes a point arc at the seed (end = start, both points
/// the start), which the point-contact rule handles.
fn collapse_stub_marches(arcs: &mut [super::float_trace::TraceArc]) {
    for arc in arcs.iter_mut() {
        if arc.closed || arc.end.is_some() || arc.start.is_none() {
            continue;
        }
        let stub = |points: &[[f64; 2]]| {
            points.first().is_some_and(|first| {
                points.iter().all(|point| {
                    (point[0] - first[0]).abs() <= STUB_MARCH_UV
                        && (point[1] - first[1]).abs() <= STUB_MARCH_UV
                })
            })
        };
        if !stub(&arc.left_points) || !stub(&arc.right_points) {
            continue;
        }
        let (Some(&left), Some(&right)) = (arc.left_points.first(), arc.right_points.first())
        else {
            continue;
        };
        arc.left_points = vec![left, left];
        arc.right_points = vec![right, right];
        arc.end = arc.start;
        arc.unmatched = false;
        arc.stop = "stub_point_contact";
        super::witness::event("cover", "stub_march_point_contact"); // @witness(cover.stub_march_point_contact)
    }
}

/// Truncates an unmatched march at the first seed of its own pair that it
/// passes. Both marches of one curve can miss the far seed: the partner
/// domain exit at an edge-edge crossing is not detected, so each runs on to
/// the next left-domain exit (track_rod: leaf 0 face 5 x leaf 1 face 18, arc 4
/// from seed (1,18-44) passes seed (1,19-45) and overshoots face 18 to
/// u=1.062; arc 5 does the same the other way). The true curve ends at the
/// passed seed. A seed counts when it lies on both faces of the arc pair and
/// within [`INTERIOR_RETRACE_RATIO`] of the same segment on both faces; the
/// truncated arc ends at that seed, matched, and a reversed copy of it is
/// then dropped by the coincident-endpoint rule.
fn truncate_unmatched_at_seeds(
    arcs: &[super::float_trace::TraceArc],
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: Option<&BTreeMap<super::float_trace::SeedId, u64>>,
) -> Vec<super::float_trace::TraceArc> {
    super::witness::event("ran", "truncate_unmatched_at_seeds"); // @witness(ran.truncate_unmatched_at_seeds)
                                                                 // An unmatched arc that a re-trace rule already drops against a
                                                                 // matched copy is left as it is, so the matched copy is the one kept.
    let anchors = super::sliver_cell::seeded_anchors(arcs);
    let mut out: Vec<super::float_trace::TraceArc> = arcs.to_vec();
    for (ordinal, arc) in out.iter_mut().enumerate() {
        if !arc.unmatched || arc.closed {
            continue;
        }
        if super::sliver_cell::retrace_drop(arc, arcs, &anchors).is_some()
            || unmatched_retrace(ordinal, arc, arcs, &anchors).is_some()
        {
            continue;
        }
        let Some(start) = arc.start else {
            continue;
        };
        let count = arc.left_points.len().min(arc.right_points.len());
        // With the identity table, "the start or a coincident twin of it" is
        // decided by identity, not by skipping the first segment: a one-step
        // march that overshoots a trimmed face (a triangle's diagonal, corner
        // m003 arc 369 passing seed (6,147-161) at 64% of its only step) is
        // truncated too. LOOK_NO_TRUNCATE_BY_ID keeps the segment rule.
        let start_id = seed_ids
            .filter(|_| !crate::boolean::diag::on("LOOK_NO_TRUNCATE_BY_ID"))
            .and_then(|ids| ids.get(&start).copied());
        let first_segment = if start_id.is_some() { 0 } else { 1 };
        if count < if start_id.is_some() { 2 } else { 3 } {
            continue;
        }
        let mut best: Option<(f64, usize, super::float_trace::SeedId, [f64; 2], [f64; 2])> = None;
        for seed in seeds {
            if seed.id == start {
                continue;
            }
            if let (Some(ids), Some(start_id)) = (seed_ids, start_id) {
                if ids.get(&seed.id) == Some(&start_id) {
                    continue;
                }
            }
            let (Some(left_uv), Some(right_uv)) = (seed.uv_on(arc.pair.0), seed.uv_on(arc.pair.1))
            else {
                continue;
            };
            // Without identities, skip the arc's first segment: a seed there
            // is its own start or a coincident twin of it.
            for k in first_segment..count - 1 {
                let (Some(&a0), Some(&a1), Some(&b0), Some(&b1)) = (
                    arc.left_points.get(k),
                    arc.left_points.get(k + 1),
                    arc.right_points.get(k),
                    arc.right_points.get(k + 1),
                ) else {
                    continue;
                };
                let (Some((left_ratio, t)), Some((right_ratio, _))) = (
                    segment_ratio(left_uv, a0, a1),
                    segment_ratio(right_uv, b0, b1),
                ) else {
                    continue;
                };
                if left_ratio.max(right_ratio) > INTERIOR_RETRACE_RATIO {
                    continue;
                }
                let position = k as f64 + t;
                if best.is_none_or(|(current, ..)| position < current) {
                    best = Some((position, k, seed.id, left_uv, right_uv));
                }
            }
        }
        if let Some((_, k, seed, left_uv, right_uv)) = best {
            arc.left_points.truncate(k + 1);
            arc.right_points.truncate(k + 1);
            arc.left_points.push(left_uv);
            arc.right_points.push(right_uv);
            arc.end = Some(seed);
            arc.unmatched = false;
            arc.stop = "seed_truncated";
            super::witness::event("cover", "unmatched_truncated_at_seed"); // @witness(cover.unmatched_truncated_at_seed)
        }
    }
    out
}

/// The distance from `point` to segment `a b` as a fraction of its length,
/// with the segment parameter of the nearest point.
fn segment_ratio(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> Option<(f64, f64)> {
    let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    if length <= 0.0 {
        return None;
    }
    let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
        / (length * length))
        .clamp(0.0, 1.0);
    let dx = point[0] - a[0] - t * (b[0] - a[0]);
    let dy = point[1] - a[1] - t * (b[1] - a[1]);
    Some(((dx * dx + dy * dy).sqrt() / length, t))
}

/// Whether `arc` is an unmatched march back along an anchored arc of the same
/// pair. From a boundary seed the curve enters both domains in one direction;
/// a second arc leaving the far seed of an already-traced arc retraces it and,
/// missing the near seed by chord sag, overshoots the domain unmatched
/// (ladder/07 arc 213 against arc 214 on L0f1108 x L8f37: it leaves leaf 8
/// face 37 at u=1.0096, crossing the trim at a LOCAL vertex and leaving a
/// slit). `sliver_cell::retrace_drop` covers this case with an absolute
/// 1e-6 uv bound, below the chord sag of two coarse marches (~1e-4).
/// Every point must lie within [`INTERIOR_RETRACE_RATIO`] of the local
/// segment of the anchored arc, except a tail past the anchored arc's far end
/// no longer than its last segment (one march step of overshoot).
fn unmatched_retrace(
    ordinal: usize,
    arc: &super::float_trace::TraceArc,
    arcs: &[super::float_trace::TraceArc],
    anchors: &super::sliver_cell::Anchors,
) -> Option<f64> {
    if !arc.unmatched || arc.closed {
        return None;
    }
    let start = arc.start?;
    let candidates = anchors.get(&(arc.pair.0, arc.pair.1, start))?;
    for &index in candidates {
        if index == ordinal {
            continue;
        }
        let Some(anchored) = arcs.get(index) else {
            // @allow(R2-silent-loss): an anchor index outside the arc list names no arc to compare; the candidate is skipped and the arc is kept
            continue;
        };
        if anchored.unmatched || anchored.pair != arc.pair {
            continue;
        }
        // The anchored arc's end at the shared seed; the other end is far.
        let far_is_first = if anchored.end == Some(start) {
            true
        } else if anchored.start == Some(start) {
            false
        } else {
            continue;
        };
        let left = tail_chord_ratio(&arc.left_points, &anchored.left_points, far_is_first);
        let right = tail_chord_ratio(&arc.right_points, &anchored.right_points, far_is_first);
        // Both marches lie on the same pair's intersection, and a face's
        // (u, v) is one model point: polylines that coincide on either face
        // are one curve. The other face can disagree by more where the curve
        // is ill-conditioned there (sidepod m000: leaf 1 face 1349 x leaf 15
        // face 138, a hook on face 1349 with ratio 6e-2 while face 138 agrees
        // to 7e-5). The overshoot tail must still pass on both faces.
        if let (Some(left), Some(right)) = (left, right) {
            let ratio = left.min(right);
            if ratio <= INTERIOR_RETRACE_RATIO {
                return Some(ratio);
            }
        }
    }
    None
}

/// `chord_ratio` with an allowed overshoot tail: a point nearest the anchored
/// arc's far end, beyond it, counts as tail when within one last-segment
/// length of that end.
fn tail_chord_ratio(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    far_is_first: bool,
) -> Option<f64> {
    let (far, near_far) = if far_is_first {
        (*anchored.first()?, *anchored.get(1)?)
    } else {
        (
            *anchored.last()?,
            *anchored.get(anchored.len().checked_sub(2)?)?,
        )
    };
    let anchored_step = ((far[0] - near_far[0]).powi(2) + (far[1] - near_far[1]).powi(2)).sqrt();
    if anchored_step <= 0.0 {
        return None;
    }
    // The overshoot is one step of the overshooting march; the anchored
    // arc's end segment can be shorter (its end was settled onto the seed:
    // ladder/07 arc 214, 7.66e-4 against the 8.35e-4 overshoot).
    let own_step = candidate
        .windows(2)
        .last()
        .and_then(|pair| Some((*pair.first()?, *pair.get(1)?)))
        .map(|(a, b)| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt())
        .unwrap_or(0.0); // @allow(R2-semantic-default): a one-point candidate has no step; the anchored step bounds the tail alone
    let step = anchored_step.max(own_step);
    let mut kept: Vec<[f64; 2]> = Vec::with_capacity(candidate.len());
    for point in candidate {
        // Beyond the far end: the projection onto the far segment's line
        // passes the far point.
        let along = (point[0] - far[0]) * (far[0] - near_far[0])
            + (point[1] - far[1]) * (far[1] - near_far[1]);
        if along > 0.0 {
            let gap = ((point[0] - far[0]).powi(2) + (point[1] - far[1]).powi(2)).sqrt();
            if gap > step {
                return None;
            }
            continue;
        }
        kept.push(*point);
    }
    if kept.len() < 2 {
        return None;
    }
    chord_ratio(&kept, anchored)
}

/// The largest distance from a point of `candidate` to the polyline
/// `anchored`, each divided by the length of the anchored segment it is
/// nearest to. `None` when the anchored polyline has no positive segment.
fn chord_ratio(candidate: &[[f64; 2]], anchored: &[[f64; 2]]) -> Option<f64> {
    chord_ratio_up_to(candidate, anchored, f64::INFINITY)?.ok()
}

/// [`chord_ratio`], stopping once the running largest ratio exceeds `bound`:
/// `Ok(ratio)` (the same value) when it never does, `Err(())` when the ratio
/// is above `bound`, `None` when [`chord_ratio`] is `None`.
fn chord_ratio_up_to(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Option<Result<f64, ()>> {
    if candidate.is_empty() || anchored.len() < 2 {
        return None;
    }
    // No usable segment (each one skipped by `length <= 0.0` below): every
    // point finds none (the `best?` below).
    if anchored.windows(2).all(|segment| {
        let length = ((segment[1][0] - segment[0][0]).powi(2)
            + (segment[1][1] - segment[0][1]).powi(2))
        .sqrt();
        length <= 0.0
    }) {
        return None;
    }
    let finite = candidate
        .iter()
        .chain(anchored.iter())
        .all(|p| p[0].is_finite() && p[1].is_finite());
    if anchored.len() > 64 && finite {
        return Some(chunked_chord_ratio_up_to(candidate, anchored, bound));
    }
    scan_chord_ratio_up_to(candidate, anchored, bound)
}

/// The scan form of [`chord_ratio_up_to`] (every anchored segment for every
/// point; the reference of the chunked form).
fn scan_chord_ratio_up_to(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Option<Result<f64, ()>> {
    let mut largest: f64 = 0.0; // H-3: initial largest ratio
    for point in candidate {
        let mut best: Option<(f64, f64)> = None;
        for segment in anchored.windows(2) {
            let (Some(a), Some(b)) = (segment.first(), segment.get(1)) else {
                // @allow(R2-silent-loss): windows(2) always yields two points; the else is unreachable
                continue;
            };
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length <= 0.0 {
                continue;
            }
            let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                / (length * length))
                .clamp(0.0, 1.0);
            let dx = point[0] - a[0] - t * (b[0] - a[0]);
            let dy = point[1] - a[1] - t * (b[1] - a[1]);
            let distance = (dx * dx + dy * dy).sqrt();
            if best.is_none_or(|(d, _)| distance < d) {
                best = Some((distance, length));
            }
        }
        let (distance, length) = best?;
        largest = largest.max(distance / length);
        if largest > bound {
            return Some(Err(()));
        }
    }
    Some(Ok(largest))
}

/// [`chord_ratio_up_to`] for a long anchored polyline with finite points and
/// at least one segment of positive length: each point's nearest segment is
/// the first (lowest index) of least distance, as the scan finds it,
/// searched by chunks of segments in order of their box's distance. A chunk
/// is passed over only when its box is farther than the best distance by
/// 1e-9 x (1 + the coordinate scale), far beyond the rounding of either
/// distance, so it holds no segment the scan would pick.
fn chunked_chord_ratio_up_to(
    candidate: &[[f64; 2]],
    anchored: &[[f64; 2]],
    bound: f64,
) -> Result<f64, ()> {
    const CHUNK: usize = 32;
    let scale = candidate
        .iter()
        .chain(anchored.iter())
        .fold(0.0_f64, |acc, p| acc.max(p[0].abs()).max(p[1].abs()));
    let margin = 1.0e-9 * (1.0 + scale);
    let segments = anchored.len() - 1;
    let chunks: Vec<(usize, usize, [f64; 4])> = (0..segments)
        .step_by(CHUNK)
        .map(|start| {
            let end = (start + CHUNK).min(segments);
            let mut b = [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &anchored[start..=end] {
                b = [
                    b[0].min(p[0]),
                    b[1].max(p[0]),
                    b[2].min(p[1]),
                    b[3].max(p[1]),
                ];
            }
            (start, end, b)
        })
        .collect();
    let mut hint_seg: usize = 0;
    let mut largest: f64 = 0.0; // H-3: initial largest ratio
    for point in candidate {
        // (distance, segment index, length): the least distance, then the
        // lowest index - the scan's strict `<` keeps the first.
        let mut best: (f64, usize, f64) = (f64::INFINITY, usize::MAX, 0.0);
        // Seed `best` from the previous point's nearest segment and its
        // immediate neighbours so the chunk scan skips distant chunks without
        // sorting or taking square roots on them.
        let h_lo = hint_seg.saturating_sub(1);
        let h_hi = (hint_seg + 2).min(segments);
        for index in h_lo..h_hi {
            let (a, b) = (anchored[index], anchored[index + 1]);
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if length <= 0.0 {
                continue;
            }
            let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                / (length * length))
                .clamp(0.0, 1.0);
            let dx = point[0] - a[0] - t * (b[0] - a[0]);
            let dy = point[1] - a[1] - t * (b[1] - a[1]);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < best.0 || (distance == best.0 && index < best.1) {
                best = (distance, index, length);
            }
        }
        let mut limit2 = if best.1 != usize::MAX {
            let lim = best.0 + margin;
            lim * lim
        } else {
            f64::INFINITY
        };
        for &(start, end, b) in &chunks {
            let dx = (b[0] - point[0]).max(point[0] - b[1]).max(0.0);
            let dy = (b[2] - point[1]).max(point[1] - b[3]).max(0.0);
            if best.1 != usize::MAX && dx * dx + dy * dy > limit2 {
                continue;
            }
            for index in start..end {
                let (a, b) = (anchored[index], anchored[index + 1]);
                let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
                if length <= 0.0 {
                    continue;
                }
                let t = (((point[0] - a[0]) * (b[0] - a[0]) + (point[1] - a[1]) * (b[1] - a[1]))
                    / (length * length))
                    .clamp(0.0, 1.0);
                let dx = point[0] - a[0] - t * (b[0] - a[0]);
                let dy = point[1] - a[1] - t * (b[1] - a[1]);
                let distance = (dx * dx + dy * dy).sqrt();
                if distance < best.0 || (distance == best.0 && index < best.1) {
                    best = (distance, index, length);
                    let lim = best.0 + margin;
                    limit2 = lim * lim;
                }
            }
        }
        if best.1 != usize::MAX {
            hint_seg = best.1;
        }
        largest = largest.max(best.0 / best.2);
        if largest > bound {
            return Err(());
        }
    }
    Ok(largest)
}

/// The authored loop segment of `face` a uv point lies on (within 1e-9 in
/// uv): its edge `(leaf, lo, hi)`, the segment's two uvs, and the unit uv
/// direction into the face from it (toward the loop's uv centroid).
fn border_segment_at(
    leaf: &LeafSolid,
    face: (usize, u32),
    uv: [f64; 2],
) -> Option<((usize, usize, usize), [f64; 2], [f64; 2], [f64; 2])> {
    let loop_ = leaf
        .boundary()
        .faces()
        .get(face.1 as usize)?
        .loop_()
        .to_vec();
    let loop_uv = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
    let count = loop_.len();
    if count < 3 || loop_uv.len() != count {
        return None;
    }
    let centre = loop_uv.iter().fold([0.0, 0.0], |sum, p| {
        [sum[0] + p[0] / count as f64, sum[1] + p[1] / count as f64]
    });
    (0..count).find_map(|index| {
        let next = (index + 1) % count;
        let (a, b) = (loop_uv[index], loop_uv[next]);
        if point_segment_gap_uv(uv, a, b) > 1.0e-9 {
            return None;
        }
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let length = (dx * dx + dy * dy).sqrt();
        if !(length > 0.0) {
            return None;
        }
        let mut inward = [-dy / length, dx / length];
        let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        if (centre[0] - mid[0]) * inward[0] + (centre[1] - mid[1]) * inward[1] < 0.0 {
            inward = [-inward[0], -inward[1]];
        }
        let (lo, hi) = (loop_[index], loop_[next]);
        Some(((face.0, lo.min(hi), lo.max(hi)), a, b, inward))
    })
}

/// The face of `edge.0` across authored edge `edge` from `face`, with that
/// edge's two uvs on it and the unit uv direction into it.
fn face_across_edge(
    leaf: &LeafSolid,
    face: u32,
    edge: (usize, usize, usize),
) -> Option<(u32, [f64; 2], [f64; 2], [f64; 2])> {
    let faces = leaf.boundary().faces();
    let (other, segment) = faces.iter().enumerate().find_map(|(index, candidate)| {
        if index as u32 == face {
            return None;
        }
        let loop_ = candidate.loop_();
        let count = loop_.len();
        (0..count)
            .find(|&k| {
                let (a, b) = (loop_[k], loop_[(k + 1) % count]);
                a.min(b) == edge.1 && a.max(b) == edge.2
            })
            .map(|k| (index as u32, k))
    })?;
    let loop_uv = authored_loop_uv(leaf, FaceRef::new(edge.0, other))?;
    let count = loop_uv.len();
    let (a, b) = (*loop_uv.get(segment)?, *loop_uv.get((segment + 1) % count)?);
    let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = (dx * dx + dy * dy).sqrt();
    if !(length > 0.0) {
        return None;
    }
    let centre = loop_uv.iter().fold([0.0, 0.0], |sum, p| {
        [sum[0] + p[0] / count as f64, sum[1] + p[1] / count as f64]
    });
    let mut inward = [-dy / length, dx / length];
    if (centre[0] - mid[0]) * inward[0] + (centre[1] - mid[1]) * inward[1] < 0.0 {
        inward = [-inward[0], -inward[1]];
    }
    Some((other, a, b, inward))
}

/// The outcome of the four-face test at one station of a shared edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SharedEdgeStation {
    /// The two leaves' face pairs alternate around the edge: each leaf's
    /// boundary separates the other leaf's two faces there.
    Cross,
    /// Each leaf's two faces lie in one sector of the other leaf's pair.
    Touch,
    /// A direction could not be formed, or two directions coincide in angle
    /// (tangent faces): no decision.
    Ambiguous,
}

/// A point of a shared edge where the four-face outcome changes (a third
/// surface pair's transversal curve meets the edge there).
#[derive(Clone, Copy, Debug)]
struct SharedEdgeSwitch {
    /// The station before it.
    station: usize,
    /// Its model point (exactly on the edge: face A evaluated on its border).
    model: [f64; 3],
    /// Its uv on face A, face B, A's face across, B's face across.
    uv: [[f64; 2]; 4],
}

/// An arc on the border of BOTH its faces lies on an authored edge E0 of
/// each face's leaf (two leaves sharing a boundary curve). Around the shared
/// curve meet four faces: the arc's two faces and, per leaf, the face across
/// its edge. In the plane normal to the curve each face leaves in one
/// direction (its uv stepped 1e-3 inward from the edge). The other leaf's
/// side bit differs between a leaf's two faces iff exactly one of the other
/// leaf's two directions lies between them: the cyclic order alternates
/// leaf/other/leaf/other. That needs no face orientation, and it is symmetric:
/// when the leaves cross, both leaves' bits flip across their edges.
/// Returns, per arc point, the station outcome (ends: the decision at the
/// nearest interior point), with the two faces across.
#[allow(clippy::too_many_arguments)]
fn shared_edge_stations(
    leaves: &[LeafSolid],
    surfaces: &mut BTreeMap<(usize, u32), SharedSurface>,
    pair: ((usize, u32), (usize, u32)),
    left: &[[f64; 2]],
    right: &[[f64; 2]],
    canonical: &[[f64; 3]],
) -> Option<(
    Vec<SharedEdgeStation>,
    [(usize, u32); 2],
    Vec<SharedEdgeSwitch>,
)> {
    use truck_geometry::prelude::SearchNearestParameter;
    let count = canonical.len();
    if count < 2 || left.len() != count || right.len() != count {
        return None;
    }
    // Each side: the arc face, the face across, with per-point uvs/inwards.
    let mid = count / 2;
    let mut across: [(usize, u32); 2] = [(0, 0); 2];
    let mut across_segment: [([f64; 2], [f64; 2], [f64; 2]); 2] =
        [([0.0; 2], [0.0; 2], [0.0; 2]); 2];
    for (side, (face, points)) in [(pair.0, left), (pair.1, right)].into_iter().enumerate() {
        let leaf = leaves.get(face.0)?;
        let (edge, _, _, _) = border_segment_at(leaf, face, points[mid])?;
        let (other, a, b, inward) = face_across_edge(leaf, face.1, edge)?;
        across[side] = (face.0, other);
        across_segment[side] = (a, b, inward);
    }
    for key in [pair.0, pair.1, across[0], across[1]] {
        if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
            let leaf = leaves.get(key.0)?;
            if let Ok(found) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                slot.insert(found.surface);
            }
        }
    }
    let (s0, s1) = (surfaces.get(&pair.0)?, surfaces.get(&pair.1)?);
    let (q0, q1) = (surfaces.get(&across[0])?, surfaces.get(&across[1])?);
    let step = 1.0e-3;
    let direction_on = |surface: &SharedSurface,
                        uv: [f64; 2],
                        inward: [f64; 2],
                        origin: Point3,
                        tangent: truck_base::cgmath64::Vector3|
     -> Option<truck_base::cgmath64::Vector3> {
        let probe = surface.subs(uv[0] + step * inward[0], uv[1] + step * inward[1]);
        let d = probe - origin;
        let d = d - tangent * d.dot(tangent);
        let length = d.magnitude();
        (length.is_finite() && length > 1.0e-12).then(|| d / length)
    };
    // The uv on a face across of a model point: verified to 1e-6 mm AND on
    // the edge's own uv segment (1e-6 in uv). A search can land on a second
    // uv of the same point off the segment, where the inward step points the
    // wrong way (airbox m000 edge 6: two stations read 180 degrees off).
    // Hinted from the previous station first, then from 11 segment points.
    let invert = |surface: &SharedSurface,
                  (a, b, _): ([f64; 2], [f64; 2], [f64; 2]),
                  target: Point3,
                  previous: Option<[f64; 2]>|
     -> Option<[f64; 2]> {
        let accept = |hint: (f64, f64)| -> Option<[f64; 2]> {
            let (u, v) = surface.search_nearest_parameter(target, Some(hint), 30)?;
            let on_point = (surface.subs(u, v) - target).magnitude() <= 1.0e-6;
            let on_segment = point_segment_gap_uv([u, v], a, b) <= 1.0e-6;
            (on_point && on_segment).then_some([u, v])
        };
        if let Some(found) = previous.and_then(|p| accept((p[0], p[1]))) {
            return Some(found);
        }
        (0..=10).find_map(|k| {
            let s = k as f64 / 10.0;
            accept((a[0] + s * (b[0] - a[0]), a[1] + s * (b[1] - a[1])))
        })
    };
    // The four-face outcome at one point of E: `uv_a`, `uv_b` are the point
    // on the two arc faces, `hints` the previous uvs on the faces across.
    let evaluate = |origin: Point3,
                    tangent: truck_base::cgmath64::Vector3,
                    uv_a: [f64; 2],
                    uv_b: [f64; 2],
                    hints: &mut [Option<[f64; 2]>; 2],
                    trace: Option<usize>|
     -> Option<SharedEdgeStation> {
        let mut dirs = Vec::with_capacity(4);
        for (side, (face, uv)) in [(pair.0, uv_a), (pair.1, uv_b)].into_iter().enumerate() {
            let surface = if side == 0 { s0 } else { s1 };
            let leaf = leaves.get(face.0)?;
            let points = if side == 0 { left } else { right };
            let (_, _, _, inward) = border_segment_at(leaf, face, uv)
                .or_else(|| border_segment_at(leaf, face, points[mid]))?;
            dirs.push((side, direction_on(surface, uv, inward, origin, tangent)?));
            let q = if side == 0 { q0 } else { q1 };
            let found = invert(q, across_segment[side], origin, hints[side])?;
            hints[side] = Some(found);
            dirs.push((
                side,
                direction_on(q, found, across_segment[side].2, origin, tangent)?,
            ));
        }
        let e1 = dirs[0].1;
        let e2 = tangent.cross(e1);
        let mut angles: Vec<(f64, usize)> = dirs
            .iter()
            .map(|(side, d)| (d.dot(e2).atan2(d.dot(e1)), *side))
            .collect();
        angles.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gap_min = (0..4)
            .map(|k| {
                let next = if k == 3 {
                    angles[0].0 + std::f64::consts::TAU
                } else {
                    angles[k + 1].0
                };
                next - angles[k].0
            })
            .fold(f64::INFINITY, f64::min);
        let alternates = (0..4).all(|k| angles[k].1 != angles[(k + 1) % 4].1);
        if let Some(index) = trace {
            if super::diag::face("LOOK_BB_ANGLES", pair.0 .0, pair.0 .1)
                && super::diag::face("LOOK_BB_ANGLES", pair.1 .0, pair.1 .1)
            {
                let raw: Vec<(usize, f64)> = dirs
                    .iter()
                    .map(|(side, d)| (*side, d.dot(e2).atan2(d.dot(e1)).to_degrees()))
                    .collect();
                eprintln!("BBANGLE {pair:?} i={index} [A,QA,B,QB]={raw:.4?} gap_min={gap_min:.3e} alt={alternates}");
            }
        }
        if !(gap_min > 1.0e-6) {
            return Some(SharedEdgeStation::Ambiguous);
        }
        Some(if alternates {
            SharedEdgeStation::Cross
        } else {
            SharedEdgeStation::Touch
        })
    };
    let tangent_at = |i: usize, j: usize| -> Option<truck_base::cgmath64::Vector3> {
        let (p, q) = (canonical[i], canonical[j]);
        let t = truck_base::cgmath64::Vector3::new(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
        let length = t.magnitude();
        (length > 0.0).then(|| t / length)
    };
    let mut hints: [Option<[f64; 2]>; 2] = [None, None];
    let mut stations = vec![SharedEdgeStation::Ambiguous; count];
    for index in 0..count {
        let station = (|| -> Option<SharedEdgeStation> {
            let tangent = tangent_at(index.saturating_sub(1), (index + 1).min(count - 1))?;
            let c = canonical[index];
            let origin = Point3::new(c[0], c[1], c[2]);
            evaluate(
                origin,
                tangent,
                left[index],
                right[index],
                &mut hints,
                Some(index),
            )
        })();
        stations[index] = station.unwrap_or(SharedEdgeStation::Ambiguous);
    }
    // Switch points: between two consecutive decided interior stations that
    // disagree, the point of E where the outcome changes, by bisection along
    // the arc face A's border uv (a point of E exactly). The face B uv is its
    // verified inversion on B's own border segment.
    let mut switches: Vec<SharedEdgeSwitch> = Vec::new();
    let leaf_b = leaves.get(pair.1 .0)?;
    for index in 1..count.saturating_sub(2) {
        let (here, there) = (stations[index], stations[index + 1]);
        if here == SharedEdgeStation::Ambiguous
            || there == SharedEdgeStation::Ambiguous
            || here == there
        {
            continue;
        }
        let found = (|| -> Option<SharedEdgeSwitch> {
            let tangent = tangent_at(index, index + 1)?;
            let (_, ba, bb, _) = border_segment_at(leaf_b, pair.1, right[index])?;
            let mut local = hints;
            let (mut lo, mut hi) = (0.0f64, 1.0f64);
            let mut best: Option<(Point3, [f64; 2], [f64; 2], [Option<[f64; 2]>; 2])> = None;
            for _ in 0..42 {
                let t = 0.5 * (lo + hi);
                let uv_a = [
                    left[index][0] + t * (left[index + 1][0] - left[index][0]),
                    left[index][1] + t * (left[index + 1][1] - left[index][1]),
                ];
                let origin = s0.subs(uv_a[0], uv_a[1]);
                let hint_b = [
                    right[index][0] + t * (right[index + 1][0] - right[index][0]),
                    right[index][1] + t * (right[index + 1][1] - right[index][1]),
                ];
                let uv_b = invert(s1, (ba, bb, [0.0; 2]), origin, Some(hint_b))?;
                let outcome = evaluate(origin, tangent, uv_a, uv_b, &mut local, None)?;
                if outcome == SharedEdgeStation::Ambiguous {
                    break;
                }
                if outcome == here {
                    lo = t;
                } else {
                    hi = t;
                }
                best = Some((origin, uv_a, uv_b, local));
            }
            let (origin, uv_a, uv_b, across_uv) = best?;
            Some(SharedEdgeSwitch {
                station: index,
                model: [origin.x, origin.y, origin.z],
                uv: [uv_a, uv_b, across_uv[0]?, across_uv[1]?],
            })
        })();
        super::witness::event_if("cover", "shared_edge_switch_unresolved", found.is_none()); // @witness(cover.shared_edge_switch_unresolved)
        if let Some(switch) = found {
            switches.push(switch);
        }
    }
    Some((stations, across, switches))
}

/// The uv on segment [a, b] of a face whose image is `target`: 65 samples
/// along the segment, then golden section; verified to 1e-6 mm.
fn invert_on_uv_segment(
    surface: &SharedSurface,
    a: [f64; 2],
    b: [f64; 2],
    target: [f64; 3],
) -> Option<[f64; 2]> {
    let at = |t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
    let gap = |t: f64| {
        let uv = at(t);
        let p = surface.subs(uv[0], uv[1]);
        (p.x - target[0]).powi(2) + (p.y - target[1]).powi(2) + (p.z - target[2]).powi(2)
    };
    let samples = 64usize;
    let step = 1.0 / samples as f64;
    let best = super::incidence::first_least_sample(samples, gap);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    (lo, hi) = super::incidence::golden_section(lo, hi, 90, &gap);
    let t = 0.5 * (lo + hi);
    (gap(t).sqrt() <= 1.0e-6).then(|| at(t))
}

/// Position of a model point along a polyline: (arc length to its nearest
/// point, distance to it).
fn polyline_position(points: &[[f64; 3]], p: [f64; 3]) -> Option<(f64, f64)> {
    let mut best: Option<(f64, f64)> = None;
    let mut walked = 0.0;
    for w in points.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
        let length2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let length = length2.sqrt();
        let r = [p[0] - w[0][0], p[1] - w[0][1], p[2] - w[0][2]];
        let t = if length2 > 0.0 {
            ((r[0] * d[0] + r[1] * d[1] + r[2] * d[2]) / length2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let gap =
            ((r[0] - t * d[0]).powi(2) + (r[1] - t * d[1]).powi(2) + (r[2] - t * d[2]).powi(2))
                .sqrt();
        if best.is_none_or(|(_, g)| gap < g) {
            best = Some((walked + t * length, gap));
        }
        walked += length;
    }
    best
}

/// A boundary 1-cell from `a` to `b` on a face with shared-edge stretches:
/// the other leaf whose bit it flips, when both ends lie on one stretch
/// (1e-3 mm: the stretch is a polyline of exact points, its chords sag) and
/// every decided station strictly inside the cell's span (the corner
/// stations excluded; the nearest interior station when none falls inside)
/// is a crossing. Any touching station there, on any stretch, means no flip.
fn shared_edge_flip(
    stretches: &[super::identity_table::SharedEdgeStretch],
    a: [f64; 3],
    b: [f64; 3],
) -> Option<usize> {
    // The run predicate's chord tolerance (`incidence::SAMPLE_SAG`,
    // never tighter than the band at the ends), not a constant of its own.
    let on_stretch = super::incidence::SAMPLE_SAG.max(super::incidence::band_between(a, b));
    let (mut crossing, mut touching) = (None, false);
    for stretch in stretches {
        let count = stretch.points.len();
        if count < 3 || stretch.cross.len() != count {
            continue;
        }
        let (Some((sa, ga)), Some((sb, gb))) = (
            polyline_position(&stretch.points, a),
            polyline_position(&stretch.points, b),
        ) else {
            continue;
        };
        if ga > on_stretch || gb > on_stretch || (sa - sb).abs() <= 1.0e-9 {
            continue;
        }
        let (lo, hi) = (sa.min(sb), sa.max(sb));
        let mut station_s = Vec::with_capacity(count);
        let mut walked = 0.0;
        for (index, point) in stretch.points.iter().enumerate() {
            if index > 0 {
                let q = stretch.points[index - 1];
                walked += ((point[0] - q[0]).powi(2)
                    + (point[1] - q[1]).powi(2)
                    + (point[2] - q[2]).powi(2))
                .sqrt();
            }
            station_s.push(walked);
        }
        let mut inside: Vec<Option<bool>> = (1..count - 1)
            .filter(|&i| station_s[i] > lo + 1.0e-9 && station_s[i] < hi - 1.0e-9)
            .map(|i| stretch.cross[i])
            .collect();
        if inside.is_empty() {
            let mid = 0.5 * (lo + hi);
            if let Some(i) = (1..count - 1).min_by(|&i, &j| {
                (station_s[i] - mid)
                    .abs()
                    .total_cmp(&(station_s[j] - mid).abs())
            }) {
                inside.push(stretch.cross[i]);
            }
        }
        if inside.iter().any(|c| *c == Some(false)) {
            touching = true;
        } else if inside.iter().any(|c| *c == Some(true)) {
            crossing = Some(stretch.other_leaf);
        }
    }
    super::witness::event_if(
        "cover",
        "shared_edge_cell_mixed",
        touching && crossing.is_some(),
    ); // @witness(cover.shared_edge_cell_mixed)
    if touching {
        None
    } else {
        crossing
    }
}

#[allow(clippy::too_many_arguments)]
/// Per face of the other leaf: the boundary 1-cells (unordered identity
/// pairs) along an authored edge E that the host's chords split, with the
/// host leaf. E is where the other leaf crosses the host, so these 1-cells
/// flip the host-leaf side bit on that face too.
pub(super) type EdgeTraceCells = BTreeMap<(usize, u32), BTreeMap<(u64, u64), usize>>;

fn trace_face_arcs(
    leaves: &[LeafSolid],
    surfaces: &mut BTreeMap<(usize, u32), SharedSurface>,
    trace: &super::float_trace::TraceOutcome,
    tau_in: f64,
    conformity: &mut SeedConformity,
    edge_traces: &mut EdgeTraceCells,
    table: &mut super::identity_table::IdentityTable,
) -> BTreeMap<(usize, u32), Vec<FaceArc>> {
    // The one identity table of this evaluation (built by the caller), with
    // its one owned-uv table: the trace and the overlay share both.
    let (seed_ids, seed_models, rep_of, members) = (
        table.ids.clone(),
        table.models.clone(),
        table.rep_of.clone(),
        table.members.clone(),
    );
    // The frozen split lists and the one incidence instance (P2): read-only
    // here, so a snapshot keeps them clear of the table's mutable uses.
    // Section times of the cover's main arc loop (PASSTIME main:<name>
    // under LOOK_TABLE_TIMING; timed records in the decision log).
    let main_timing = super::diag::on("LOOK_TABLE_TIMING");
    let main_clock = std::cell::Cell::new(std::time::Instant::now());
    let main_lap = |name: &'static str| {
        let started = main_clock.get();
        if main_timing {
            eprintln!(
                "PASSTIME main:{name} {:.1} ms",
                started.elapsed().as_secs_f64() * 1e3
            );
        }
        super::dlog::timed("time", "cover_main", started)
            .text(|| name.to_string())
            .emit();
        main_clock.set(std::time::Instant::now());
    };
    if super::diag::on("LOOK_TABLE_TIMING") {
        eprintln!("PASSTIME enter_trace_face_arcs 0 ms");
    }
    let edge_lists = table.edge_lists.clone();
    let incidence_authority = table.incidence.clone();
    // Faces the plane overlay plans draw their coplanar edges themselves
    // until the overlay reads the table too (P2 step 4); two producers of
    // one curve on one face disagree on its vertices (gridshell capcut, the
    // cutter's x = L face: R6).
    let overlay_faces: BTreeSet<(usize, u32)> = table
        .overlay
        .as_ref()
        .map(|plan| plan.faces.clone())
        .unwrap_or_default();
    let mut corner_cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    // A local copy of the accepted placements: endpoint settling reads it
    // while the same pass records its own observations on the table.
    let owned = table.realizations.clone();
    let mut truncated = truncate_unmatched_at_seeds(&trace.arcs, &trace.seeds, Some(&seed_ids));
    collapse_stub_marches(&mut truncated);
    let trace_arcs: &[super::float_trace::TraceArc] = &truncated;
    let anchors = super::sliver_cell::seeded_anchors(trace_arcs);
    let mut kept_by_endpoints: BTreeMap<
        (
            (super::float_trace::FaceKey, super::float_trace::FaceKey),
            u64,
            u64,
        ),
        Vec<usize>,
    > = BTreeMap::new();
    let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
    // Edge-coincident arcs. An arc whose points on one face all lie on one
    // side of that face's unit square follows an authored edge E that lies
    // on the other (host) face. E is a single straight segment of its leaf
    // (an untouched face is its corner loop), so the arc carries only its two
    // end seeds: on the host it is the chord E, and on the face along E it
    // splits nothing but the edge at its ends. E bounds two faces of its
    // leaf and each traced the same curve, so the host takes the chord once
    // per (host face, end identities); every edge-side face takes its own.
    let mut host_chords: BTreeSet<((usize, u32), u64, u64)> = BTreeSet::new();
    // Per chord key: the host arc to add, and every edge-side face along E
    // with its (edge-side) points; decided after all arcs are seen.
    struct PendingChord {
        host: (usize, u32),
        arc: FaceArc,
        host_mid: [f64; 2],
        edge_faces: Vec<((usize, u32), Vec<[f64; 2]>)>,
    }
    let mut pending_chords: BTreeMap<((usize, u32), u64, u64), PendingChord> = BTreeMap::new();
    // Switch points on shared edges (see `shared_edge_stations`): the four
    // faces, the two leaves' edges, the point. Resolved after every arc is
    // placed, below.
    let mut shared_switches: Vec<(
        [(usize, u32); 4],
        [(usize, usize, usize); 2],
        SharedEdgeSwitch,
    )> = Vec::new();
    // Exact curved edge chords are the default (owner, 2026-11-21: the more
    // correct representation wins); LOOK_NO_CURVED_CHORD=1 restores the chord.
    let curved_chord = !crate::boolean::diag::on("LOOK_NO_CURVED_CHORD");
    let square_side = |points: &[[f64; 2]]| -> Option<usize> {
        let on = |point: &[f64; 2], side: usize| match side {
            0 => point[0].abs() <= 1.0e-9,
            1 => (point[0] - 1.0).abs() <= 1.0e-9,
            2 => point[1].abs() <= 1.0e-9,
            _ => (point[1] - 1.0).abs() <= 1.0e-9,
        };
        if points.len() < 2 {
            return None;
        }
        (0..4).find(|&side| points.iter().all(|point| on(point, side)))
    };
    // The same run along a border edge that is not a side of the unit square
    // (a fan triangle's rim chord runs diagonally in its parameters): every
    // point lies within 1e-9 in uv of one authored loop segment. Returns the
    // authored edge and the unit uv direction into the face from it. Used
    // only where `square_side` finds no side.
    // P2 switch, fact I2 (opt-in LOOK_INCIDENCE_I2=1): when the 1e-9 uv test
    // misses, the incidence authority decides in 3D whether the run lies
    // along a loop segment's edge (every point within the edge's band of its
    // exact curve, parameter monotone). Marched uv drifts 1e-8..1e-4 off the
    // side (P2-I6 census d3_only) and the uv test cannot see it.
    let i2_on = crate::boolean::diag::on("LOOK_INCIDENCE_I2");
    let chord_on = !crate::boolean::diag::on("LOOK_NO_INCIDENCE_CHORD");
    let incidence_i2 = (i2_on || chord_on).then(|| table.incidence.clone());
    let border_run =
        |face: (usize, u32), points: &[[f64; 2]]| -> Option<((usize, usize, usize), [f64; 2])> {
            if points.len() < 2 {
                return None;
            }
            let leaf = leaves.get(face.0)?;
            let loop_ = leaf
                .boundary()
                .faces()
                .get(face.1 as usize)?
                .loop_()
                .to_vec();
            let loop_uv = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
            let count = loop_.len();
            if count < 3 || loop_uv.len() != count {
                return None;
            }
            let centre = loop_uv.iter().fold([0.0, 0.0], |sum, uv| {
                [sum[0] + uv[0] / count as f64, sum[1] + uv[1] / count as f64]
            });
            (0..count).find_map(|index| {
                let next = (index + 1) % count;
                let (a, b) = (*loop_uv.get(index)?, *loop_uv.get(next)?);
                if !points
                    .iter()
                    .all(|point| point_segment_gap_uv(*point, a, b) <= 1.0e-9)
                    && !incidence_i2
                        .as_ref()
                        .filter(|_| i2_on)
                        .is_some_and(|incidence| {
                            incidence.run_along(
                                face,
                                super::incidence::EdgeKey::new(face.0, loop_[index], loop_[next]),
                                points,
                            )
                        })
                {
                    return None;
                }
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length = (dx * dx + dy * dy).sqrt();
                if !(length > 0.0) {
                    return None;
                }
                let mut inward = [-dy / length, dx / length];
                let mid = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
                if (centre[0] - mid[0]) * inward[0] + (centre[1] - mid[1]) * inward[1] < 0.0 {
                    inward = [-inward[0], -inward[1]];
                }
                let (lo, hi) = (loop_[index], loop_[next]);
                Some(((face.0, lo.min(hi), lo.max(hi)), inward))
            })
        };
    let on_border = |face: (usize, u32), points: &[[f64; 2]]| {
        square_side(points).is_some() || border_run(face, points).is_some()
    };
    // LOOK_ARC_DUMP=<ordinals or leaf:face list>: every selected trace arc
    // with its seeds, stop reason and points, and its fate here (which
    // rule dropped it, or where it went).
    let arc_fate = |ordinal: usize, arc: &super::float_trace::TraceArc, fate: &str| {
        if super::diag::number("LOOK_ARC_DUMP", ordinal as u64)
            || super::diag::face("LOOK_ARC_DUMP", arc.pair.0 .0, arc.pair.0 .1)
            || super::diag::face("LOOK_ARC_DUMP", arc.pair.1 .0, arc.pair.1 .1)
        {
            eprintln!(
                "ARCDUMP {ordinal} fate={fate} pair={:?} start={:?} end={:?} closed={} unmatched={} stop={} L={:?} R={:?}",
                arc.pair, arc.start, arc.end, arc.closed, arc.unmatched, arc.stop, arc.left_points, arc.right_points
            );
        }
    };
    // Identity by construction: a host face H traced against a partner P that
    // is coplanar with a face G of H's own leaf, G sharing an authored edge E
    // with H, meets P exactly along E (H's plane-section by G's plane). The
    // arc is H's border E, not a cut; P's side is the coplanar imprint chord
    // (drivetrain m014: leaf 3's cap against leaf 2's wall facets, coplanar
    // with leaf 3's own facets, marched 0.17 mm inside the rim by chord sag).
    let coplanar_tags = if !crate::boolean::diag::on("LOOK_NO_COPLANAR_EDGE_DROP") {
        coplanar_face_pairs(leaves)
    } else {
        BTreeSet::new()
    };
    let mut face_neighbours: BTreeMap<(usize, u32), BTreeSet<u32>> = BTreeMap::new();
    if !coplanar_tags.is_empty() {
        for (leaf_index, leaf) in leaves.iter().enumerate() {
            let mut by_edge: BTreeMap<(usize, usize), Vec<u32>> = BTreeMap::new();
            for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
                let loop_ = face.loop_();
                for i in 0..loop_.len() {
                    let (a, b) = (loop_[i], loop_[(i + 1) % loop_.len()]);
                    by_edge
                        .entry((a.min(b), a.max(b)))
                        .or_default()
                        .push(face_index as u32);
                }
            }
            for faces in by_edge.values() {
                for &f in faces {
                    for &g in faces {
                        if f != g {
                            face_neighbours
                                .entry((leaf_index, f))
                                .or_default()
                                .insert(g);
                        }
                    }
                }
            }
        }
    }
    let planar_face = |face: (usize, u32)| -> bool {
        let Some(leaf) = leaves.get(face.0) else {
            return false;
        };
        let vertices = leaf.boundary().vertices();
        let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
            return false;
        };
        let points: Vec<[f64; 3]> = authored
            .loop_()
            .iter()
            .filter_map(|&v| vertices.get(v).copied())
            .collect();
        if points.len() < 3 {
            return false;
        }
        let mut n = [0.0f64; 3];
        let mut extent = 1.0f64;
        for i in 0..points.len() {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
            extent = extent.max(a[0].abs()).max(a[1].abs()).max(a[2].abs());
        }
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !(len > 0.0) {
            return false;
        }
        let n = [n[0] / len, n[1] / len, n[2] / len];
        let d = n[0] * points[0][0] + n[1] * points[0][1] + n[2] * points[0][2];
        points
            .iter()
            .all(|p| (n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d).abs() <= 1.0e-9 * extent)
            && super::support_audit::net_on_plane(leaves, face, n, d)
    };
    let on_own_edge = |host: (usize, u32), partner: (usize, u32)| {
        planar_face(host)
            && face_neighbours.get(&host).is_some_and(|neighbours| {
                neighbours.iter().any(|&g| {
                    let g = (host.0, g);
                    coplanar_tags.contains(&(g.min(partner), g.max(partner)))
                })
            })
    };
    // A CURVED host meets the partner's plane along its own edge E when E is
    // shared with a neighbour G coplanar with the partner (a loft band whose
    // end-station ring lies in another leaf's coplanar cap). The planar rule
    // above cannot see it (since faces are planar only when their net is:
    // net_on_plane, hypercar aero regressed without this); every host-uv
    // point of the arc must lie on E's uv side, so a band crossing the plane
    // elsewhere keeps its arc. `LOOK_NO_CURVED_OWN_EDGE=1` = off.
    let curved_own = !crate::boolean::diag::on("LOOK_NO_CURVED_OWN_EDGE");
    let mut loop_uv_cache: BTreeMap<(usize, u32), Option<Vec<[f64; 2]>>> = BTreeMap::new();
    let mut on_own_curved_edge =
        |host: (usize, u32), partner: (usize, u32), uv: &[[f64; 2]]| -> bool {
            if !curved_own || uv.len() < 2 {
                return false;
            }
            let Some(neighbours) = face_neighbours.get(&host) else {
                return false;
            };
            let Some(leaf) = leaves.get(host.0) else {
                return false;
            };
            let faces = leaf.boundary().faces();
            let Some(face) = faces.get(host.1 as usize) else {
                return false;
            };
            let corners = loop_uv_cache
                .entry(host)
                .or_insert_with(|| authored_loop_uv(leaf, FaceRef::new(host.0, host.1)))
                .clone();
            let Some(corners) = corners else {
                return false;
            };
            let loop_ = face.loop_();
            if corners.len() != loop_.len() {
                return false;
            }
            (0..loop_.len()).any(|i| {
                let (a, b) = (loop_[i], loop_[(i + 1) % loop_.len()]);
                let shared_with_coplanar = neighbours.iter().any(|&g| {
                    let g_loop = faces.get(g as usize).map(|f| f.loop_()).unwrap_or(&[]);
                    let n = g_loop.len();
                    (0..n).any(|k| {
                        let (x, y) = (g_loop[k], g_loop[(k + 1) % n]);
                        (x == a && y == b) || (x == b && y == a)
                    }) && {
                        let g = (host.0, g);
                        coplanar_tags.contains(&(g.min(partner), g.max(partner)))
                    }
                });
                shared_with_coplanar && {
                    let (ua, ub) = (corners[i], corners[(i + 1) % loop_.len()]);
                    uv.iter()
                        .all(|p| point_segment_gap_uv(*p, ua, ub) <= 1.0e-6)
                }
            })
        };
    // The partner's copy of an arc whose host copy is the host's own edge:
    // replaced by the coplanar imprint's exact chord when there is one.
    let mut replaceable: BTreeSet<((usize, u32), usize)> = BTreeSet::new();
    let mut imprint_bow = ImprintBow::default();
    let imprint_plan = if !crate::boolean::diag::on("LOOK_NO_COPLANAR_IMPRINT") {
        coplanar_imprint(
            leaves,
            None,
            &mut imprint_bow,
            Some(&mut *surfaces),
            Some((&*incidence_authority, &edge_lists)),
            &replaceable,
            &trace.seeds,
            &seed_ids,
            &seed_models,
            table
                .overlay
                .as_ref()
                .map(|plan| (plan, &table.realizations)),
        )
    } else {
        BTreeSet::new()
    };
    // The partner P's copy of an arc whose host H copy is H's own edge E is
    // the exact imprint chord of H's neighbour G (coplanar with P) on P,
    // when the plan resolved (P, G): the marched copy is dropped at trace
    // time, before it splits G's authored edge at marched points.
    let covered = |host: (usize, u32), partner: (usize, u32)| {
        face_neighbours.get(&host).is_some_and(|neighbours| {
            neighbours.iter().any(|&g| {
                let g = (host.0, g);
                coplanar_tags.contains(&(g.min(partner), g.max(partner)))
                    && imprint_plan.contains(&(partner, g))
            })
        })
    };
    // The names of trace exits that kept a fresh name (no seed within
    // the band); only these are joined after rule B (`arc_end_join_late`).
    main_lap("setup");
    // Section totals inside the arc loop (PASSTIME arcs:<name>, with
    // LOOK_TABLE_TIMING). A tick names the section that starts there and
    // charges the time since the previous tick to the section that was
    // running, so an arc that leaves the loop early charges its section.
    let arc_clock = std::cell::Cell::new(std::time::Instant::now());
    let arc_section: std::cell::Cell<&'static str> = std::cell::Cell::new("before_loop");
    let arc_sections: std::cell::RefCell<Vec<(&'static str, f64)>> =
        std::cell::RefCell::new(Vec::new());
    let arc_tick = |name: &'static str| {
        if !main_timing {
            return;
        }
        let now = std::time::Instant::now();
        let spent = now.duration_since(arc_clock.get()).as_secs_f64() * 1e3;
        arc_clock.set(now);
        let name = arc_section.replace(name);
        let mut sections = arc_sections.borrow_mut();
        match sections.iter_mut().find(|(known, _)| *known == name) {
            Some(entry) => entry.1 += spent,
            None => sections.push((name, spent)),
        }
    };
    // (comparisons, sum of La x Lb over both charts, comparisons within
    // the bound) of the coincident-seed retrace check.
    let retrace_cost: std::cell::Cell<(u64, u64, u64)> = std::cell::Cell::new((0, 0, 0));
    let mut fresh_exit_ids: BTreeSet<u64> = BTreeSet::new();
    for (ordinal, arc) in trace_arcs.iter().enumerate() {
        arc_tick("checks");
        // An arc a resolution-aware contraction removed: both copies go.
        if table.dropped_arcs.contains(&ordinal) {
            super::witness::event("resolution", "arc_dropped_by_contraction"); // @witness(resolution.arc_dropped_by_contraction)
            arc_fate(ordinal, arc, "dropped:contracted");
            continue;
        }
        if arc.left_points.len() != arc.right_points.len() {
            arc_fate(ordinal, arc, "skipped:point_count_mismatch");
            continue;
        }
        // Only the host's copy is its border; the partner's copy is a cut.
        let (planar_left, planar_right) = (
            on_own_edge(arc.pair.0, arc.pair.1),
            on_own_edge(arc.pair.1, arc.pair.0),
        );
        // The curved rule only contributes to a FULL drop (both copies go:
        // each is its face's own edge or covered by the imprint; hypercar
        // aero's straight edge on band 0:25). A curved own copy whose partner
        // copy survives is left to the edge-chord path, which also splits
        // the edge-side face at the kept copy's points (dropping it alone
        // left body's rear-station cells unpaired).
        let (curved_left, curved_right) = (
            on_own_curved_edge(arc.pair.0, arc.pair.1, &arc.left_points),
            on_own_curved_edge(arc.pair.1, arc.pair.0, &arc.right_points),
        );
        let drops = |own_left: bool, own_right: bool| {
            (
                own_left || (own_right && covered(arc.pair.1, arc.pair.0)),
                own_right || (own_left && covered(arc.pair.0, arc.pair.1)),
            )
        };
        let (planar_drop_left, planar_drop_right) = drops(planar_left, planar_right);
        let (curved_drop_left, curved_drop_right) =
            drops(planar_left || curved_left, planar_right || curved_right);
        let (drop_left, drop_right) = if curved_drop_left && curved_drop_right {
            (true, true)
        } else {
            (planar_drop_left, planar_drop_right)
        };
        super::witness::event_if(
            "cover",
            "curved_own_edge_arc",
            drop_left && drop_right && !(planar_drop_left && planar_drop_right),
        ); // @witness(cover.curved_own_edge_arc)
        if drop_left && drop_right {
            super::witness::event("cover", "coplanar_edge_arc_dropped"); // @witness(cover.coplanar_edge_arc_dropped)
            arc_fate(ordinal, arc, "dropped:coplanar_own_edge");
            continue;
        }
        super::witness::event_if(
            "cover",
            "coplanar_edge_copy_dropped",
            drop_left || drop_right,
        ); // @witness(cover.coplanar_edge_copy_dropped)
        arc_tick("retrace");
        if let Some(drop) = super::sliver_cell::retrace_drop(arc, trace_arcs, &anchors) {
            super::witness::event_by("cover", "retrace_dropped", 1); // @witness(cover.retrace_dropped)
            super::witness::margin(
                "cover.retrace_dropped",
                drop.largest_distance,
                super::sliver_cell::RETRACE_UV_BOUND,
            );
            arc_fate(ordinal, arc, "dropped:retrace");
            continue;
        }
        if let Some(ratio) = unmatched_retrace(ordinal, arc, trace_arcs, &anchors) {
            super::witness::event_by("cover", "unmatched_retrace_dropped", 1); // @witness(cover.unmatched_retrace_dropped)
            super::witness::margin(
                "cover.unmatched_retrace_dropped",
                ratio,
                INTERIOR_RETRACE_RATIO,
            );
            arc_fate(ordinal, arc, "dropped:unmatched_retrace");
            continue;
        }
        if let Some(ratio) = interior_retrace(ordinal, arc, trace_arcs, &anchors) {
            super::witness::event_by("cover", "interior_retrace_dropped", 1); // @witness(cover.interior_retrace_dropped)
            super::witness::margin(
                "cover.interior_retrace_dropped",
                ratio,
                INTERIOR_RETRACE_RATIO,
            );
            arc_fate(ordinal, arc, "dropped:interior_retrace");
            continue;
        }
        if folded_retrace(ordinal, arc, trace_arcs) {
            super::witness::event_by("cover", "folded_retrace_dropped", 1); // @witness(cover.folded_retrace_dropped)
            arc_fate(ordinal, arc, "dropped:folded_retrace");
            continue;
        }
        if let Some(ratio) = unseeded_retrace(ordinal, arc, trace_arcs) {
            super::witness::event_by("cover", "unseeded_retrace_dropped", 1); // @witness(cover.unseeded_retrace_dropped)
            super::witness::margin(
                "cover.unseeded_retrace_dropped",
                ratio,
                INTERIOR_RETRACE_RATIO,
            );
            arc_fate(ordinal, arc, "dropped:unseeded_retrace");
            continue;
        }
        arc_tick("endpoint_dup_check");
        // Two seeds at one model point (an edge of A crossing an edge of B)
        // are two SeedIds with one canonical identity; the tracer consumes
        // each, so the curve between them is marched twice. Keep the first
        // arc per (pair, endpoint identities) and drop a later one that
        // follows it within the chord-sag ratio on both faces.
        let endpoints = match (arc.start, arc.end) {
            (Some(start), Some(end)) if !arc.closed && !arc.unmatched => {
                match (seed_ids.get(&start), seed_ids.get(&end)) {
                    (Some(&a), Some(&b)) => Some((arc.pair, a.min(b), a.max(b))),
                    _ => None,
                }
            }
            _ => None,
        };
        if super::diag::number("LOOK_RETRACE_TRACE", ordinal as u64) {
            let show = |seed: Option<super::float_trace::SeedId>| {
                seed.map(|seed| {
                    (
                        format!("{:?}", seed.key()),
                        seed_ids.get(&seed).map(|id| format!("{id:#x}")),
                        seed_models.get(&seed).copied(),
                    )
                })
            };
            eprintln!(
                "RETRACE arc={ordinal} pair={:?} start={:?} end={:?}",
                arc.pair,
                show(arc.start),
                show(arc.end)
            );
        }
        if let Some(key) = endpoints {
            let duplicate = kept_by_endpoints.get(&key).and_then(|kept: &Vec<usize>| {
                kept.iter().find_map(|&index| {
                    let anchored = trace_arcs.get(index)?;
                    let traced = super::diag::number("LOOK_RETRACE_TRACE", ordinal as u64);
                    let either = !crate::boolean::diag::on("LOOK_NO_RETRACE_EITHER");
                    if either && !traced {
                        if main_timing {
                            let mut cost = retrace_cost.get();
                            cost.0 += 1;
                            cost.1 += (arc.left_points.len() * anchored.left_points.len()
                                + arc.right_points.len() * anchored.right_points.len())
                                as u64;
                            retrace_cost.set(cost);
                        }
                        // One chart within the bound decides; a side above it
                        // cannot be the minimum, so it stops early.
                        let left = chord_ratio_up_to(
                            &arc.left_points,
                            &anchored.left_points,
                            INTERIOR_RETRACE_RATIO,
                        )?;
                        let right = chord_ratio_up_to(
                            &arc.right_points,
                            &anchored.right_points,
                            INTERIOR_RETRACE_RATIO,
                        )?;
                        if main_timing && (left.is_ok() || right.is_ok()) {
                            let mut cost = retrace_cost.get();
                            cost.2 += 1;
                            retrace_cost.set(cost);
                        }
                        return match (left, right) {
                            (Ok(left), Ok(right)) => Some(left.min(right)),
                            (Ok(one), Err(())) | (Err(()), Ok(one)) => Some(one),
                            (Err(()), Err(())) => None,
                        };
                    }
                    let left = chord_ratio(&arc.left_points, &anchored.left_points)?;
                    let right = chord_ratio(&arc.right_points, &anchored.right_points)?;
                    // Both copies are the same 3D points on both faces; the
                    // ratio is chart-relative (a wide planar chart makes the
                    // marched steps tiny in uv, inflating it: gridshell
                    // capcut_bare band 1.3e-2 vs plane 2.0e-1). Two different
                    // curves between the same seeds (halves of a loop) differ
                    // on BOTH charts, so one chart agreeing suffices.
                    // `LOOK_NO_RETRACE_EITHER=1` = old (both charts).
                    let ratio = if !crate::boolean::diag::on("LOOK_NO_RETRACE_EITHER") {
                        left.min(right)
                    } else {
                        left.max(right)
                    };
                    if super::diag::number("LOOK_RETRACE_TRACE", ordinal as u64) {
                        eprintln!("RETRACE arc={ordinal} vs {index}: left={left:.3e} right={right:.3e} bound={INTERIOR_RETRACE_RATIO:e}");
                    }
                    (ratio <= INTERIOR_RETRACE_RATIO).then_some(ratio)
                })
            });
            if let Some(ratio) = duplicate {
                super::witness::event_by("cover", "coincident_seed_retrace_dropped", 1); // @witness(cover.coincident_seed_retrace_dropped)
                super::witness::margin(
                    "cover.coincident_seed_retrace_dropped",
                    ratio,
                    INTERIOR_RETRACE_RATIO,
                );
                arc_fate(ordinal, arc, "dropped:coincident_seed_retrace");
                continue;
            }
            kept_by_endpoints.entry(key).or_default().push(ordinal);
        }
        arc_tick("surface_cache");
        let left_key = arc.pair.0;
        for key in [arc.pair.0, arc.pair.1] {
            if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
                // @allow(R2-if-let-drop): surface cache entry build is not a drop; the pair outcome carries the typed residual
                if let Some(leaf) = leaves.get(key.0) {
                    // @allow(R2-if-let-drop): the surface cache is optional; a missing leaf leaves the trace outcome typed
                    if let Ok(face) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                        // @allow(R2-if-let-drop): a non-rational face has no surface; the trace outcome carries the typed residual
                        slot.insert(face.surface);
                    }
                }
            }
        }
        arc_tick("settle_snap");
        let mut left_points = arc.left_points.clone();
        let mut right_points = arc.right_points.clone();
        if let Some(start) = arc.start {
            if let Some(first) = left_points.first_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.0,
                    start,
                    first,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.0,
                        start,
                        first,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
            if let Some(first) = right_points.first_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.1,
                    start,
                    first,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.1,
                        start,
                        first,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
        }
        if let Some(end) = arc.end {
            if let Some(last) = left_points.last_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.0,
                    end,
                    last,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.0,
                        end,
                        last,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
            if let Some(last) = right_points.last_mut() {
                if !super::seed_uv::settle_seed_endpoint(
                    arc.pair.1,
                    end,
                    last,
                    &seed_ids,
                    &owned,
                    &seed_models,
                    surfaces,
                    conformity,
                ) {
                    snap_arc_endpoint(
                        leaves,
                        arc.pair.1,
                        end,
                        last,
                        &trace.seeds,
                        &rep_of,
                        &members,
                        &mut corner_cache,
                        conformity,
                    );
                }
            }
        }
        arc_tick("observe");
        // Observe the endpoint placements this producer actually saw, on each
        // face, against the class canonical point. An observation never
        // changes which parameter the consumers use; it keeps the measured
        // residual and provenance for the endpoint-realization migration.
        for (endpoint, first) in [(arc.start, true), (arc.end, false)] {
            let Some(seed) = endpoint else {
                continue;
            };
            let Some(&identity) = seed_ids.get(&seed) else {
                continue;
            };
            let Some(&canonical) = seed_models.get(&seed) else {
                continue;
            };
            for (face, points) in [
                (arc.pair.0, &arc.left_points),
                (arc.pair.1, &arc.right_points),
            ] {
                let Some(surface) = surfaces.get(&face) else {
                    continue;
                };
                let raw = if first { points.first() } else { points.last() };
                let Some(&raw) = raw else {
                    continue;
                };
                if let Some(record) = table.realizations.realize(
                    raw,
                    canonical,
                    Some(surface),
                    None,
                    super::realization::RealizationSource::TraceMarched,
                    Some((seed.edge_leaf, seed.edge_lo, seed.edge_hi)),
                    false,
                ) {
                    table.realizations.observe(identity, face, record);
                }
            }
        }
        arc_tick("canonical_ids");
        let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(left_points.len());
        if let Some(surface) = surfaces.get(&left_key) {
            // @allow(R2-if-let-drop): the surface cache is a lookup; a missing entry means no arc can be traced, recorded by the trace
            for uv in &left_points {
                let point = surface.subs(uv[0], uv[1]);
                canonical.push([point.x, point.y, point.z]);
            }
        }
        if canonical.len() != left_points.len()
            || !canonical
                .iter()
                .all(|point| point.iter().all(|value| value.is_finite()))
        {
            arc_fate(ordinal, arc, "dropped:non_finite_canonical");
            continue;
        }
        if super::provenance::on() {
            for (seed, point) in [
                (arc.start, canonical.first().copied()),
                (arc.end, canonical.last().copied()),
            ] {
                if let (Some(seed), Some(point)) = (seed, point) {
                    if let (Some(&id), Some(model)) = (seed_ids.get(&seed), seed_models.get(&seed))
                    {
                        let gap = dist3(point, *model);
                        super::provenance::note(id, || {
                            format!(
                                "trace arc {ordinal} end on {:?}x{:?}: named by seed {:?}, the march point {gap:.3e} from the class model",
                                arc.pair.0, arc.pair.1, seed.key()
                            )
                        });
                    }
                }
            }
        }
        if let Some(start) = arc.start {
            if let (Some(model), Some(first)) = (seed_models.get(&start), canonical.first_mut()) {
                *first = *model;
            }
        }
        if let Some(end) = arc.end {
            if let (Some(model), Some(last)) = (seed_models.get(&end), canonical.last_mut()) {
                *last = *model;
            }
        }
        // One name, one position: an end that takes its class's model point
        // takes that point's uv on both faces too (projected onto each face's
        // exact surface from the march uv). The march may stop a little away
        // from the seed it was matched to, and the arrangement works in uv: two
        // uvs for one name break the chain there.
        // `LOOK_NO_END_UV_SYNC=1`: no projection.
        if !crate::boolean::diag::on("LOOK_NO_END_UV_SYNC") {
            let n = canonical.len();
            for (k, seed) in [(0usize, arc.start), (n.saturating_sub(1), arc.end)] {
                if seed.is_none() || n == 0 {
                    continue;
                }
                let model = canonical[k];
                for (face, points) in [
                    (arc.pair.0, &mut left_points),
                    (arc.pair.1, &mut right_points),
                ] {
                    let (Some(region), Some(uv)) =
                        (table.incidence.region(face), points.get(k).copied())
                    else {
                        continue;
                    };
                    let projection = region.project(model, Some(uv));
                    let band = super::incidence::SAME_POINT
                        * (1.0 + model.iter().fold(0.0f64, |m, x| m.max(x.abs())));
                    if projection.gap > band {
                        super::witness::event("cover", "end_uv_sync_unverified"); // @witness(cover.end_uv_sync_unverified)
                        continue;
                    }
                    let moved = ((projection.uv[0] - uv[0]).powi(2)
                        + (projection.uv[1] - uv[1]).powi(2))
                    .sqrt();
                    if moved > 1.0e-12 {
                        super::witness::event("cover", "end_uv_synced"); // @witness(cover.end_uv_synced)
                        if moved > 1.0e-6 {
                            super::witness::event("cover", "end_uv_synced_far");
                            // @witness(cover.end_uv_synced_far)
                        }
                        points[k] = projection.uv;
                    }
                }
            }
        }
        let length = left_points.len();
        let mut ids: Vec<u64> = (0..length)
            .map(|index| {
                if index == 0 {
                    if let Some(seed) = arc.start {
                        if let Some(identity) = seed_ids.get(&seed) {
                            return *identity;
                        }
                    }
                }
                if index + 1 == length {
                    if let Some(seed) = arc.end {
                        if let Some(identity) = seed_ids.get(&seed) {
                            return *identity;
                        }
                    }
                }
                shared_arc_identity(ordinal as u64, index as u64)
            })
            .collect();
        if arc.end.is_none()
            && !arc.unmatched
            && !arc.closed
            && matches!(arc.stop, "left_domain" | "partner_domain")
        {
            if let Some(&last) = ids.last() {
                fresh_exit_ids.insert(last);
            }
        }
        // The overlay's nodes are named points of the table's edge lists
        // (on every edge they lie on), so an arc end at a node is renamed by
        // the table (list collisions, `join_arc_ends_to_lists`), not by a
        // separate endpoint reconciler with its own claims and tolerance.
        // `LOOK_NO_W5=1`: the overlay reconciles endpoints here.
        arc_tick("overlay");
        let overlay_reconciles = super::incidence::reconcile_off(super::incidence::Reconcile::W5);
        if let Some(plan) = table.overlay.as_ref().filter(|_| overlay_reconciles) {
            for index in [0, length.saturating_sub(1)] {
                let (Some(raw_left), Some(raw_right)) =
                    (arc.left_points.get(index), arc.right_points.get(index))
                else {
                    continue;
                };
                let Some(old_id) = ids.get(index).copied() else {
                    continue;
                };
                let Some(event) = plan.reconcile_endpoint(
                    leaves,
                    surfaces,
                    arc.pair,
                    (*raw_left, *raw_right),
                    old_id,
                ) else {
                    continue;
                };
                if ids
                    .iter()
                    .enumerate()
                    .any(|(other, &id)| other != index && id == event.id)
                {
                    // One arc must not name one identity at two places.
                    continue;
                }
                super::witness::event("cover", "endpoint_event_reconciled"); // @witness(cover.endpoint_event_reconciled)
                if super::provenance::on() {
                    let (moved, new_id, pair) =
                        (dist3(canonical[index], event.point), event.id, arc.pair);
                    super::provenance::note(new_id, || {
                        format!("overlay reconcile_endpoint: trace arc {ordinal} end {index} on {:?}x{:?} renamed from {old_id:#x}, moved {moved:.3e}", pair.0, pair.1)
                    });
                    super::provenance::note(old_id, || {
                        format!(
                            "overlay reconcile_endpoint: renamed to {new_id:#x}, moved {moved:.3e}"
                        )
                    });
                }
                ids[index] = event.id;
                canonical[index] = event.point;
                left_points[index] = event.left.uv;
                right_points[index] = event.right.uv;
            }
        }
        // Which side (if exactly one) runs along its face's boundary.
        arc_tick("edge_side");
        let edge_side = match (
            on_border(arc.pair.0, &arc.left_points),
            on_border(arc.pair.1, &arc.right_points),
        ) {
            (false, true) => Some(1usize),
            (true, false) => Some(0usize),
            _ => None,
        };
        if edge_side.is_some()
            && square_side(&arc.left_points).is_none()
            && square_side(&arc.right_points).is_none()
        {
            super::witness::event("cover", "edge_arc_on_loop_segment"); // @witness(cover.edge_arc_on_loop_segment)
        }
        let (left_points, right_points, canonical, ids) =
            (left_points, right_points, canonical, ids);
        // An arc on the border of BOTH faces is an authored edge of each
        // (two leaves sharing a boundary curve: airbox m000's lip loft
        // station on the duct rim, arcs 1362-1386 along face 0:405's u=1 and
        // face 1:115's v=1 within 2e-13). It splits neither face; kept as an
        // interior arc it lies 1e-14 off the authored loop and shatters the
        // face into slivers (airbox 51019 unpaired cells -> 7, drivetrain
        // m012 219177 -> 771, suspension_rear m002 83556 -> 7).
        arc_tick("both_border");
        if on_border(arc.pair.0, &arc.left_points) && on_border(arc.pair.1, &arc.right_points) {
            // The shared curve still decides side bits: where the leaves
            // cross along it (four-face test), each leaf's boundary 1-cells
            // on it flip the other leaf's bit on both of that leaf's faces
            // (recorded here, applied at cell rebuild). Point contacts (a
            // curve shorter than 1e-6 mm) carry no stretch.
            let span: f64 = canonical
                .windows(2)
                .map(|w| {
                    ((w[1][0] - w[0][0]).powi(2)
                        + (w[1][1] - w[0][1]).powi(2)
                        + (w[1][2] - w[0][2]).powi(2))
                    .sqrt()
                })
                .sum();
            let flip_on = !crate::boolean::diag::on("LOOK_NO_SHARED_EDGE_FLIP");
            let found = if (flip_on || crate::boolean::diag::on("LOOK_BB_TRACE"))
                && span > 1.0e-6
                && canonical.len() >= 3
            {
                shared_edge_stations(
                    leaves,
                    surfaces,
                    arc.pair,
                    &left_points,
                    &right_points,
                    &canonical,
                )
            } else {
                None
            };
            if flip_on {
                if let Some((stations, across, switches)) = &found {
                    let cross: Vec<Option<bool>> = stations
                        .iter()
                        .map(|s| match s {
                            SharedEdgeStation::Cross => Some(true),
                            SharedEdgeStation::Touch => Some(false),
                            SharedEdgeStation::Ambiguous => None,
                        })
                        .collect();
                    let any_cross = cross.iter().any(|c| *c == Some(true));
                    super::witness::event_if("cover", "shared_edge_crossing", any_cross); // @witness(cover.shared_edge_crossing)
                    if any_cross && !switches.is_empty() {
                        let edges = (
                            leaves.get(arc.pair.0 .0).and_then(|leaf| {
                                border_segment_at(
                                    leaf,
                                    arc.pair.0,
                                    left_points[left_points.len() / 2],
                                )
                            }),
                            leaves.get(arc.pair.1 .0).and_then(|leaf| {
                                border_segment_at(
                                    leaf,
                                    arc.pair.1,
                                    right_points[right_points.len() / 2],
                                )
                            }),
                        );
                        if let (Some(e0), Some(e1)) = edges {
                            for switch in switches {
                                shared_switches.push((
                                    [arc.pair.0, arc.pair.1, across[0], across[1]],
                                    [e0.0, e1.0],
                                    *switch,
                                ));
                            }
                        }
                    }
                    if any_cross {
                        for (face, other_leaf) in [
                            (arc.pair.0, arc.pair.1 .0),
                            (across[0], arc.pair.1 .0),
                            (arc.pair.1, arc.pair.0 .0),
                            (across[1], arc.pair.0 .0),
                        ] {
                            table.shared_edges.entry(face).or_default().push(
                                super::identity_table::SharedEdgeStretch {
                                    other_leaf,
                                    points: canonical.clone(),
                                    cross: cross.clone(),
                                },
                            );
                        }
                    }
                }
            }
            if crate::boolean::diag::on("LOOK_BB_TRACE") {
                let summary: String = match &found {
                    Some((stations, _, _)) => stations
                        .iter()
                        .map(|s| match s {
                            SharedEdgeStation::Cross => 'X',
                            SharedEdgeStation::Touch => 't',
                            SharedEdgeStation::Ambiguous => '?',
                        })
                        .collect(),
                    None => "none".into(),
                };
                eprintln!(
                    "BBTRACE {ordinal} pair={:?} across={:?} n={} ids={:x?}..{:x?} stations={summary}",
                    arc.pair,
                    found.as_ref().map(|f| f.1),
                    canonical.len(),
                    ids.first(),
                    ids.last()
                );
            }
            super::witness::event("cover", "border_both_arc_dropped"); // @witness(cover.border_both_arc_dropped)
            arc_fate(ordinal, arc, "dropped:border_both");
            continue;
        }
        arc_tick("edge_side_arc");
        if let Some(side) = edge_side {
            let ends = |points: &mut Vec<[f64; 2]>| {
                if points.len() > 2 {
                    let (first, last) = (points[0], points[points.len() - 1]);
                    *points = vec![first, last];
                }
            };
            let host = if side == 1 { arc.pair.0 } else { arc.pair.1 };
            if (side == 1 && drop_left) || (side == 0 && drop_right) {
                arc_fate(ordinal, arc, "dropped:coplanar_own_edge_chord");
                continue;
            }
            // The edge side's copy is its own edge by construction: the
            // host's chord is replaceable by the coplanar imprint.
            if (side == 1 && drop_right) || (side == 0 && drop_left) {
                replaceable.insert((host, ordinal));
            }
            let partner = if side == 1 { arc.pair.1 } else { arc.pair.0 };
            // An arc along a border that spans several authored edges of the
            // edge-side face (a loft station through rim vertices) bends at
            // each vertex between its ends; one end-to-end chord would cut
            // the host across that bend (sidepod m000 arc 1529: leaf 1 face
            // 82's v=1 side through vertex 0xaa, 0.05 mm off). It splits at
            // every such vertex that carries a seed with a uv on the host.
            let pieces = split_edge_arc_at_corners(
                leaves,
                (host, partner),
                side,
                EdgeArcPiece {
                    left: left_points,
                    right: right_points,
                    canonical,
                    ids,
                },
                &trace.seeds,
                &seed_ids,
                &seed_models,
            );
            super::witness::event_if("cover", "edge_arc_split_at_corner", pieces.len() > 1); // @witness(cover.edge_arc_split_at_corner)
            for piece in pieces {
                let EdgeArcPiece {
                    left: mut left_points,
                    right: mut right_points,
                    mut canonical,
                    mut ids,
                } = piece;
                let edge_points = if side == 1 {
                    right_points.clone()
                } else {
                    left_points.clone()
                };
                // LOOK_CURVED_CHORD (opt-in): a curved E keeps its interior
                // points, moved exactly onto E (the edge-side face evaluated on
                // its side) and inverted onto the host; the chord-split pass
                // below then splits E at the same ids on every face of E.
                // P2 (fact I6): the copy of E on the host is E's frozen list
                // between the run's ends - named points and samples, the same
                // ids every other copy of E carries.
                // Every copy reads the table, overlay hosts included: an
                // overlay host kept the raw traced polyline while the edge's
                // own faces split at the table's names, so the two sides of
                // one curve never paired at R6 (drivetrain m022, power_unit
                // m012). The overlay's support nodes are the lists' first
                // names, so the overlay's identities are kept.
                // LOOK_OVERLAY_RAW_CHORD=1 = the old overlay path.
                let from_table = if !overlay_faces.contains(&host)
                    || !crate::boolean::diag::on("LOOK_OVERLAY_RAW_CHORD")
                {
                    let (host_side, edge_side_points) = if side == 1 {
                        (&left_points, &right_points)
                    } else {
                        (&right_points, &left_points)
                    };
                    table_edge_chord(
                        &incidence_authority,
                        &edge_lists,
                        partner,
                        surfaces
                            .get(&host)
                            .or_else(|| incidence_authority.region(host).map(|r| r.surface())),
                        host_side,
                        edge_side_points,
                        &canonical,
                        &ids,
                    )
                } else {
                    None
                };
                let table_used = from_table.is_some();
                super::witness::event_if("cover", "edge_chord_from_table", table_used); // @witness(cover.edge_chord_from_table)
                let curved = if table_used {
                    from_table
                } else if curved_chord {
                    let (host_side, edge_side_points) = if side == 1 {
                        (&left_points, &right_points)
                    } else {
                        (&right_points, &left_points)
                    };
                    exact_curved_chord(
                        surfaces.get(&host),
                        surfaces.get(&partner),
                        host_side,
                        edge_side_points,
                        square_side(edge_side_points),
                        &canonical,
                        &ids,
                    )
                } else {
                    None
                };
                super::witness::event_if("cover", "edge_arc_curved_kept", curved.is_some()); // @witness(cover.edge_arc_curved_kept)
                                                                                             // Named points ON E between the kept points become vertices of
                                                                                             // the host copy too (gridshell capcut_bare: the cutter's exact
                                                                                             // crossing with the inner rim lies on E but between two marched
                                                                                             // points; the polyline missed it by 4e-4 and the cutter line
                                                                                             // met it at an unnamed vertex). `LOOK_NO_EDGE_SEED_INSERT=1`.
                let curved = match curved {
                    Some(chord) if table_used => Some(chord),
                    Some(mut chord) if !crate::boolean::diag::on("LOOK_NO_EDGE_SEED_INSERT") => {
                        if let (Some(host_surface), Some(edge_surface), Some(edge_side)) = (
                            surfaces.get(&host),
                            surfaces.get(&partner),
                            square_side(&chord.1),
                        ) {
                            let mut named: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
                            for (seed, id) in seed_ids.iter() {
                                if let Some(model) = seed_models.get(seed) {
                                    named.entry(*id).or_insert(*model);
                                }
                            }
                            insert_named_on_edge(
                                host_surface,
                                edge_surface,
                                edge_side,
                                &mut chord,
                                named.into_iter(),
                            );
                        }
                        Some(chord)
                    }
                    other => other,
                };
                if let Some((host_uv, edge_uv, models, kept)) = curved {
                    if side == 1 {
                        left_points = host_uv;
                        right_points = edge_uv;
                    } else {
                        right_points = host_uv;
                        left_points = edge_uv;
                    }
                    canonical = models;
                    ids = kept;
                } else {
                    ends(&mut left_points);
                    ends(&mut right_points);
                    if canonical.len() > 2 {
                        canonical = vec![canonical[0], canonical[canonical.len() - 1]];
                    }
                    if ids.len() > 2 {
                        ids = vec![ids[0], ids[ids.len() - 1]];
                    }
                }
                super::witness::event("cover", "edge_arc_chord"); // @witness(cover.edge_arc_chord)
                                                                  // LOOK_EDGE_CHORD_TRACE=<ordinals> (debug only): the host copy
                                                                  // as it leaves this site.
                if super::diag::number("LOOK_EDGE_CHORD_TRACE", ordinal as u64) {
                    let host_points = if side == 1 {
                        &left_points
                    } else {
                        &right_points
                    };
                    for (index, id) in ids.iter().enumerate() {
                        eprintln!(
                            "EDGECHORD {ordinal} host={host:?} i={index} id={id:#x} uv={:?} p={:?}",
                            host_points.get(index),
                            canonical.get(index)
                        );
                    }
                }
                let key = (
                    host,
                    ids[0].min(ids[ids.len() - 1]),
                    ids[0].max(ids[ids.len() - 1]),
                );
                // The edge-side face's boundary already is E: the chord would
                // be a second edge between the same two points there. Only the
                // host takes it, once per (host face, end identities), and only
                // if the other leaf crosses the host along E (decided below).
                let host_points = if side == 1 { left_points } else { right_points };
                host_chords.insert(key);
                let entry = pending_chords.entry(key).or_insert_with(|| PendingChord {
                    host,
                    host_mid: match (host_points.first(), host_points.last()) {
                        (Some(a), Some(b)) => [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])],
                        _ => [0.5, 0.5],
                    },
                    arc: FaceArc {
                        points: host_points,
                        ids,
                        canonical,
                        partner: Some(partner.0),
                        origin: Some((ordinal, partner)),
                        also: Vec::new(),
                    },
                    edge_faces: Vec::new(),
                });
                if entry.edge_faces.iter().any(|(face, _)| *face == partner) {
                    // the same face traced E twice
                } else {
                    if !entry.edge_faces.is_empty() {
                        super::witness::event("cover", "edge_arc_shared"); // @witness(cover.edge_arc_shared)
                    }
                    entry.edge_faces.push((partner, edge_points));
                }
            }
            arc_fate(
                ordinal,
                arc,
                if side == 1 {
                    "edge_chord:host=left"
                } else {
                    "edge_chord:host=right"
                },
            );
            continue;
        }
        arc_fate(ordinal, arc, "kept:both_faces");
        arc_tick("emit");
        if drop_left {
            replaceable.insert((arc.pair.1, ordinal));
        }
        if drop_right {
            replaceable.insert((arc.pair.0, ordinal));
        }
        if !drop_left {
            out.entry(arc.pair.0).or_default().push(FaceArc {
                points: left_points,
                ids: ids.clone(),
                canonical: canonical.clone(),
                partner: Some(arc.pair.1 .0),
                origin: Some((ordinal, arc.pair.1)),
                also: Vec::new(),
            });
        }
        if !drop_right {
            out.entry(arc.pair.1).or_default().push(FaceArc {
                points: right_points,
                ids,
                canonical,
                partner: Some(arc.pair.0 .0),
                origin: Some((ordinal, arc.pair.0)),
                also: Vec::new(),
            });
        }
    }
    // Crossing or touching along E. Each edge-side face is sampled just
    // inside E (its edge-side points moved 1e-3 into the unit square) and
    // the point's side of the host surface is the sign of its offset along
    // the host normal at the nearest host point. Faces on opposite sides:
    // the other leaf crosses the host along E, the chord is a trace 1-cell.
    // Every face on one side: the other leaf only touches the host along E;
    // crossing E changes no side bit, so the host is not split there.
    // A single traced edge-side face has E's other face probed from the
    // leaf's topology (below); only when that fails is the chord kept.
    // The authored edge of the other leaf a chord follows: the loop edge of an
    // edge-side face whose two corners lie on the side its points ride.
    let edge_of = |face: (usize, u32), points: &[[f64; 2]]| -> Option<(usize, usize, usize)> {
        let Some(side) = square_side(points) else {
            return border_run(face, points).map(|(edge, _)| edge);
        };
        let leaf = leaves.get(face.0)?;
        let loop_ = leaf
            .boundary()
            .faces()
            .get(face.1 as usize)?
            .loop_()
            .to_vec();
        let loop_uv = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
        let on = |uv: &[f64; 2]| match side {
            0 => uv[0].abs() <= 1.0e-9,
            1 => (uv[0] - 1.0).abs() <= 1.0e-9,
            2 => uv[1].abs() <= 1.0e-9,
            _ => (uv[1] - 1.0).abs() <= 1.0e-9,
        };
        let count = loop_.len();
        (0..count).find_map(|index| {
            let next = (index + 1) % count;
            if on(loop_uv.get(index)?) && on(loop_uv.get(next)?) {
                let (a, b) = (loop_[index], loop_[next]);
                Some((face.0, a.min(b), a.max(b)))
            } else {
                None
            }
        })
    };
    let mut kept_chords: BTreeMap<(usize, u32), Vec<(Option<(usize, usize, usize)>, FaceArc)>> =
        BTreeMap::new();
    arc_tick("after_loop");
    for (name, spent) in arc_sections.borrow().iter() {
        eprintln!("PASSTIME arcs:{name} {spent:.1} ms");
    }
    if main_timing {
        let (comparisons, products, within) = retrace_cost.get();
        eprintln!(
            "RETRACECOST arcs={} comparisons={comparisons} la_x_lb={products} within_bound={within} kept_keys={}",
            trace_arcs.len(),
            kept_by_endpoints.len()
        );
    }
    main_lap("trace_arcs");
    let complete_chord_sides = !crate::boolean::diag::on("LOOK_NO_CHORD_SIDE_COMPLETE");
    for (_, chord) in pending_chords {
        let host_surface = surfaces.get(&chord.host).cloned();
        let mut sides: Vec<f64> = Vec::new();
        for (face, points) in &chord.edge_faces {
            let (Some(surface), Some(host_surface)) = (surfaces.get(face), host_surface.as_ref())
            else {
                continue;
            };
            let (Some(a), Some(b)) = (points.first(), points.last()) else {
                continue;
            };
            let mut probe = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
            match square_side(points) {
                Some(0) => probe[0] += 1.0e-3,
                Some(1) => probe[0] -= 1.0e-3,
                Some(2) => probe[1] += 1.0e-3,
                Some(_) => probe[1] -= 1.0e-3,
                None => {
                    let Some((_, inward)) = border_run(*face, points) else {
                        continue;
                    };
                    probe[0] += 1.0e-3 * inward[0];
                    probe[1] += 1.0e-3 * inward[1];
                }
            }
            let point = surface.subs(probe[0], probe[1]);
            use truck_geometry::prelude::{ParametricSurface3D, SearchNearestParameter};
            let Some((u, v)) = host_surface.search_nearest_parameter(
                point,
                Some((chord.host_mid[0], chord.host_mid[1])),
                20,
            ) else {
                continue;
            };
            let foot = host_surface.subs(u, v);
            let normal = host_surface.normal(u, v);
            let offset = (point - foot).dot(normal);
            if offset.is_finite() {
                sides.push(offset);
            }
        }
        // One traced side only: E's other face Q is known from the leaf's
        // own topology, so its side is probed the same way instead of keeping
        // the chord by default. Pieces of E traced from P and from Q end at
        // different arc points when the marches stop unmatched, so they never
        // share a chord key (cylinder | cone: the cone's base rim on the
        // coaxial r = 62 wall; one-sided chords kept, R4 flipped across them).
        if sides.len() == 1 && chord.edge_faces.len() == 1 && complete_chord_sides {
            let completed = (|| -> Option<f64> {
                use truck_geometry::prelude::{ParametricSurface3D, SearchNearestParameter};
                let (face, points) = chord.edge_faces.first()?;
                let edge = edge_of(*face, points)?;
                let leaf = leaves.get(edge.0)?;
                let faces = leaf.boundary().faces();
                let (other, segment) =
                    faces.iter().enumerate().find_map(|(index, candidate)| {
                        if index as u32 == face.1 {
                            return None;
                        }
                        let loop_ = candidate.loop_();
                        let count = loop_.len();
                        (0..count)
                            .find(|&k| {
                                let (a, b) = (loop_[k], loop_[(k + 1) % count]);
                                a.min(b) == edge.1 && a.max(b) == edge.2
                            })
                            .map(|k| (index as u32, k))
                    })?;
                let other_key = (edge.0, other);
                let other_surface = surfaces.get(&other_key)?;
                let face_surface = surfaces.get(face)?;
                let host_surface = host_surface.as_ref()?;
                let loop_uv = authored_loop_uv(leaf, FaceRef::new(edge.0, other))?;
                let count = loop_uv.len();
                let (ua, ub) = (*loop_uv.get(segment)?, *loop_uv.get((segment + 1) % count)?);
                let (_, inward) = border_run(other_key, &[ua, ub])?;
                let (a, b) = (points.first()?, points.last()?);
                let mid = face_surface.subs(0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1]));
                let (u, v) = other_surface.search_nearest_parameter(
                    mid,
                    Some((0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1]))),
                    20,
                )?;
                // The projection must land on E itself (Q passes through the
                // chord's midpoint), within the trace's rounding.
                if (other_surface.subs(u, v) - mid).magnitude() > 1.0e-6 {
                    return None;
                }
                let point = other_surface.subs(u + 1.0e-3 * inward[0], v + 1.0e-3 * inward[1]);
                let (hu, hv) = host_surface.search_nearest_parameter(
                    point,
                    Some((chord.host_mid[0], chord.host_mid[1])),
                    20,
                )?;
                let offset = (point - host_surface.subs(hu, hv)).dot(host_surface.normal(hu, hv));
                (offset.is_finite() && offset.abs() > 1.0e-9).then_some(offset)
            })();
            if let Some(offset) = completed {
                super::witness::event("cover", "edge_chord_side_completed"); // @witness(cover.edge_chord_side_completed)
                sides.push(offset);
            }
        }
        {
            if super::diag::face("LOOK_FACE_ARCS", chord.host.0, chord.host.1) {
                eprintln!(
                    "CHORDSIDE host={:?} faces={:?} offsets={:?}",
                    chord.host,
                    chord
                        .edge_faces
                        .iter()
                        .map(|(face, _)| *face)
                        .collect::<Vec<_>>(),
                    sides
                );
            }
        }
        let touching = sides.len() >= 2
            && (sides.iter().all(|offset| *offset > 0.0)
                || sides.iter().all(|offset| *offset < 0.0));
        super::witness::event_if("cover", "edge_chord_touching", touching); // @witness(cover.edge_chord_touching)
        if !touching {
            let edge = chord
                .edge_faces
                .iter()
                .find_map(|(face, points)| edge_of(*face, points));
            kept_chords
                .entry(chord.host)
                .or_default()
                .push((edge, chord.arc));
        }
    }
    // Chords along one authored edge E of the other leaf, traced from both
    // faces of E and in pieces, overlap on the host: overlapping trace 1-cells
    // flip a side bit more than once (R4 T3 conflict), and pieces of a curved
    // E form thin triangles of chords. Per host, chords of one edge E are
    // merged: every distinct endpoint is ordered by its model distance from
    // E's first vertex and each consecutive pair becomes one chord, once.
    // Every chord endpoint per authored edge E, for splitting E on the
    // other leaf's faces below.
    main_lap("pending_chords");
    let mut edge_points: BTreeMap<(usize, usize, usize), Vec<(u64, [f64; 3])>> = BTreeMap::new();
    // Imprint chords subdivided on a bowing host chart split the guest's
    // authored edge at the same ids (see [`ImprintBow`]).
    for (edge, points) in &imprint_bow.edges {
        edge_points
            .entry(*edge)
            .or_default()
            .extend(points.iter().copied());
    }
    // The id pairs of every chord emitted on a host, per authored edge E, each
    // with its host's leaf: the stretches of E that lie on a host, and only
    // those, flip that host's bit. One E can lie on hosts of several leaves
    // (a rim along faces of two other bodies), so the leaf belongs to the
    // stretch, not to E.
    let mut edge_pairs: BTreeMap<(usize, usize, usize), BTreeMap<(u64, u64), usize>> =
        BTreeMap::new();
    let note_pair = |pairs: &mut BTreeMap<(u64, u64), usize>, pair: (u64, u64), leaf: usize| {
        let kept = *pairs.entry(pair).or_insert(leaf);
        super::witness::event_if("cover", "edge_pair_two_host_leaves", kept != leaf);
        // @witness(cover.edge_pair_two_host_leaves)
    };
    let mut emitted: Vec<((usize, u32), FaceArc)> = Vec::new();
    let mut spike_serial_border: u64 = 0;
    for (host, chords) in kept_chords {
        for (edge, chord) in &chords {
            if let Some(edge) = edge {
                // LOOK_EDGE_HOST_TRACE=<vertex,..> (debug only): which host's
                // chord makes an authored edge a crossing of that host.
                if super::diag::number("LOOK_EDGE_HOST_TRACE", edge.1 as u64)
                    || super::diag::number("LOOK_EDGE_HOST_TRACE", edge.2 as u64)
                {
                    eprintln!(
                        "EDGEHOST edge={edge:?} host={host:?} chord_ids={:x?} partner={:?} origin={:?}",
                        chord.ids, chord.partner, chord.origin
                    );
                }
                let list = edge_points.entry(*edge).or_default();
                for (id, model) in chord.ids.iter().zip(chord.canonical.iter()) {
                    if !list.iter().any(|(existing, _)| existing == id) {
                        list.push((*id, *model));
                    }
                }
            }
        }
        let mut groups: Vec<(Option<(usize, usize, usize)>, Vec<FaceArc>)> = Vec::new();
        for (edge, chord) in chords {
            match edge.and_then(|edge| groups.iter().position(|(key, _)| *key == Some(edge))) {
                Some(index) => groups[index].1.push(chord),
                None => groups.push((edge, vec![chord])),
            }
        }
        for (edge, group) in groups {
            let origin_point = edge
                .and_then(|(leaf, lo, _)| leaves.get(leaf)?.boundary().vertices().get(lo).copied());
            // The authored edge's own vertices are chord ends where a seed
            // with a uv on the host sits at them (to rounding): the edge is
            // known exactly, so its stretch on the host runs vertex to
            // vertex, whatever the march along it reached. A triangle cap
            // carried as a quad stops an edge-riding march early (drivetrain
            // m014: leaf 3's rim edge 2-4 on coplanar facet 2:0 reached 0.7%
            // of the facet, so 2:0 was never split at the rim).
            let mut vertex_ends: Vec<(u64, [f64; 2], [f64; 3])> = Vec::new();
            if let (Some((leaf, lo, hi)), true) =
                (edge, !crate::boolean::diag::on("LOOK_NO_CHORD_VERTEX_ENDS"))
            {
                for vertex in [lo, hi] {
                    let Some(point) = leaves
                        .get(leaf)
                        .and_then(|solid| solid.boundary().vertices().get(vertex).copied())
                    else {
                        continue;
                    };
                    let found = trace.seeds.iter().find_map(|seed| {
                        let gap = ((seed.model[0] - point[0]).powi(2)
                            + (seed.model[1] - point[1]).powi(2)
                            + (seed.model[2] - point[2]).powi(2))
                        .sqrt();
                        if gap > same_point(&[seed.model, point]) {
                            return None;
                        }
                        let uv = seed.uv_on(host)?;
                        let id = *seed_ids.get(&seed.id)?;
                        let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                        Some((id, uv, model))
                    });
                    if let Some(end) = found {
                        vertex_ends.push(end);
                    }
                }
            }
            let extends = !vertex_ends.is_empty()
                && vertex_ends
                    .iter()
                    .any(|(id, _, _)| !group.iter().any(|chord| chord.ids.contains(id)));
            if extends {
                super::witness::event("cover", "edge_chord_vertex_end"); // @witness(cover.edge_chord_vertex_end)
            }
            // Both vertices of a straight authored edge on the host: the chord
            // is that edge, vertex to vertex. Interior points from partial
            // marches along it would split it on the host only, while the
            // other leaf's faces keep the authored edge whole (drivetrain
            // m014 facet 2:3: pieces at u 0.035 and 0.557).
            let straight = edge.is_some_and(|(leaf, lo, hi)| {
                leaves.get(leaf).is_some_and(|solid| {
                    solid.boundary().faces().iter().any(|face| {
                        let loop_ = face.loop_();
                        let count = loop_.len();
                        (0..count).any(|i| {
                            let (a, b) = (loop_[i], loop_[(i + 1) % count]);
                            ((a == lo && b == hi) || (a == hi && b == lo))
                                && matches!(
                                    face.carriers().get(i),
                                    Some(super::nary::CarrierClass::Line)
                                )
                        })
                    })
                })
            });
            let whole = vertex_ends.len() == 2 && straight;
            let (Some(origin_point), true) = (origin_point, group.len() > 1 || extends || whole)
            else {
                if let Some(edge) = edge {
                    let pairs = edge_pairs.entry(edge).or_default();
                    for chord in &group {
                        // A kept curved chord (LOOK_CURVED_CHORD) changes geometry
                        // and splits only, never flip semantics: E's faces get the
                        // same end-to-end pair as a plain chord. Flipping every
                        // piece swapped the leaf-0 bits of two fragments on
                        // power_unit m002 face 5:30 (chord 367, host 0:64);
                        // with the end pair, which no longer names a 1-cell once
                        // E is split, the member constructs as without the flag.
                        if let (Some(&a), Some(&b)) = (chord.ids.first(), chord.ids.last()) {
                            note_pair(pairs, (a.min(b), a.max(b)), host.0);
                        }
                    }
                }
                emitted.extend(group.into_iter().map(|chord| (host, chord)));
                continue;
            };
            super::witness::event_by("cover", "edge_chords_merged", group.len() as u64); // @witness(cover.edge_chords_merged)
                                                                                         // (t along the line, id, uv, model, partner, origin)
            let mut ends: Vec<(f64, u64, [f64; 2], [f64; 3])> = Vec::new();
            for chord in &group {
                for (index, uv) in chord.points.iter().enumerate() {
                    let (Some(&id), Some(&model)) =
                        (chord.ids.get(index), chord.canonical.get(index))
                    else {
                        continue;
                    };
                    if ends.iter().any(|end| end.1 == id) {
                        continue;
                    }
                    let t = ((model[0] - origin_point[0]).powi(2)
                        + (model[1] - origin_point[1]).powi(2)
                        + (model[2] - origin_point[2]).powi(2))
                    .sqrt();
                    ends.push((t, id, *uv, model));
                }
            }
            if whole {
                super::witness::event("cover", "edge_chord_whole_edge"); // @witness(cover.edge_chord_whole_edge)
                ends.clear();
            }
            if extends || whole {
                for (id, uv, model) in &vertex_ends {
                    if ends.iter().any(|end| end.1 == *id) {
                        continue;
                    }
                    let t = ((model[0] - origin_point[0]).powi(2)
                        + (model[1] - origin_point[1]).powi(2)
                        + (model[2] - origin_point[2]).powi(2))
                    .sqrt();
                    ends.push((t, *id, *uv, *model));
                }
            }
            ends.sort_by(|left, right| left.0.total_cmp(&right.0));
            let template = &group[0];
            for pair in ends.windows(2) {
                let (first, second) = (&pair[0], &pair[1]);
                if first.1 == second.1 || (second.0 - first.0).abs() <= 1.0e-15 {
                    continue;
                }
                if let Some(edge) = edge {
                    note_pair(
                        edge_pairs.entry(edge).or_default(),
                        (first.1.min(second.1), first.1.max(second.1)),
                        host.0,
                    );
                }
                emitted.push((
                    host,
                    FaceArc {
                        points: vec![first.2, second.2],
                        ids: vec![first.1, second.1],
                        canonical: vec![first.3, second.3],
                        partner: template.partner,
                        origin: template.origin,
                        also: Vec::new(),
                    },
                ));
            }
        }
    }
    // A chord whose two ends both lie within tau_in of one border edge of its
    // host (a straight segment between two authored corners) is that border
    // edge, not a crossing: the other leaf's outline runs along the host's
    // own edge to within tolerance. It is dropped, and the border edge is
    // split at its interior endpoint(s) on both faces that share the edge
    // (the host and its neighbour across it), so both leaves name the border
    // by the same chain of identities.
    main_lap("kept_chords");
    let mut border_points: Vec<((usize, u32), usize, usize, u64, [f64; 3])> = Vec::new();
    for (host, chord) in emitted {
        let (Some(&a_model), Some(&b_model)) = (chord.canonical.first(), chord.canonical.last())
        else {
            out.entry(host).or_default().push(chord);
            continue;
        };
        // In the host's own parameters a border edge is a straight segment
        // between two loop corners; a chord whose two ends both lie on the
        // same such segment (to 1e-6 in uv) runs along the host's true,
        // curved border, which the mesh draws as the straight segment
        // between the corners.
        let (Some(&a_uv), Some(&b_uv)) = (chord.points.first(), chord.points.last()) else {
            out.entry(host).or_default().push(chord);
            continue;
        };
        let along_border = leaves.get(host.0).and_then(|leaf| {
            let face = leaf.boundary().faces().get(host.1 as usize)?;
            let loop_ = face.loop_();
            let count = loop_.len();
            let loop_uv = authored_loop_uv(leaf, FaceRef::new(host.0, host.1))?;
            let point = |index: usize| {
                leaf.boundary()
                    .vertices()
                    .get(index)
                    .map(|v| Point3::new(v[0], v[1], v[2]))
            };
            let uv_gap = |p: [f64; 2], a: [f64; 2], b: [f64; 2]| {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length2 = dx * dx + dy * dy;
                if !(length2 > 0.0) {
                    return f64::INFINITY;
                }
                let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2).clamp(0.0, 1.0);
                ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
            };
            (0..count).find_map(|index| {
                let next = (index + 1) % count;
                let (lo, hi) = (loop_[index], loop_[next]);
                let (ua, ub) = (*loop_uv.get(index)?, *loop_uv.get(next)?);
                // EVERY point on the segment, not only the ends: a curved
                // arc can leave a straight border edge and come back to it
                // (gridshell body_shell: the inner rim crosses outer cap
                // triangle 0:98's diagonal twice; its ends-only test dropped
                // the rim's host chord, R6 non-manifold).
                // `LOOK_BORDER_CHORD_ENDS_ONLY=1` = old.
                // The chord leaves the edge: it is on this face only if it
                // leaves INTO the face (body_shell: the inner rim bulges into
                // outer cap triangle 0:98 and cuts it). A chord bulging
                // outward is not on this face (glazing 1:313-315: kept, its
                // cells were used 4x) and goes as before.
                let inside_loop = |p: [f64; 2]| {
                    let mut inside = false;
                    for i in 0..loop_uv.len() {
                        let (a, b) = (loop_uv[i], loop_uv[(i + 1) % loop_uv.len()]);
                        if (a[1] > p[1]) != (b[1] > p[1]) {
                            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                            if x > p[0] {
                                inside = !inside;
                            }
                        }
                    }
                    inside
                };
                // OPT-IN (LOOK_BORDER_CHORD_INTERIOR=1): it fixes gridshell
                // body_shell but sends glazing to R3; the incidence authority
                // decides this once (docs/INCIDENCE_AUTHORITY_PLAN.md).
                // P2 switch, fact I2 (default on 2026-11-22; LOOK_NO_INCIDENCE_CHORD=1 = old): the
                // authority decides in 3D. The chord cuts the face iff some
                // point is off E's exact curve (beyond a tight band) AND
                // inside the face's trim; otherwise it lies along E.
                let authority = incidence_i2.as_ref().filter(|_| chord_on).map(|incidence| {
                    !incidence.chord_cuts(
                        host,
                        super::incidence::EdgeKey::new(host.0, lo, hi),
                        &chord.points,
                    )
                });
                let all_on = if let Some(along) = authority {
                    along
                } else {
                    !crate::boolean::diag::on("LOOK_BORDER_CHORD_INTERIOR")
                    // interior points: march noise along a border stays far
                    // under 1e-4 in uv; a curve that leaves the edge does not
                    || chord.points.iter().all(|p| uv_gap(*p, ua, ub) <= 1.0e-4)
                    || !chord
                        .points
                        .iter()
                        .filter(|p| uv_gap(**p, ua, ub) > 1.0e-4)
                        .all(|p| inside_loop(*p))
                };
                if uv_gap(a_uv, ua, ub) <= 1.0e-6
                    && uv_gap(b_uv, ua, ub) <= 1.0e-6
                    && !all_on
                    && super::diag::on("LOOK_BORDER_CHORD_TRACE")
                {
                    let worst = chord.points.iter().map(|p| uv_gap(*p, ua, ub)).fold(0.0f64, f64::max);
                    eprintln!(
                        "BORDERCHORD host={host:?} n={} worst_uv={worst:e} origin={:?} ends={:x?}/{:x?}",
                        chord.points.len(),
                        chord.origin,
                        chord.ids.first(),
                        chord.ids.last()
                    );
                }
                if uv_gap(a_uv, ua, ub) <= 1.0e-6 && uv_gap(b_uv, ua, ub) <= 1.0e-6 && all_on {
                    Some((lo, hi, point(lo)?, point(hi)?))
                } else {
                    None
                }
            })
        });
        let _ = (a_model, b_model);
        match along_border {
            Some((lo, hi, pa, pb)) => {
                super::witness::event("cover", "chord_on_border_dropped"); // @witness(cover.chord_on_border_dropped)
                for (id, model) in chord.ids.iter().zip(chord.canonical.iter()) {
                    let m = Point3::new(model[0], model[1], model[2]);
                    let at_corner =
                        (m - pa).magnitude() <= 1.0e-6 || (m - pb).magnitude() <= 1.0e-6;
                    if !at_corner
                        && !border_points
                            .iter()
                            .any(|entry| entry.0 == host && entry.3 == *id)
                    {
                        border_points.push((host, lo, hi, *id, *model));
                    }
                }
            }
            None => out.entry(host).or_default().push(chord),
        }
    }
    // A seed on an authored edge E that one face of E uses as an arc point
    // must split E on every face of E: where the crossing curve ends at E on
    // one side only (the other leaf's own edge meets E there), the face
    // across E has no arc at the seed and keeps E whole, so E's 1-cells never
    // pair. Such points join the border points, which split E on each face
    // bordering it.
    {
        let mut seed_edges: BTreeMap<u64, Vec<(usize, usize, usize)>> = BTreeMap::new();
        let mut seed_model: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
        for seed in &trace.seeds {
            let (Some(&id), Some(&model)) = (seed_ids.get(&seed.id), seed_models.get(&seed.id))
            else {
                continue;
            };
            let edge = (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi);
            let list = seed_edges.entry(id).or_default();
            if !list.contains(&edge) {
                list.push(edge);
            }
            seed_model.entry(id).or_insert(model);
        }
        // Also by geometry: a point of an arc (end or interior) lying on one
        // of its face's authored edges (in the face's uv, away from the
        // edge's corners) is a point of that edge whatever produced it - an
        // edge of the other leaf crossing this edge (edge-edge contact) names
        // the point after its own edge.
        for (key, arcs) in &out {
            let Some(leaf) = leaves.get(key.0) else {
                continue;
            };
            let Some(face) = leaf.boundary().faces().get(key.1 as usize) else {
                continue;
            };
            let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(key.0, key.1)) else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            if count == 0 || loop_uv.len() != count {
                continue;
            }
            for arc in arcs {
                for ((&id, &uv), &model) in arc
                    .ids
                    .iter()
                    .zip(arc.points.iter())
                    .zip(arc.canonical.iter())
                {
                    if !(SHARED_ID_BASE..SHARED_ARC_BASE).contains(&id) {
                        continue;
                    }
                    for index in 0..count {
                        let (ua, ub) = (loop_uv[index], loop_uv[(index + 1) % count]);
                        let (dx, dy) = (ub[0] - ua[0], ub[1] - ua[1]);
                        let length2 = dx * dx + dy * dy;
                        if !(length2 > 0.0) {
                            continue;
                        }
                        let t = ((uv[0] - ua[0]) * dx + (uv[1] - ua[1]) * dy) / length2;
                        if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
                            continue;
                        }
                        let gap = ((uv[0] - ua[0] - t * dx).powi(2)
                            + (uv[1] - ua[1] - t * dy).powi(2))
                        .sqrt();
                        if gap > 1.0e-9 {
                            continue;
                        }
                        let (lo, hi) = (loop_[index], loop_[(index + 1) % count]);
                        let list = seed_edges.entry(id).or_default();
                        if !list.iter().any(|e| {
                            e.0 == key.0 && e.1.min(e.2) == lo.min(hi) && e.1.max(e.2) == lo.max(hi)
                        }) {
                            list.push((key.0, lo, hi));
                        }
                        seed_model.entry(id).or_insert(model);
                    }
                }
            }
        }
        let face_ids: BTreeMap<(usize, u32), BTreeSet<u64>> = out
            .iter()
            .map(|(key, arcs)| {
                (
                    *key,
                    arcs.iter()
                        .flat_map(|arc| arc.ids.iter().copied())
                        .collect(),
                )
            })
            .collect();
        let mut added = 0u64;
        for (key, ids) in &face_ids {
            let Some(leaf) = leaves.get(key.0) else {
                continue;
            };
            let Some(face) = leaf.boundary().faces().get(key.1 as usize) else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            let has_edge = |face_loop: &[usize], lo: usize, hi: usize| {
                let n = face_loop.len();
                (0..n).any(|index| {
                    let (a, b) = (face_loop[index], face_loop[(index + 1) % n]);
                    (a == lo && b == hi) || (a == hi && b == lo)
                })
            };
            for id in ids {
                let (Some(edges), Some(&model)) = (seed_edges.get(id), seed_model.get(id)) else {
                    continue;
                };
                for &(edge_leaf, lo, hi) in edges {
                    if edge_leaf != key.0 || count == 0 || !has_edge(loop_, lo, hi) {
                        continue;
                    }
                    let missing =
                        leaf.boundary()
                            .faces()
                            .iter()
                            .enumerate()
                            .any(|(index, other)| {
                                index as u32 != key.1
                                    && has_edge(other.loop_(), lo, hi)
                                    && !face_ids
                                        .get(&(key.0, index as u32))
                                        .is_some_and(|other_ids| other_ids.contains(id))
                            });
                    if missing
                        && !border_points.iter().any(|entry| {
                            entry.0 .0 == key.0 && entry.1 == lo && entry.2 == hi && entry.3 == *id
                        })
                    {
                        border_points.push((*key, lo, hi, *id, model));
                        added += 1;
                    }
                }
            }
        }
        if added > 0 {
            super::witness::event_by("cover", "one_sided_edge_seed_split", added);
            // @witness(cover.one_sided_edge_seed_split)
        }
    }
    main_lap("border_points_collect");
    for (host, lo, hi, id, model) in border_points {
        let Some(leaf) = leaves.get(host.0) else {
            continue;
        };
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            let loop_ = face.loop_();
            let count = loop_.len();
            let Some(position) = (0..count).find(|&index| {
                let (a, b) = (loop_[index], loop_[(index + 1) % count]);
                (a == lo && b == hi) || (a == hi && b == lo)
            }) else {
                continue;
            };
            let key = (host.0, face_index as u32);
            let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(key.0, key.1)) else {
                continue;
            };
            let (Some(&uv_a), Some(&uv_b)) =
                (loop_uv.get(position), loop_uv.get((position + 1) % count))
            else {
                continue;
            };
            if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
                if let Ok(face_surface) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                    slot.insert(face_surface.surface);
                }
            }
            let Some(surface) = surfaces.get(&key) else {
                continue;
            };
            use truck_geometry::prelude::SearchNearestParameter;
            let (dx, dy) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
            let length2 = dx * dx + dy * dy;
            if !(length2 > 0.0) {
                continue;
            }
            // The point on the edge's uv segment nearest the projection, and
            // a step one millionth toward the loop's uv centroid. When the
            // projection fails (a degenerate chart near a collinear corner:
            // airbox cap face 0:421), the point's position along the edge
            // between its two authored vertices stands in for it.
            let t = match surface.search_nearest_parameter(
                Point3::new(model[0], model[1], model[2]),
                None,
                20,
            ) {
                Some((u, v)) => {
                    (((u - uv_a[0]) * dx + (v - uv_a[1]) * dy) / length2).clamp(0.0, 1.0)
                }
                None => {
                    let vertices = leaf.boundary().vertices();
                    let (Some(start), Some(finish)) = (
                        vertices.get(loop_[position]),
                        vertices.get(loop_[(position + 1) % count]),
                    ) else {
                        continue;
                    };
                    let d = |p: &[f64; 3], q: &[f64; 3]| {
                        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2))
                            .sqrt()
                    };
                    let (to_start, to_finish) = (d(&model, start), d(&model, finish));
                    if !(to_start + to_finish > 0.0) {
                        continue;
                    }
                    super::witness::event("cover", "border_split_by_edge_length"); // @witness(cover.border_split_by_edge_length)
                    to_start / (to_start + to_finish)
                }
            };
            // The 2D nearest-point search can land off the side on a cap
            // triangle chart (gridshell coaxial_pair: cap 0:62 lost a seed its
            // band neighbour carried); the edge's own uv side is searched in
            // 1D when the 2D answer is off the surface.
            let mut t = t;
            {
                let at = surface.subs(uv_a[0] + t * dx, uv_a[1] + t * dy);
                let miss = ((at.x - model[0]).powi(2)
                    + (at.y - model[1]).powi(2)
                    + (at.z - model[2]).powi(2))
                .sqrt();
                if miss > 1.0e-6 && !crate::boolean::diag::on("LOOK_NO_CURVED_EDGE_PARAM") {
                    let (found, gap) = side_param(surface, uv_a, uv_b, model);
                    if gap < miss {
                        t = found;
                        super::witness::event("cover", "border_spike_side_param");
                        // @witness(cover.border_spike_side_param)
                    }
                }
            }
            if t <= 1.0e-9 || t >= 1.0 - 1.0e-9 {
                continue;
            }
            let on_edge = [uv_a[0] + t * dx, uv_a[1] + t * dy];
            // The spike's edge point must BE the split point on this face:
            // a point that projects onto this face's copy of the edge from
            // far away is not on it (glazing: edge-chord arc 76's points
            // landed 72 mm off on face 1:314's u = 1 side, ~1000 off-surface
            // cells at R3). `LOOK_NO_SPIKE_ON_FACE_CHECK=1` = old.
            if !crate::boolean::diag::on("LOOK_NO_SPIKE_ON_FACE_CHECK") {
                let at = surface.subs(on_edge[0], on_edge[1]);
                let miss = ((at.x - model[0]).powi(2)
                    + (at.y - model[1]).powi(2)
                    + (at.z - model[2]).powi(2))
                .sqrt();
                // A real split point lies on the edge to rounding (S9a).
                if !(miss
                    <= 1.0e-6_f64.max(1.0e-9 * (model[0].abs() + model[1].abs() + model[2].abs())))
                {
                    super::witness::event("cover", "border_spike_off_face_skipped"); // @witness(cover.border_spike_off_face_skipped)
                    continue;
                }
            }
            let centroid = {
                let n = loop_uv.len().max(1) as f64;
                [
                    loop_uv.iter().map(|p| p[0]).sum::<f64>() / n,
                    loop_uv.iter().map(|p| p[1]).sum::<f64>() / n,
                ]
            };
            let (cx, cy) = (centroid[0] - on_edge[0], centroid[1] - on_edge[1]);
            let norm = (cx * cx + cy * cy).sqrt();
            if !(norm > 0.0) {
                continue;
            }
            let inward = [
                on_edge[0] + 1.0e-6 * cx / norm,
                on_edge[1] + 1.0e-6 * cy / norm,
            ];
            let inner_point = surface.subs(inward[0], inward[1]);
            spike_serial_border += 1;
            super::witness::event("cover", "border_split_spike"); // @witness(cover.border_split_spike)
            out.entry(key).or_default().push(FaceArc {
                points: vec![on_edge, inward],
                ids: vec![
                    id,
                    shared_arc_identity(0x00e0_0000 + spike_serial_border, 0),
                ],
                canonical: vec![model, [inner_point.x, inner_point.y, inner_point.z]],
                partner: None,
                origin: None,
                also: Vec::new(),
            });
        }
    }
    // E stays one authored edge on the faces of its own leaf, while the host
    // splits it into a chain at every chord endpoint: a T-junction R6 cannot
    // weld. Each face bordering E takes a spike at every endpoint not at its
    // corner: a two-point arc from the endpoint (exactly on E, with its
    // identity) one millionth into the face. The arrangement inserts the
    // endpoint into the face's ring like any arc end, and the spike is a slit
    // the cell remap drops, so E is split at the same identities on both
    // leaves and no trace 1-cell is added.
    // A switch point P on a shared edge is where a transversal curve of two
    // of the four faces meets the edge; the march along that curve stalls
    // just short of P, where the two faces become tangent (airbox m000: arc
    // 123, lip 1:126 x duct 0:6, ends 2e-8 in uv inside both faces and is
    // dropped as a slit, so neither leaf's edge is split where the crossing
    // starts). By construction P takes the identity of that curve's end
    // nearest to it (within 1e-3 mm), the curve ends exactly at P on every
    // face carrying it, and both leaves' edges are split at P on all four
    // faces (the spike pass below). No curve end near P: no split.
    main_lap("border_points");
    let mut placed_switches: Vec<[f64; 3]> = Vec::new();
    for (faces, edges, switch) in &shared_switches {
        let p = switch.model;
        let gap = |q: [f64; 3]| {
            ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt()
        };
        if placed_switches
            .iter()
            .any(|q| gap(*q) <= same_point(&[*q, p]))
        {
            continue;
        }
        // The curve: a kept arc between two of the four faces whose end is
        // nearest P (within 1 mm) and lies on that face's edge segment to
        // 1e-6 in uv (the stalled march hugs the edge).
        let mut nearest: Option<(u64, f64, usize, [f64; 2])> = None;
        for (slot, face) in faces.iter().enumerate() {
            let Some(leaf) = leaves.get(face.0) else {
                continue;
            };
            let Some((_, sa, sb, _)) = border_segment_at(leaf, *face, switch.uv[slot]) else {
                continue;
            };
            for arc in out.get(face).map(|arcs| arcs.as_slice()).unwrap_or(&[]) {
                let Some((_, partner)) = arc.origin else {
                    continue;
                };
                if !faces.contains(&partner) {
                    continue;
                }
                let count = arc.canonical.len();
                for index in [0, count.saturating_sub(1)] {
                    let (Some(q), Some(&id), Some(&uv)) = (
                        arc.canonical.get(index),
                        arc.ids.get(index),
                        arc.points.get(index),
                    ) else {
                        continue;
                    };
                    let d = gap(*q);
                    if crate::boolean::diag::on("LOOK_BB_TRACE") && d <= 1.0 {
                        eprintln!(
                            "BBNEAR p={p:?} face={face:?} id={id:#x} d={d:.3e} seg_gap={:.3e}",
                            point_segment_gap_uv(uv, sa, sb)
                        );
                    }
                    if d <= 1.0
                        && point_segment_gap_uv(uv, sa, sb) <= 1.0e-6
                        && nearest.is_none_or(|(_, best, _, _)| d < best)
                    {
                        nearest = Some((id, d, slot, uv));
                    }
                }
            }
        }
        let Some((id, distance, arc_slot, arc_uv)) = nearest else {
            super::witness::event("cover", "shared_edge_switch_no_curve"); // @witness(cover.shared_edge_switch_no_curve)
            continue;
        };
        // P': the curve end projected onto E on the arc's face (uv closest
        // point of the edge segment, evaluated), then placed on all four
        // faces by a 1D search along each face's own segment for E.
        let placed = (|| -> Option<([f64; 3], [[f64; 2]; 4])> {
            let mut uvs = [[0.0; 2]; 4];
            let face = faces[arc_slot];
            let leaf = leaves.get(face.0)?;
            let (_, sa, sb, _) = border_segment_at(leaf, face, switch.uv[arc_slot])?;
            let (dx, dy) = (sb[0] - sa[0], sb[1] - sa[1]);
            let length2 = dx * dx + dy * dy;
            if !(length2 > 0.0) {
                return None;
            }
            let t =
                (((arc_uv[0] - sa[0]) * dx + (arc_uv[1] - sa[1]) * dy) / length2).clamp(0.0, 1.0);
            let on_edge = [sa[0] + t * dx, sa[1] + t * dy];
            let point = surfaces.get(&face)?.subs(on_edge[0], on_edge[1]);
            let model = [point.x, point.y, point.z];
            for (slot, other) in faces.iter().enumerate() {
                if slot == arc_slot {
                    uvs[slot] = on_edge;
                    continue;
                }
                let leaf = leaves.get(other.0)?;
                let (_, oa, ob, _) = border_segment_at(leaf, *other, switch.uv[slot])?;
                uvs[slot] = invert_on_uv_segment(surfaces.get(other)?, oa, ob, model)?;
            }
            Some((model, uvs))
        })();
        let Some((model, uvs)) = placed else {
            super::witness::event("cover", "shared_edge_switch_unplaced"); // @witness(cover.shared_edge_switch_unplaced)
            continue;
        };
        if crate::boolean::diag::on("LOOK_BB_TRACE") {
            eprintln!(
                "BBSWITCH faces={faces:?} edges={edges:?} station={} p={p:?} id={id:#x} gap={distance:.3e} placed={model:?}",
                switch.station
            );
        }
        super::witness::event("cover", "shared_edge_switch_placed"); // @witness(cover.shared_edge_switch_placed)
        placed_switches.push(p);
        let p = model;
        for (slot, face) in faces.iter().enumerate() {
            let Some(arcs) = out.get_mut(face) else {
                continue;
            };
            for arc in arcs.iter_mut() {
                for index in 0..arc.ids.len() {
                    if arc.ids[index] == id {
                        if let Some(c) = arc.canonical.get_mut(index) {
                            *c = p;
                        }
                        if let Some(uv) = arc.points.get_mut(index) {
                            *uv = uvs[slot];
                        }
                    }
                }
            }
        }
        for edge in edges {
            let list = edge_points.entry(*edge).or_default();
            if !list.iter().any(|(existing, _)| *existing == id) {
                list.push((id, p));
            }
        }
    }
    let mut spike_serial: u64 = 0;
    main_lap("switches");
    // The faces of each authored edge, per leaf, built once: ascending face
    // order, each face's first loop position on the edge (what a scan of
    // every face of the leaf for every listed edge found).
    let mut adjacency: BTreeMap<
        usize,
        std::collections::HashMap<(usize, usize), Vec<(usize, usize)>>,
    > = BTreeMap::new();
    for ((leaf_index, lo, hi), points) in edge_points {
        let Some(leaf) = leaves.get(leaf_index) else {
            continue;
        };
        let faces_of = adjacency.entry(leaf_index).or_insert_with(|| {
            let mut map: std::collections::HashMap<(usize, usize), Vec<(usize, usize)>> =
                std::collections::HashMap::new();
            for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
                let loop_ = face.loop_();
                let count = loop_.len();
                let mut seen: std::collections::HashSet<(usize, usize)> =
                    std::collections::HashSet::new();
                for index in 0..count {
                    let (a, b) = (loop_[index], loop_[(index + 1) % count]);
                    let key = (a.min(b), a.max(b));
                    if seen.insert(key) {
                        map.entry(key).or_default().push((face_index, index));
                    }
                }
            }
            map
        });
        let on_edge = faces_of
            .get(&(lo.min(hi), lo.max(hi)))
            .cloned()
            .unwrap_or_default();
        for (face_index, position) in on_edge {
            let Some(face) = leaf.boundary().faces().get(face_index) else {
                continue;
            };
            let loop_ = face.loop_();
            let count = loop_.len();
            let key = (leaf_index, face_index as u32);
            let Some(loop_uv) = authored_loop_uv(leaf, FaceRef::new(key.0, key.1)) else {
                continue;
            };
            let (Some(&uv_a), Some(&uv_b)) =
                (loop_uv.get(position), loop_uv.get((position + 1) % count))
            else {
                continue;
            };
            let side = (0..4usize).find(|&side| {
                let on = |uv: [f64; 2]| match side {
                    0 => uv[0].abs() <= 1.0e-9,
                    1 => (uv[0] - 1.0).abs() <= 1.0e-9,
                    2 => uv[1].abs() <= 1.0e-9,
                    _ => (uv[1] - 1.0).abs() <= 1.0e-9,
                };
                on(uv_a) && on(uv_b)
            });
            // `None`: E is not a side of the face's unit square (a cap
            // triangle's diagonal, a planar polygon net edge); the spike is
            // placed on E's own uv segment and stepped toward the loop's uv
            // centroid, as the border points are.
            if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(key) {
                if let Ok(face_surface) = face_surface(leaf, FaceRef::new(key.0, key.1)) {
                    slot.insert(face_surface.surface);
                }
            }
            let Some(surface) = surfaces.get(&key) else {
                continue;
            };
            // The stretches of E the host's chords cover flip the host bit on
            // this face too (the spikes below split E at their ends). When E
            // lies on the host end to end (both its vertices on a host
            // surface to 1e-6 mm), the whole of E is where the leaves cross:
            // every 1-cell along it flips, including the pieces from E's own
            // vertices to the first chord end, or one closed crossing curve
            // (a section ring lying in an end face) would flip only in part.
            if let Some(pairs) = edge_pairs.get(&(leaf_index, lo, hi)) {
                let cells = edge_traces.entry(key).or_default();
                for (pair, host_leaf) in pairs {
                    cells.insert(*pair, *host_leaf);
                }
            }
            for (id, model) in &points {
                use truck_geometry::prelude::SearchNearestParameter;
                let target = Point3::new(model[0], model[1], model[2]);
                // The inversion is verified: it must evaluate back onto the
                // point (the degenerate-chart bound). An unhinted search on a
                // degenerate chart can stall at its start (power_unit m002:
                // seed 0x2d placed at u = 0.5002 on fan face 0:93, 4.4 mm from
                // its point, where its own arc has it at u = 0.7716). On a
                // miss the search is retried from a uv this face already
                // carries for the same id; failing that, no spike is placed.
                let verified = |uv: (f64, f64)| {
                    let p = surface.subs(uv.0, uv.1);
                    ((p.x - model[0]).powi(2) + (p.y - model[1]).powi(2) + (p.z - model[2]).powi(2))
                        .sqrt()
                        <= DEGENERATE_CORNER_SNAP
                };
                let check = !crate::boolean::diag::on("LOOK_NO_SPIKE_INVERSION_CHECK");
                // LOOK_CURVED_CHORD: a split point lies on E, the image of this
                // face's uv segment for E, so it is placed by a 1D search along
                // that segment first. An unconstrained search can return a
                // second, interior uv of the same point on a folded chart
                // (power_unit m002 face 0:93: v = 0.1946 for a point of its
                // v = 0 side), and forcing it onto the side then keeps the
                // wrong u (3.2 mm off).
                let on_segment = if curved_chord && check {
                    let at = |t: f64| {
                        (
                            uv_a[0] + t * (uv_b[0] - uv_a[0]),
                            uv_a[1] + t * (uv_b[1] - uv_a[1]),
                        )
                    };
                    let gap = |t: f64| {
                        let (u, v) = at(t);
                        let p = surface.subs(u, v);
                        (p.x - model[0]).powi(2)
                            + (p.y - model[1]).powi(2)
                            + (p.z - model[2]).powi(2)
                    };
                    let samples = 64usize;
                    let step = 1.0 / samples as f64;
                    let best = super::incidence::first_least_sample(samples, gap);
                    let (mut lo_t, mut hi_t) = ((best - step).max(0.0), (best + step).min(1.0));
                    (lo_t, hi_t) = super::incidence::golden_section(lo_t, hi_t, 80, &gap);
                    Some(at(0.5 * (lo_t + hi_t))).filter(|uv| verified(*uv))
                } else {
                    None
                };
                super::witness::event_if(
                    "cover",
                    "edge_split_spike_on_segment",
                    on_segment.is_some(),
                ); // @witness(cover.edge_split_spike_on_segment)
                   // The fallbacks run only when the segment search found no uv
                   // (the chosen uv is the same; they were computed for every
                   // point).
                let found = if on_segment.is_some() {
                    on_segment
                } else {
                    // The uv this face already carries for the id is its position
                    // on this face (identity by construction); on a folded chart
                    // a fresh search can find a second uv of the same point.
                    let hint = out.get(&key).and_then(|arcs| {
                        arcs.iter().find_map(|arc| {
                            arc.ids
                                .iter()
                                .position(|other| other == id)
                                .and_then(|index| arc.points.get(index))
                                .map(|uv| (uv[0], uv[1]))
                        })
                    });
                    let own = hint.filter(|uv| check && verified(*uv));
                    super::witness::event_if("cover", "edge_split_spike_own_uv", own.is_some()); // @witness(cover.edge_split_spike_own_uv)
                    let first = surface.search_nearest_parameter(target, None, 20);
                    // A failed check on the fresh search is counted but not acted
                    // on: refusing those spikes left edges unsplit (corner_fl
                    // m009, R3).
                    if check && own.is_none() {
                        super::witness::event_if(
                            "cover",
                            "edge_split_spike_inversion_unverified",
                            !first.is_some_and(verified),
                        ); // @witness(cover.edge_split_spike_inversion_unverified)
                    }
                    // LOOK_CURVED_CHORD: a fresh search that misses its point is
                    // retried from E's own uv segment at the point's chord-length
                    // fraction between E's two vertices (a degenerate fan chart
                    // near its apex stalls an unhinted search).
                    let first =
                        if curved_chord && check && own.is_none() && !first.is_some_and(verified) {
                            let vertices = leaf.boundary().vertices();
                            let from = vertices.get(loop_[position]).copied();
                            let to = vertices.get(loop_[(position + 1) % count]).copied();
                            let retry = from.zip(to).and_then(|(from, to)| {
                                let d = |p: [f64; 3]| {
                                    ((p[0] - model[0]).powi(2)
                                        + (p[1] - model[1]).powi(2)
                                        + (p[2] - model[2]).powi(2))
                                    .sqrt()
                                };
                                let (da, db) = (d(from), d(to));
                                if !(da + db > 0.0) {
                                    return None;
                                }
                                let t = da / (da + db);
                                let hint = (
                                    uv_a[0] + t * (uv_b[0] - uv_a[0]),
                                    uv_a[1] + t * (uv_b[1] - uv_a[1]),
                                );
                                surface
                                    .search_nearest_parameter(target, Some(hint), 50)
                                    .filter(|uv| verified(*uv))
                            });
                            // Still missing: the point lies on E, the image of this
                            // face's uv segment, so a 1D search along the segment
                            // (65 samples, then golden section around the best)
                            // cannot stall on a degenerate chart as a 2D one can.
                            let retry = retry.or_else(|| {
                                let at = |t: f64| {
                                    (
                                        uv_a[0] + t * (uv_b[0] - uv_a[0]),
                                        uv_a[1] + t * (uv_b[1] - uv_a[1]),
                                    )
                                };
                                let gap = |t: f64| {
                                    let (u, v) = at(t);
                                    let p = surface.subs(u, v);
                                    (p.x - model[0]).powi(2)
                                        + (p.y - model[1]).powi(2)
                                        + (p.z - model[2]).powi(2)
                                };
                                let samples = 64usize;
                                let step = 1.0 / samples as f64;
                                let best = super::incidence::first_least_sample(samples, gap);
                                let (mut lo_t, mut hi_t) =
                                    ((best - step).max(0.0), (best + step).min(1.0));
                                (lo_t, hi_t) =
                                    super::incidence::golden_section(lo_t, hi_t, 80, &gap);
                                let found =
                                    Some(at(0.5 * (lo_t + hi_t))).filter(|uv| verified(*uv));
                                super::witness::event_if(
                                    "cover",
                                    "edge_split_spike_segment_search",
                                    found.is_some(),
                                ); // @witness(cover.edge_split_spike_segment_search)
                                found
                            });
                            super::witness::event_if(
                                "cover",
                                "edge_split_spike_side_retry",
                                retry.is_some(),
                            ); // @witness(cover.edge_split_spike_side_retry)
                            retry.or(first)
                        } else {
                            first
                        };
                    own.or(first)
                };
                let Some((u, v)) = found else {
                    continue;
                };
                let mut on_edge = [u, v];
                let mut inward = [u, v];
                match side {
                    Some(0) => {
                        on_edge[0] = 0.0;
                        inward[0] = 1.0e-6;
                    }
                    Some(1) => {
                        on_edge[0] = 1.0;
                        inward[0] = 1.0 - 1.0e-6;
                    }
                    Some(2) => {
                        on_edge[1] = 0.0;
                        inward[1] = 1.0e-6;
                    }
                    Some(_) => {
                        on_edge[1] = 1.0;
                        inward[1] = 1.0 - 1.0e-6;
                    }
                    None => {
                        let (dx, dy) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
                        let length2 = dx * dx + dy * dy;
                        if !(length2 > 0.0) {
                            continue;
                        }
                        let t =
                            (((u - uv_a[0]) * dx + (v - uv_a[1]) * dy) / length2).clamp(0.0, 1.0);
                        if t <= 1.0e-9 || t >= 1.0 - 1.0e-9 {
                            continue;
                        }
                        on_edge = [uv_a[0] + t * dx, uv_a[1] + t * dy];
                        let n = loop_uv.len().max(1) as f64;
                        let centroid = [
                            loop_uv.iter().map(|p| p[0]).sum::<f64>() / n,
                            loop_uv.iter().map(|p| p[1]).sum::<f64>() / n,
                        ];
                        let (cx, cy) = (centroid[0] - on_edge[0], centroid[1] - on_edge[1]);
                        let norm = (cx * cx + cy * cy).sqrt();
                        if !(norm > 0.0) {
                            continue;
                        }
                        inward = [
                            on_edge[0] + 1.0e-6 * cx / norm,
                            on_edge[1] + 1.0e-6 * cy / norm,
                        ];
                        super::witness::event("cover", "edge_split_spike_off_side");
                        // @witness(cover.edge_split_spike_off_side)
                    }
                }
                let at_corner = [uv_a, uv_b].iter().any(|corner| {
                    (corner[0] - on_edge[0]).abs() <= 1.0e-9
                        && (corner[1] - on_edge[1]).abs() <= 1.0e-9
                });
                if at_corner
                    || !(0.0..=1.0).contains(&on_edge[0])
                    || !(0.0..=1.0).contains(&on_edge[1])
                {
                    continue;
                }
                let inner_point = surface.subs(inward[0], inward[1]);
                spike_serial += 1;
                super::witness::event("cover", "edge_split_spike"); // @witness(cover.edge_split_spike)
                out.entry(key).or_default().push(FaceArc {
                    points: vec![on_edge, inward],
                    ids: vec![*id, shared_arc_identity(0x00f0_0000 + spike_serial, 0)],
                    canonical: vec![*model, [inner_point.x, inner_point.y, inner_point.z]],
                    partner: None,
                    origin: None,
                    also: Vec::new(),
                });
            }
        }
    }
    // A curve that begins and ends at one identity with no interior is a
    // point contact (another leaf's corner or edge touching this face at a
    // single point): it splits nothing. Dropped, so a face that only has
    // such contacts is decided whole like any uncrossed face.
    // A point contact on the face's border still splits the border there
    // (its neighbour across that edge carries the same identity): it becomes
    // a spike (the point, then one millionth toward the face's interior),
    // which the arrangement inserts into the ring and the remap drops as a
    // slit. One inside the face splits nothing and is dropped.
    // The border is the unit square's sides and, on a face whose authored
    // loop runs diagonally in parameter space (a fan triangle), the loop's
    // own segments: the neighbour across such a segment splits it at the
    // point too.
    let mut point_serial: u64 = 0;
    main_lap("edge_points");
    for (key, arcs) in out.iter_mut() {
        let loop_uv = leaves
            .get(key.0)
            .and_then(|leaf| authored_loop_uv(leaf, FaceRef::new(key.0, key.1)));
        // Ends of the arcs with real extent (more than 1e-6 in uv; a
        // two-seed sliver at one point is dropped downstream): a border
        // point one of them ends at is already split there by that arc.
        let arc_ends: Vec<[f64; 2]> = arcs
            .iter()
            .filter(|arc| {
                let Some(first) = arc.points.first() else {
                    return false;
                };
                arc.points.iter().any(|point| {
                    (point[0] - first[0]).abs() > 1.0e-6 || (point[1] - first[1]).abs() > 1.0e-6
                })
            })
            .flat_map(|arc| arc.points.first().into_iter().chain(arc.points.last()))
            .copied()
            .collect();
        let centre = loop_uv
            .as_ref()
            .map(|uv| {
                let n = uv.len().max(1) as f64;
                [
                    uv.iter().map(|p| p[0]).sum::<f64>() / n,
                    uv.iter().map(|p| p[1]).sum::<f64>() / n,
                ]
            })
            .unwrap_or([0.5, 0.5]); // @allow(R2-semantic-default): the unit-square centre is the inward direction of a netless face
        let mut spikes: Vec<FaceArc> = Vec::new();
        arcs.retain(|arc| {
            let degenerate = arc.points.len() <= 2
                && arc.ids.first().is_some()
                && arc.ids.first() == arc.ids.last();
            if !degenerate {
                return true;
            }
            crate::boolean::witness::event("cover", "point_contact_arc_dropped"); // @witness(cover.point_contact_arc_dropped)
            let (Some(&uv), Some(&id), Some(&model)) =
                (arc.points.first(), arc.ids.first(), arc.canonical.first())
            else {
                return false;
            };
            let on_square = uv[0].abs() <= 1.0e-9
                || (uv[0] - 1.0).abs() <= 1.0e-9
                || uv[1].abs() <= 1.0e-9
                || (uv[1] - 1.0).abs() <= 1.0e-9;
            let split_already = arc_ends
                .iter()
                .any(|end| (end[0] - uv[0]).abs() <= 1.0e-9 && (end[1] - uv[1]).abs() <= 1.0e-9);
            super::witness::event_if("cover", "point_contact_at_arc_end", split_already); // @witness(cover.point_contact_at_arc_end)
            let on_segment = !on_square
                && !split_already
                && loop_uv.as_ref().is_some_and(|loop_uv| {
                    let count = loop_uv.len();
                    count >= 3
                        && (0..count).any(|index| {
                            point_segment_gap_uv(uv, loop_uv[index], loop_uv[(index + 1) % count])
                                <= 1.0e-9
                        })
                });
            super::witness::event_if("cover", "point_contact_on_loop_segment", on_segment); // @witness(cover.point_contact_on_loop_segment)
            let on_border = (on_square && !split_already) || on_segment;
            if on_border && !spikes.iter().any(|spike| spike.ids.first() == Some(&id)) {
                let (dx, dy) = (centre[0] - uv[0], centre[1] - uv[1]);
                let norm = (dx * dx + dy * dy).sqrt();
                if norm > 0.0 {
                    point_serial += 1;
                    let inward = [uv[0] + 1.0e-6 * dx / norm, uv[1] + 1.0e-6 * dy / norm];
                    spikes.push(FaceArc {
                        points: vec![uv, inward],
                        ids: vec![id, shared_arc_identity(0x00d0_0000 + point_serial, 0)],
                        canonical: vec![model, model],
                        partner: None,
                        origin: None,
                        also: Vec::new(),
                    });
                }
            }
            false
        });
        arcs.extend(spikes);
    }
    if !crate::boolean::diag::on("LOOK_NO_COPLANAR_IMPRINT") {
        coplanar_imprint(
            leaves,
            Some(&mut out),
            &mut imprint_bow,
            None,
            None,
            &replaceable,
            &trace.seeds,
            &seed_ids,
            &seed_models,
            table
                .overlay
                .as_ref()
                .map(|plan| (plan, &table.realizations)),
        );
    }
    // P2/P4: one own-face splitter reads the frozen lists (split_own_faces,
    // below); the per-producer splitters (overlay border, support stretch,
    // share_edge_splits, cross-leaf splits) are gone.
    main_lap("per_face_finish");
    out.retain(|_, arcs| !arcs.is_empty());
    let audit = super::diag::on("LOOK_COPY_AUDIT");
    let invariants = super::diag::on("LOOK_IDENTITY_INVARIANTS");
    if invariants {
        let (worst, over) = table.diameter_census(trace, tau_in);
        let vertex_eta = table
            .vertex_grades
            .values()
            .filter_map(|grade| {
                if let P2Grade::Snapped { eta } = grade {
                    Some(*eta)
                } else {
                    None
                }
            })
            .fold(0.0_f64, f64::max);
        eprintln!(
            "INVARIANTS K5 classes={} diameter_max={worst:.3e} over_tau={over} vertex_snap_max={vertex_eta:.3e}",
            table.members.len()
        );
    }
    let mut diverged: BTreeSet<usize> = BTreeSet::new();
    let mut previous: Option<super::identity_table::InvariantCounts> = None;
    // LOOK_TRACK_ID=<hex id>@<leaf>:<face>: where that id sits on that face
    // after every pass (diagnostic: finds the pass that moves or mints it).
    let track: Option<(u64, (usize, u32))> = std::env::var("LOOK_TRACK_ID").ok().and_then(|spec| {
        let (id, face) = spec.split_once('@')?;
        let (leaf, face) = face.split_once(':')?;
        Some((
            u64::from_str_radix(id.trim_start_matches("0x"), 16).ok()?,
            (leaf.parse().ok()?, face.parse().ok()?),
        ))
    });
    // P4 census (LOOK_PASS_EFFECT=1): which passes change the arcs at all; a
    // pass that never changes them under the authorities is deleted.
    let pass_effect = super::diag::on("LOOK_PASS_EFFECT");
    let mut pass_hash: Option<u64> = None;
    main_lap("coplanar_imprint");
    let pass_timing = super::diag::on("LOOK_TABLE_TIMING");
    let mut pass_clock = std::time::Instant::now();
    // The table's lists as this cover extends them (table_point_rules adds
    // arc ends on edges): a working copy, because the pass-trace closure
    // below holds the table immutably.
    let mut edge_lists = table.edge_lists.clone();
    let mut stage = |name: &str, out: &BTreeMap<(usize, u32), Vec<FaceArc>>, last: bool| {
        if pass_timing {
            eprintln!(
                "PASSTIME {name} {:.1} ms",
                pass_clock.elapsed().as_secs_f64() * 1e3
            );
            pass_clock = std::time::Instant::now();
        }
        if pass_effect {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for (face, arcs) in out {
                face.hash(&mut h);
                for arc in arcs {
                    arc.ids.hash(&mut h);
                    for uv in &arc.points {
                        uv[0].to_bits().hash(&mut h);
                        uv[1].to_bits().hash(&mut h);
                    }
                }
            }
            let now = h.finish();
            if pass_hash.is_some_and(|before| before != now) {
                eprintln!("PASSEFFECT {name} changed");
            }
            pass_hash = Some(now);
        }
        if let Some((id, face)) = track {
            let places: Vec<String> = out
                .get(&face)
                .into_iter()
                .flatten()
                .flat_map(|arc| {
                    arc.ids
                        .iter()
                        .zip(&arc.points)
                        .zip(&arc.canonical)
                        .filter(|((x, _), _)| **x == id)
                        .map(move |((_, uv), model)| {
                            format!(
                                "arc={:?} n={} uv={uv:?} model={model:?}",
                                arc.origin,
                                arc.ids.len()
                            )
                        })
                })
                .collect();
            eprintln!("TRACKID pass={name} {places:?}");
        }
        if audit {
            copy_audit(out, name, &mut diverged, last);
        }
        // Runtime invariants K1-K3 after each pass (proposition Â§6): decides
        // nothing; a count that rises names the pass that broke it.
        if invariants {
            let counts = super::identity_table::check_invariants(
                table,
                out.iter().flat_map(|(face, arcs)| {
                    arcs.iter().map(move |arc| super::identity_table::ArcView {
                        face: *face,
                        origin: arc.origin.map(|origin| origin.0),
                        ids: &arc.ids,
                        points: &arc.points,
                    })
                }),
                std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                    .ok()
                    .as_deref()
                    == Some(name),
            );
            let mark = match previous {
                Some(before) if before != counts => " CHANGED",
                _ => "",
            };
            eprintln!(
                "INVARIANTS pass={name} K1_foreign_seed_ids={} minted[arc,triple,local,fallback,other]={:?} K2_two_places={} K3_copy_mismatch={}{mark}",
                counts.foreign_seed_ids, counts.minted, counts.two_places, counts.copy_mismatch
            );
            previous = Some(counts);
        }
    };
    stage("built", &out, false);
    // P2 table mode: one name per point, as the table decided it.
    {
        let renamed = edge_lists.apply_renames(&table.incidence, &mut out);
        super::witness::event_by("cover", "table_renamed", renamed as u64); // @witness(cover.table_renamed)
        stage("table_renames", &out, false);
        let (joined, ambiguous) =
            super::incidence::join_arc_ends_to_lists(&table.incidence, &edge_lists, &mut out);
        super::witness::event_by("cover", "arc_end_joined_to_list", joined as u64); // @witness(cover.arc_end_joined_to_list)
        super::witness::event_by("cover", "arc_end_join_ambiguous", ambiguous as u64); // @witness(cover.arc_end_join_ambiguous)
        stage("arc_end_join", &out, false);
        // I6: a run along another leaf's edge is that edge's list (on by
        // default; LOOK_NO_FOREIGN_RUNS=1 for A/B)
        let (inserted, unverified) = if !crate::boolean::diag::on("LOOK_NO_FOREIGN_RUNS") {
            super::incidence::complete_foreign_runs(&table.incidence, leaves, &edge_lists, &mut out)
        } else {
            (0, 0)
        };
        super::witness::event_by("cover", "foreign_run_replaced", inserted as u64); // @witness(cover.foreign_run_replaced)
        super::witness::event_by("cover", "foreign_run_left_unverified", unverified as u64); // @witness(cover.foreign_run_left_unverified)
        stage("complete_foreign_runs", &out, false);
        // P2/P4: the table decides vertex and edge incidence of arc points
        // (replaces the corner snap, the incident-side placement and the
        // dangling-end snap, each of which decided it with its own tolerance)
        // LOOK_NO_TABLE_POINT_RULES=1 skips the step (A/B only: the passes it
        // replaced are deleted, so this is the bare table, not the old path)
        let (to_vertex, to_edge) = if crate::boolean::diag::on("LOOK_NO_TABLE_POINT_RULES") {
            (0, 0)
        } else {
            super::incidence::table_point_rules(
                &table.incidence,
                leaves,
                &table.vertex_ids,
                &mut edge_lists,
                &mut out,
            )
        };
        super::witness::event_by("cover", "arc_point_is_vertex", to_vertex as u64); // @witness(cover.arc_point_is_vertex)
        super::witness::event_by("cover", "arc_end_listed_on_edge", to_edge as u64); // @witness(cover.arc_end_listed_on_edge)
        stage("table_point_rules", &out, false);
        // Rule B lists the first fresh exit name on an edge; another fresh
        // exit at the same point (the neighbouring face's march leaving
        // through it) takes that name here, so the point has one name on every
        // face. Restricted to fresh exit names: other ends were named by their
        // construction and must not be renamed onto points listed after it.
        if !super::incidence::reconcile_off(super::incidence::Reconcile::W1)
            && !fresh_exit_ids.is_empty()
        {
            let (joined, ambiguous) = super::incidence::join_arc_ends_to_lists_only(
                &table.incidence,
                &edge_lists,
                &mut out,
                Some(&fresh_exit_ids),
            );
            super::witness::event_by("cover", "arc_end_joined_late", joined as u64); // @witness(cover.arc_end_joined_late)
            super::witness::event_by("cover", "arc_end_join_late_ambiguous", ambiguous as u64); // @witness(cover.arc_end_join_late_ambiguous)
            stage("arc_end_join_late", &out, false);
        }
    }
    // P2 shadow (incidence authority plan): the arcs as built, before any pass.
    let built_snapshot = super::diag::on("LOOK_INCIDENCE_SHADOW").then(|| out.clone());
    weld_triple_points_with(&mut out, Some(&*surfaces));
    stage("weld_triple_points", &out, false);
    weld_coincident_arc_points(&mut out);
    stage("weld_coincident_arc_points", &out, false);
    // P4: the table owns every edge-list point ON THE FACES OF THAT EDGE
    // (split_own_faces places it there); elsewhere (a seed of another leaf
    // interior to this face) the reconcilers keep their job (unit test
    // u1_the_trace_owns_a_partner_seed_across_two_arcs).
    let mut owned_on: rustc_hash::FxHashSet<((usize, u32), u64)> = rustc_hash::FxHashSet::default();
    let mut owned: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
    let mut edge_faces_buf: Vec<(usize, u32)> = Vec::new();
    for (key, points) in edge_lists.edges() {
        edge_faces_buf.clear();
        if let Some(curve) = table.incidence.edge(*key) {
            for side in curve.sides() {
                let face = (key.leaf, side.face);
                if table.incidence.region(face).is_some() {
                    edge_faces_buf.push(face);
                }
            }
        }
        if edge_faces_buf.is_empty() {
            continue;
        }
        for q in points {
            owned.insert(q.id);
            for &face in &edge_faces_buf {
                owned_on.insert((face, q.id));
            }
        }
    }
    let coplanar = if crate::boolean::diag::on("LOOK_NO_COPLANAR_TAGS") {
        BTreeSet::new()
    } else {
        coplanar_face_pairs(leaves)
    };
    if !crate::boolean::diag::on("LOOK_NO_COPLANAR_TJ") {
        insert_arc_t_junctions_with(&mut out, &coplanar);
    } else {
        insert_arc_t_junctions(&mut out);
    }
    stage("insert_arc_t_junctions", &out, false);
    // The table merges coincident names only on edge lists; two shared
    // names at one point interior to a face (on no list) are merged here,
    // when they coincide exactly. `LOOK_NO_POINT_UNIFY=1` skips it.
    if !crate::boolean::diag::on("LOOK_NO_POINT_UNIFY") {
        unify_coincident_shared_points(&owned, &mut out);
    }
    stage("unify_coincident_shared_points", &out, false);
    clamp_arc_points_onto_square(&mut out);
    stage("clamp_arc_points_onto_square", &out, false);
    {
        let (added, unplaced) =
            super::incidence::split_own_faces(&table.incidence, &edge_lists, &mut out);
        super::witness::event_by("cover", "own_face_splits", added as u64); // @witness(cover.own_face_splits)
        super::witness::event_by("cover", "own_face_splits_unplaced", unplaced as u64); // @witness(cover.own_face_splits_unplaced)
        stage("split_own_faces", &out, false);
    }
    // Theory doc A2: the ends split_own_faces creates or cuts are T-junctions
    // too. Without a second pass, an arc end lying on another arc of the face
    // (drivetrain m017 face 11:19: ends 0x545/0x546 within 1e-16 uv of an
    // imprint chord) is never inserted, and the two copies of one line enclose
    // a zero-area sliver (a slit at R3). The strict rule only (uv gap <=
    // 1e-9), applied to every copy by segment ids.
    if !crate::boolean::diag::on("LOOK_NO_LATE_TJ") {
        insert_arc_t_junctions(&mut out);
        stage("insert_arc_t_junctions_late", &out, false);
    }
    drop_coincident_runs_with(&mut out, &coplanar);
    stage("drop_coincident_runs", &out, false);
    // Uv re-projection covers points a pass moves; two copies of a
    // point that no pass moved (a partner seed interior to the face) can
    // still differ in uv by rounding, and this pass gives them one place.
    // `LOOK_NO_PLACEMENT_UNIFY=1` skips it.
    if !crate::boolean::diag::on("LOOK_NO_PLACEMENT_UNIFY") {
        with_table_points_frozen(&owned_on, &mut out, |out| {
            unify_face_placements(surfaces, out)
        });
        stage("unify_face_placements", &out, false);
    }
    drop_duplicate_arcs(&mut out);
    stage("drop_duplicate_arcs", &out, true);
    // R3's pairing condition per edge (diagnostic, LOOK_PAIR_EDGES=N): the
    // two own faces of every authored edge split it at the same names.
    if let Some(print) = std::env::var("LOOK_PAIR_EDGES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        let (checked, differing) = super::incidence::compare_own_copies(
            &table.incidence,
            leaves,
            &edge_lists,
            &out,
            print,
        );
        eprintln!("PAIRS summary checked={checked} differing={differing}");
    }
    // Invariant checks, always counted as witnesses (LOOK_CHECKS=N prints
    // N examples each): I-1 one point per name, I-4 one name set per arc.
    {
        let print = std::env::var("LOOK_CHECKS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        let (names, over) =
            super::incidence::check_class_diameters(&trace.seeds, &table.ids, &edge_lists, print);
        let (arcs, differ) = super::incidence::check_arc_copies(&out, print);
        if print > 0 {
            eprintln!(
                "CHECKS i1 names={names} over_band={over} i4 arcs={arcs} copies_differ={differ}"
            );
        }
    }
    // I-K2 (diagnostic, LOOK_IK2=N prints N differing copies): every copy of
    // an authored edge carries exactly the table's list.
    if let Some(print) = std::env::var("LOOK_IK2")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        let (checked, differing) =
            super::incidence::check_edge_copies(&table.incidence, leaves, &edge_lists, &out, print);
        eprintln!("IK2 summary checked={checked} differing={differing}");
        super::witness::event_by("cover", "ik2_copies_differing", differing as u64);
        // @witness(cover.ik2_copies_differing)
    }
    // G1-G4 (identity_census): always recorded as witness counts, so every
    // sweep row carries them; the line and examples are diagnostics.
    {
        let geometric = super::identity_census::geometric_census(
            leaves,
            surfaces,
            &out,
            std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                .ok()
                .as_deref()
                == Some("G"),
        );
        super::identity_census::record_witness(&geometric);
        if super::diag::on("LOOK_IDENTITY_INVARIANTS") {
            eprintln!("INVARIANTS G {}", geometric.line());
        }
        // G5 segment realization (decides nothing). Opt-in (`LOOK_G5=1`): up
        // to 4 s on a 185k-segment hypercar brakes member.
        if crate::boolean::diag::on("LOOK_G5") {
            let started = std::time::Instant::now();
            let authority = &table.incidence;
            let segments = super::identity_census::segment_census(
                authority,
                leaves,
                surfaces,
                &out,
                std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                    .ok()
                    .as_deref()
                    == Some("G5"),
            );
            super::identity_census::record_segment_witness(&segments);
            if super::diag::on("LOOK_IDENTITY_INVARIANTS") {
                eprintln!(
                    "INVARIANTS {} ms={}",
                    segments.line(),
                    started.elapsed().as_millis()
                );
            }
        }
    }
    if super::diag::on("LOOK_INCIDENCE_SHADOW") {
        eprintln!("{}", super::incidence::shadow_census(leaves));
        if let Some(built) = built_snapshot.as_ref() {
            eprintln!("{}", super::incidence::split_census(leaves, built, &out));
        }
        eprintln!(
            "{}",
            super::incidence::edge_copy_census(&table.incidence, leaves, &out)
        );
        eprintln!(
            "{}",
            super::incidence::edge_list_census(&edge_lists, &table.incidence, leaves, &out)
        );
    }
    if super::diag::on("LOOK_IDENTITY_INVARIANTS") {
        let (checked, disagree) = subdivision_census(
            leaves,
            &out,
            std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                .ok()
                .as_deref()
                == Some("K6"),
        );
        eprintln!("INVARIANTS K6 shared_edges={checked} split_sets_differ={disagree}");
        let (net_edges, curve_differ, curve_worst, curve_examples) =
            super::plane_overlay::edge_curve_agreement(leaves);
        eprintln!(
            "INVARIANTS E1 net_edges={net_edges} curves_differ={curve_differ} worst={curve_worst:.3e} examples={curve_examples:?}"
        );
        let (cross, cross_differ) = cross_leaf_subdivision_census(
            leaves,
            &out,
            std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
                .ok()
                .as_deref()
                == Some("K6X"),
        );
        eprintln!("INVARIANTS K6X edge_on_face_arcs={cross} missing_splits={cross_differ}");
        let examples = std::env::var("LOOK_IDENTITY_INVARIANT_EXAMPLES")
            .ok()
            .as_deref()
            == Some("K6S");
        let report = super::support_audit::census(leaves, &out, examples);
        eprintln!("INVARIANTS K6S {}", report.line());
    }
    if super::diag::on("LOOK_PLANE_OVERLAY") {
        let overlay = super::plane_overlay::build_with(leaves, Some(&table.vertex_ids));
        eprintln!("INVARIANTS PLANE_OVERLAY {}", overlay.stats.line());
        for (index, group) in overlay.groups.iter().enumerate() {
            if let Some(refusal) = &group.refused {
                let sides: usize = group.regions.iter().map(|region| region.sides.len()).sum();
                eprintln!(
                    "OVERLAY group={index} refused={refusal:?} regions={} sides={sides}",
                    group.regions.len()
                );
            }
        }
    }
    if super::diag::on("LOOK_IDENTITY_TABLE_AUDIT") {
        identity_table_audit(leaves, &trace.seeds, &seed_ids, &seed_models, &out);
    }
    if super::diag::on("LOOK_IDENTITY_CENSUS") {
        identity_census(leaves, tau_in, &out);
    }
    if super::diag::on("LOOK_COINCIDENCE_CENSUS") {
        super::coincidence::census(leaves, &coplanar);
    }
    if super::diag::on("LOOK_RECIPE_CENSUS") {
        recipe_census(leaves);
    }
    // I-2 (one place): see incidence::check_one_place.
    {
        let show = std::env::var("LOOK_TWO_PLACES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        super::incidence::check_one_place(&table.incidence, &out, show);
        // I-5: every arc end on a face side carries the record's incidence for
        // that side's edge.
        let show5 = std::env::var("LOOK_CHECK_I5")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(0);
        super::incidence::check_end_attachment(&table.incidence, &edge_lists, &out, show5);
    }
    if super::diag::on("LOOK_FACE_ARCS") {
        // LOOK_FACE_ARCS_FULL=1 adds every point, identity and model point.
        let full = super::diag::on("LOOK_FACE_ARCS_FULL");
        for (face, arcs) in &out {
            if !super::diag::face("LOOK_FACE_ARCS", face.0, face.1) {
                continue;
            }
            for arc in arcs {
                eprintln!(
                    "FACEARC {face:?} origin={:?} partner={:?} n={} ends={:x?}/{:x?} uv0={:?} uv1={:?}",
                    arc.origin,
                    arc.partner,
                    arc.points.len(),
                    arc.ids.first(),
                    arc.ids.last(),
                    arc.points.first(),
                    arc.points.last()
                );
                if full {
                    eprintln!(
                        "FACEARC_FULL {face:?} ids={:x?} uv={:?} model={:?}",
                        arc.ids, arc.points, arc.canonical
                    );
                }
            }
        }
    }
    if crate::boolean::diag::on("LOOK_DANGLING_TRACE") {
        // Arc ends that meet neither another arc's end (by identity) nor the
        // unit-square boundary of their face: dead ends that leave a slit.
        let mut bins: BTreeMap<String, usize> = BTreeMap::new();
        let mut shown = 0usize;
        for (face, arcs) in &out {
            let mut end_uses: BTreeMap<u64, usize> = BTreeMap::new();
            for arc in arcs {
                for id in [arc.ids.first(), arc.ids.last()].into_iter().flatten() {
                    *end_uses.entry(*id).or_default() += 1;
                }
                for id in arc.ids.iter().skip(1).take(arc.ids.len().saturating_sub(2)) {
                    *end_uses.entry(*id).or_default() += 1;
                }
            }
            for arc in arcs {
                let chord = arc.points.len() == 2;
                for (id, uv) in [
                    (arc.ids.first(), arc.points.first()),
                    (arc.ids.last(), arc.points.last()),
                ] {
                    let (Some(id), Some(uv)) = (id, uv) else {
                        continue;
                    };
                    let gap = uv[0]
                        .abs()
                        .min((1.0 - uv[0]).abs())
                        .min(uv[1].abs())
                        .min((1.0 - uv[1]).abs());
                    let shared = end_uses.get(id).copied().unwrap_or(0) > 1;
                    if shared || gap <= 1.0e-9 {
                        continue;
                    }
                    let bin = format!(
                        "{} gap{}",
                        if chord { "chord" } else { "curve" },
                        if gap < 1e-6 {
                            "<1e-6"
                        } else if gap < 1e-3 {
                            "<1e-3"
                        } else {
                            ">=1e-3"
                        }
                    );
                    *bins.entry(bin).or_default() += 1;
                    if shown < 8 {
                        shown += 1;
                        eprintln!("DANGLING face={face:?} id={id:#x} uv={uv:?} gap={gap:e} chord={chord} origin={:?}", arc.origin);
                    }
                }
            }
        }
        for (bin, count) in &bins {
            eprintln!("DANGLING bin {bin} = {count}");
        }
    }
    out
}

/// The largest gap between a polyline's points and another polyline,
/// both in face uv.
fn polyline_gap_uv(points: &[[f64; 2]], other: &[[f64; 2]]) -> f64 {
    points
        .iter()
        .map(|&point| {
            other
                .windows(2)
                .map(|pair| point_segment_gap_uv(point, pair[0], pair[1]))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// Two arcs on one face that both run between the same two shared
/// identities (no other shared identity between) along one path are one
/// cut of that face there: kept twice, the run is a slit whose 1-cells one
/// fragment uses both ways (corner_fl m015 face 1:56: arcs 633 against 0:254
/// and 835 against 19:22, coplanar faces of two leaves, both from 0x159 to
/// 0x19). The run is cut out of the later arc; the ratio of the paths' gap
/// to the run's chord is at most `COINCIDENT_RUN_RATIO`.
/// The gap-to-chord ratio at or below which two runs of different arcs on
/// one face are one path: rounding (corner_fl m015: 1e-11). Two distinct
/// curves between the same two points can be a thin lens (corner_rl m011:
/// arcs 149 and 158, 0.015 mm apart over 1.4 mm, ratio 5e-3), so this is
/// not the retrace sag ratio.
const COINCIDENT_RUN_RATIO: f64 = 1.0e-6;

#[cfg(test)]
fn drop_coincident_runs(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    drop_coincident_runs_with(out, &BTreeSet::new());
}

/// The run gap-to-chord ratio for arcs whose partner faces are tagged
/// coplanar: one curve marched against two coincident planes, so their
/// polylines differ by chord sag (the retrace ratio), not only rounding.
const COPLANAR_RUN_RATIO: f64 = INTERIOR_RETRACE_RATIO;

/// Exact squared distance from `p` to the 2-D segment `a -> b`.
#[inline]
fn point_segment_gap_uv_sq(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let ex = a[0] + t * dx - p[0];
    let ey = a[1] + t * dy - p[1];
    ex * ex + ey * ey
}

/// True iff every point of `points` lies within `max_gap` of `other` (i.e.
/// `polyline_gap_uv(points, other) <= max_gap`), short-circuiting immediately
/// on UV bbox separation or on the first point (testing midpoint first) whose
/// distance to `other` exceeds `max_gap`.
fn polyline_gap_uv_within(points: &[[f64; 2]], other: &[[f64; 2]], max_gap: f64) -> bool {
    if points.is_empty() {
        return true;
    }
    if other.len() < 2 {
        return false;
    }
    let (mut olo_u, mut ohi_u, mut olo_v, mut ohi_v) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for p in other {
        olo_u = olo_u.min(p[0]);
        ohi_u = ohi_u.max(p[0]);
        olo_v = olo_v.min(p[1]);
        ohi_v = ohi_v.max(p[1]);
    }
    let lo_u = olo_u - max_gap;
    let hi_u = ohi_u + max_gap;
    let lo_v = olo_v - max_gap;
    let hi_v = ohi_v + max_gap;
    for p in points {
        if p[0] < lo_u || p[0] > hi_u || p[1] < lo_v || p[1] > hi_v {
            return false;
        }
    }
    let max_gap2 = max_gap * max_gap;
    let seg_count = other.len() - 1;
    let seg_ok = |point: [f64; 2], s: usize| -> bool {
        let a = other[s];
        let b = other[s + 1];
        let min_u = a[0].min(b[0]) - max_gap;
        let max_u = a[0].max(b[0]) + max_gap;
        if point[0] < min_u || point[0] > max_u {
            return false;
        }
        let min_v = a[1].min(b[1]) - max_gap;
        let max_v = a[1].max(b[1]) + max_gap;
        if point[1] < min_v || point[1] > max_v {
            return false;
        }
        point_segment_gap_uv_sq(point, a, b) <= max_gap2
    };
    let point_ok = |point: [f64; 2], last_seg: &mut usize| -> bool {
        let cur = *last_seg;
        if seg_ok(point, cur) {
            return true;
        }
        let max_d = cur.max(seg_count - 1 - cur);
        for d in 1..=max_d {
            if cur + d < seg_count && seg_ok(point, cur + d) {
                *last_seg = cur + d;
                return true;
            }
            if d <= cur && seg_ok(point, cur - d) {
                *last_seg = cur - d;
                return true;
            }
        }
        false
    };
    let mid = points.len() / 2;
    let mut mid_seg = 0usize;
    if !point_ok(points[mid], &mut mid_seg) {
        return false;
    }
    // Walk outward from `mid` so `last_seg` tracks adjacent segments in O(1)
    // along both forward and reversed coincident runs.
    let mut seg = mid_seg;
    for &point in &points[mid + 1..] {
        if !point_ok(point, &mut seg) {
            return false;
        }
    }
    seg = mid_seg;
    for &point in points[..mid].iter().rev() {
        if !point_ok(point, &mut seg) {
            return false;
        }
    }
    true
}

fn drop_coincident_runs_with(
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
) {
    let mut cut = 0u64;
    let mut hit_stamp: Vec<u32> = Vec::new();
    let mut hit_count: Vec<u32> = Vec::new();
    let mut candidates: Vec<usize> = Vec::new();
    let mut shared: Vec<usize> = Vec::new();
    let mut stamp: u32 = 0;
    for arcs in out.values_mut() {
        if arcs.len() < 2 {
            continue;
        }
        // id -> the earlier kept arcs carrying it (each once). Processing
        // remaining arcs from a LIFO work stack (`work`) and appending admitted
        // arcs to `kept` preserves the exact traversal order of removing/inserting
        // at `index` in O(1) without O(N) tail shifts.
        let total = arcs.len();
        let mut work: Vec<FaceArc> = std::mem::take(arcs);
        work.reverse();
        let mut kept: Vec<FaceArc> = Vec::with_capacity(total);
        let mut carriers: rustc_hash::FxHashMap<u64, Vec<usize>> = rustc_hash::FxHashMap::default();
        let mut first_pos_maps: Vec<Option<rustc_hash::FxHashMap<u64, usize>>> =
            Vec::with_capacity(total);
        let admit = |carriers: &mut rustc_hash::FxHashMap<u64, Vec<usize>>,
                     first_pos_maps: &mut Vec<Option<rustc_hash::FxHashMap<u64, usize>>>,
                     arc: &FaceArc,
                     position: usize| {
            let map = if arc.ids.len() > 16 {
                let mut m = rustc_hash::FxHashMap::with_capacity_and_hasher(
                    arc.ids.len(),
                    Default::default(),
                );
                for (pos, id) in arc.ids.iter().enumerate() {
                    m.entry(*id).or_insert(pos);
                }
                Some(m)
            } else {
                None
            };
            first_pos_maps.push(map);
            for id in &arc.ids {
                let list = carriers.entry(*id).or_default();
                if list.last() != Some(&position) {
                    list.push(position);
                }
            }
        };
        if let Some(first) = work.pop() {
            admit(&mut carriers, &mut first_pos_maps, &first, 0);
            kept.push(first);
        }
        while let Some(b) = work.pop() {
            let kept_len = kept.len();
            let mut replaced: Option<Vec<FaceArc>> = None;
            let mut extra: Vec<(usize, Vec<(u64, u64)>, usize)> = Vec::new();
            if hit_stamp.len() < kept_len {
                hit_stamp.resize(kept_len, 0);
                hit_count.resize(kept_len, 0);
            }
            stamp = stamp.wrapping_add(1);
            if stamp == 0 {
                hit_stamp.fill(0);
                stamp = 1;
            }
            candidates.clear();
            for id in &b.ids {
                for &earlier in carriers.get(id).into_iter().flatten() {
                    if hit_stamp[earlier] != stamp {
                        hit_stamp[earlier] = stamp;
                        hit_count[earlier] = 1;
                    } else {
                        hit_count[earlier] += 1;
                        if hit_count[earlier] == 2 {
                            candidates.push(earlier);
                        }
                    }
                }
            }
            candidates.sort_unstable();
            let in_b_set: Option<rustc_hash::FxHashSet<u64>> =
                if !candidates.is_empty() && b.ids.len() > 16 {
                    Some(b.ids.iter().copied().collect())
                } else {
                    None
                };
            'earlier: for &earlier in &candidates {
                let a = &kept[earlier];
                let first_in_a_map = first_pos_maps[earlier].as_ref();
                let pos_in_a = |id: u64| -> Option<usize> {
                    match first_in_a_map {
                        Some(m) => m.get(&id).copied(),
                        None => a.ids.iter().position(|&x| x == id),
                    }
                };
                let b_contains = |id: u64| -> bool {
                    match &in_b_set {
                        Some(s) => s.contains(&id),
                        None => b.ids.contains(&id),
                    }
                };
                shared.clear();
                for (position, &id) in b.ids.iter().enumerate() {
                    if pos_in_a(id).is_some() {
                        shared.push(position);
                    }
                }
                for pair in shared.windows(2) {
                    let (from_b, to_b) = (pair[0], pair[1]);
                    let (Some(from_a), Some(to_a)) =
                        (pos_in_a(b.ids[from_b]), pos_in_a(b.ids[to_b]))
                    else {
                        continue;
                    };
                    let (low_a, high_a) = (from_a.min(to_a), from_a.max(to_a));
                    if high_a == low_a || a.ids[low_a + 1..high_a].iter().any(|&id| b_contains(id))
                    {
                        continue;
                    }
                    let run_b = &b.points[from_b..=to_b];
                    let run_a = &a.points[low_a..=high_a];
                    let chord = {
                        let (p, q) = (run_b[0], run_b[run_b.len() - 1]);
                        (p[0] - q[0]).hypot(p[1] - q[1])
                    };
                    if !(chord > 0.0) {
                        continue;
                    }
                    let limit = if partners_coplanar(coplanar, a, &b) {
                        COPLANAR_RUN_RATIO
                    } else {
                        COINCIDENT_RUN_RATIO
                    };
                    let max_gap = limit * chord;
                    if !polyline_gap_uv_within(run_b, run_a, max_gap)
                        || !polyline_gap_uv_within(run_a, run_b, max_gap)
                    {
                        continue;
                    }
                    let piece = |range: std::ops::RangeInclusive<usize>| FaceArc {
                        points: b.points[range.clone()].to_vec(),
                        ids: b.ids[range.clone()].to_vec(),
                        canonical: b.canonical[range].to_vec(),
                        partner: b.partner,
                        origin: b.origin,
                        also: b.also.clone(),
                    };
                    let mut pieces = Vec::new();
                    if from_b > 0 {
                        pieces.push(piece(0..=from_b));
                    }
                    if to_b + 1 < b.ids.len() {
                        pieces.push(piece(to_b..=b.ids.len() - 1));
                    }
                    if crate::boolean::diag::on("LOOK_RUN_MERGE_TRACE") {
                        let gap = polyline_gap_uv(run_b, run_a).max(polyline_gap_uv(run_a, run_b));
                        eprintln!(
                            "RUNMERGE origin={:?} vs {:?} run {:#x}..{:#x} gap/chord={:e}",
                            b.origin,
                            a.origin,
                            b.ids[from_b],
                            b.ids[to_b],
                            gap / chord
                        );
                    }
                    if let Some(merged) = b.partner.filter(|leaf| Some(*leaf) != a.partner) {
                        let run_pairs: Vec<(u64, u64)> = a.ids[low_a..=high_a]
                            .windows(2)
                            .map(|pair| (pair[0].min(pair[1]), pair[0].max(pair[1])))
                            .collect();
                        extra.push((earlier, run_pairs, merged));
                    }
                    replaced = Some(pieces);
                    break 'earlier;
                }
            }
            for (target, pairs, leaf) in extra {
                if let Some(kept_arc) = kept.get_mut(target) {
                    for pair in pairs {
                        if !kept_arc.also.contains(&(pair, leaf)) {
                            kept_arc.also.push((pair, leaf));
                        }
                    }
                }
            }
            if let Some(pieces) = replaced {
                cut += 1;
                // Push pieces in reverse so the first piece is popped next.
                for piece in pieces.into_iter().rev() {
                    work.push(piece);
                }
                continue;
            }
            admit(&mut carriers, &mut first_pos_maps, &b, kept_len);
            kept.push(b);
        }
        *arcs = kept;
    }
    super::witness::event_by("cover", "coincident_run_cut", cut); // @witness(cover.coincident_run_cut)
}

/// An arc point whose model point is an authored corner of its face to
/// rounding (the identity band (`incidence::same_point`)) is placed exactly on that corner
/// (uv and model), on every face, so the arrangement makes one vertex there
/// and the authored identity wins it (`canonical_vertices`). Left 1e-12 off,
/// it is a second vertex joined to the corner by a zero-length edge on this
/// face only (drivetrain m035: seed 0x23 at vertex 0x33 split face 50's edge
/// 32-33, face 14 did not). Identities are not rewritten.
/// The corner snap at a degenerate chart corner: the hint nudge (1e-6 uv)
/// times a derivative of up to ~20 mm per unit uv.
const DEGENERATE_CORNER_SNAP: f64 = 2.0e-5;
/// P4: runs a placement reconciler with the table's points frozen. Every
/// arc point named by an edge list (`owned`) keeps the uv and model point it
/// had before the pass: the table placed it on its edge (split_own_faces
/// phase 1) and no later rule may move it. The four placement passes
/// (incident sides, placement unify, dangling-end snap, corner snap) changed
/// 311 F1 members' covers by re-placing exactly those points (census auth23).
fn with_table_points_frozen(
    owned: &rustc_hash::FxHashSet<((usize, u32), u64)>,
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    pass: impl FnOnce(&mut BTreeMap<(usize, u32), Vec<FaceArc>>),
) {
    super::witness::event("ran", "with_table_points_frozen"); // @witness(ran.with_table_points_frozen)
    let mut saved: Vec<((usize, u32), usize, usize, u64, [f64; 2], [f64; 3])> = Vec::new();
    for (face, arcs) in out.iter() {
        for (a, arc) in arcs.iter().enumerate() {
            if arc.ids.len() != arc.points.len() || arc.canonical.len() != arc.points.len() {
                continue;
            }
            for (k, id) in arc.ids.iter().enumerate() {
                if owned.contains(&(*face, *id)) {
                    saved.push((*face, a, k, *id, arc.points[k], arc.canonical[k]));
                }
            }
        }
    }
    pass(out);
    let mut restored = 0u64;
    for (face, a, k, id, uv, model) in saved {
        let Some(arc) = out.get_mut(&face).and_then(|arcs| arcs.get_mut(a)) else {
            continue;
        };
        if arc.ids.get(k) != Some(&id) || k >= arc.points.len() || k >= arc.canonical.len() {
            continue;
        }
        if arc.points[k] != uv || arc.canonical[k] != model {
            arc.points[k] = uv;
            arc.canonical[k] = model;
            restored += 1;
        }
    }
    super::witness::event_by("cover", "table_point_restored", restored); // @witness(cover.table_point_restored)
}

/// Shared identities (seeds, triple points, arc points) whose model points
/// coincide to rounding (the identity band (`incidence::same_point`)) on the final face arcs
/// are one point: every face's copy is renamed to one representative (a
/// seed before a triple point before an arc point, then the smallest id) and
/// takes its model point. Rewritten on every face at once, so no face keeps
/// a second name (corner_fl m009: arcs 0x29, 0x2a and 0x2d end at one point
/// under three ids and faces 20 and 52 never pair there). Authored vertices
/// are left to `snap_arc_points_onto_corners`.
fn unify_coincident_shared_points(
    owned: &rustc_hash::FxHashSet<u64>,
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    super::witness::event("ran", "unify_coincident_shared_points"); // @witness(ran.unify_coincident_shared_points)
    let mut places: rustc_hash::FxHashMap<u64, [f64; 3]> = rustc_hash::FxHashMap::default();
    for arcs in out.values() {
        for arc in arcs {
            for (id, model) in arc.ids.iter().zip(&arc.canonical) {
                if super::nassemble::is_shared_identity(*id) {
                    places.entry(*id).or_insert(*model);
                }
            }
        }
    }
    let mut keys: Vec<u64> = Vec::with_capacity(places.len());
    let mut coords: Vec<[f64; 3]> = Vec::with_capacity(places.len());
    for (&k, &p) in &places {
        keys.push(k);
        coords.push(p);
    }
    let mut parent: Vec<usize> = (0..keys.len()).collect();
    // Only exactly coincident names collapse (1e-9 of scale). Two names
    // within the band but not exact are two points the table kept apart;
    // merging them here would also move each without its uv.
    // `LOOK_NO_W2=1`: absolute 1e-6.
    let exact_mode = !super::incidence::reconcile_off(super::incidence::Reconcile::W2);
    let coincide = |p: [f64; 3], q: [f64; 3]| {
        if exact_mode {
            super::incidence::exact_at(&[p, q])
        } else {
            1.0e-6
        }
    };
    let cell = if exact_mode {
        // the band cell x 1e-3 = 1e-9 x (1 + max abs x)
        (1.0e-3 * same_point_cell(coords.iter())).max(1.0e-12)
    } else {
        1.0e-6
    };
    // Tilted-axis 1D sort-and-sweep: `cell` upper-bounds `coincide(p, q)` for
    // every pair, and Cauchy-Schwarz guarantees |p.d - q.d| <= ||p - q||.
    const SWEEP_DIR: [f64; 3] = [0.8023039618207144, 0.4958511160448078, 0.3323251789861733];
    let sweep_tol = cell * (1.0 + 1.0e-9) + 1.0e-15;
    let mut swept: Vec<(f64, usize)> = coords
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                p[0] * SWEEP_DIR[0] + p[1] * SWEEP_DIR[1] + p[2] * SWEEP_DIR[2],
                i,
            )
        })
        .collect();
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for a_idx in 0..swept.len() {
        let (ti, i) = swept[a_idx];
        let p = coords[i];
        let limit = ti + sweep_tol;
        for &(tj, j) in &swept[a_idx + 1..] {
            if tj > limit {
                break;
            }
            let q = coords[j];
            let dx = p[0] - q[0];
            if dx.abs() > cell {
                continue;
            }
            let dy = p[1] - q[1];
            if dy.abs() > cell {
                continue;
            }
            let dz = p[2] - q[2];
            if dz.abs() > cell {
                continue;
            }
            let gap = (dx * dx + dy * dy + dz * dz).sqrt();
            if gap <= coincide(p, q) {
                let a = census_root(&mut parent, i);
                let b = census_root(&mut parent, j);
                if a != b {
                    parent[a] = b;
                }
            }
        }
    }
    // The table's name wins a coincident group (P4: an overlay node the
    // table kept over a seed was renamed back to the seed here, chassis
    // 0x369), then a seed before a triple point before an arc point.
    let rank = |id: u64| -> (u8, u8, u64) {
        let kind = match identity_kind(id) {
            "seed" => 0,
            "triple" => 1,
            _ => 2,
        };
        (u8::from(!owned.contains(&id)), kind, id)
    };
    let mut rep_idx: Vec<usize> = vec![usize::MAX; keys.len()];
    for (i, &key) in keys.iter().enumerate() {
        let r = census_root(&mut parent, i);
        let cur = rep_idx[r];
        if cur == usize::MAX || rank(key) < rank(keys[cur]) {
            rep_idx[r] = i;
        }
    }
    let mut rename: rustc_hash::FxHashMap<u64, (u64, [f64; 3])> = rustc_hash::FxHashMap::default();
    for (i, &key) in keys.iter().enumerate() {
        let r = census_root(&mut parent, i);
        let ri = rep_idx[r];
        let rep = keys[ri];
        if rep != key {
            rename.insert(key, (rep, coords[ri]));
        }
    }
    if rename.is_empty() {
        return;
    }
    super::witness::event_by("cover", "coincident_point_renamed", rename.len() as u64); // @witness(cover.coincident_point_renamed)
    if super::provenance::on() {
        for (old, (rep, _)) in &rename {
            let rep = *rep;
            super::provenance::note(*old, || {
                format!("unify_coincident_shared_points: renamed to {rep:#x} (exact)")
            });
        }
    }
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for index in 0..arc.ids.len() {
                if let Some((rep, model)) = rename.get(&arc.ids[index]) {
                    arc.ids[index] = *rep;
                    if let Some(slot) = arc.canonical.get_mut(index) {
                        *slot = *model;
                    }
                }
            }
            // A rename can make two neighbours one point: keep one.
            let mut index = 1;
            while index < arc.ids.len() {
                if arc.ids[index] == arc.ids[index - 1] && arc.ids.len() > 2 {
                    arc.ids.remove(index);
                    arc.points.remove(index);
                    arc.canonical.remove(index);
                } else {
                    index += 1;
                }
            }
        }
    }
}

/// LOOK_CURVED_CHORD: the interior of an edge-side arc along a curved
/// authored edge E, exact on E. Each interior point's edge-side uv is put on
/// its square side and evaluated on the edge-side face (the point of E); its
/// host uv is the verified inversion of that point from the march's host uv.
/// `None` (keep the chord) when E is straight to S9a, the side is not a
/// square side, or any inversion misses.
#[allow(clippy::type_complexity)]
/// Inserts every named point lying exactly on E (the edge-side face's
/// `side`, within the identity band) strictly between the chord's
/// ends into the kept polyline (host uv, edge uv, model, id), ordered by its
/// parameter along E.
#[allow(clippy::type_complexity)]
fn insert_named_on_edge(
    host: &SharedSurface,
    edge: &SharedSurface,
    side: usize,
    chord: &mut (Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>, Vec<u64>),
    named: impl Iterator<Item = (u64, [f64; 3])>,
) {
    use truck_geometry::prelude::SearchNearestParameter;
    let (host_uv, edge_uv, models, kept) = chord;
    let n = models.len();
    if n < 2 {
        return;
    }
    let along = if side < 2 { 1 } else { 0 };
    let fixed = match side {
        0 | 2 => 0.0,
        _ => 1.0,
    };
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for m in models.iter() {
        for k in 0..3 {
            lo[k] = lo[k].min(m[k] - 1.0e-3);
            hi[k] = hi[k].max(m[k] + 1.0e-3);
        }
    }
    let (w0, w1) = (edge_uv[0][along], edge_uv[n - 1][along]);
    let (wmin, wmax) = (w0.min(w1), w0.max(w1));
    let mut added = 0u64;
    for (id, p) in named {
        if kept.contains(&id) || !(0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]) {
            continue;
        }
        let hint = edge_uv
            .iter()
            .min_by(|a, b| {
                let da = edge.subs(a[0], a[1]);
                let db = edge.subs(b[0], b[1]);
                let d =
                    |q: Point3| (q.x - p[0]).powi(2) + (q.y - p[1]).powi(2) + (q.z - p[2]).powi(2);
                d(da).total_cmp(&d(db))
            })
            .copied()
            .unwrap_or(edge_uv[0]);
        let point = Point3::new(p[0], p[1], p[2]);
        let Some((u, v)) = edge.search_nearest_parameter(point, Some((hint[0], hint[1])), 20)
        else {
            continue;
        };
        let mut uv = [u, v];
        uv[1 - along] = fixed;
        let w = uv[along];
        if !(w > wmin && w < wmax) {
            continue;
        }
        let q = edge.subs(uv[0], uv[1]);
        if ((q.x - p[0]).powi(2) + (q.y - p[1]).powi(2) + (q.z - p[2]).powi(2)).sqrt()
            > same_point(&[p])
        {
            continue;
        }
        let at = (1..n).find(|&i| {
            let (a, b) = (edge_uv[i - 1][along], edge_uv[i][along]);
            (a.min(b)..=a.max(b)).contains(&w)
        });
        let Some(at) = at else {
            continue;
        };
        let h = host_uv[at - 1];
        let Some((hu, hv)) = host.search_nearest_parameter(point, Some((h[0], h[1])), 20) else {
            continue;
        };
        let r = host.subs(hu, hv);
        if ((r.x - p[0]).powi(2) + (r.y - p[1]).powi(2) + (r.z - p[2]).powi(2)).sqrt()
            > same_point(&[p])
        {
            continue;
        }
        host_uv.insert(at, [hu, hv]);
        edge_uv.insert(at, uv);
        models.insert(at, p);
        kept.insert(at, id);
        added += 1;
    }
    super::witness::event_by("cover", "edge_seed_inserted", added); // @witness(cover.edge_seed_inserted)
}

/// The host copy of an edge run from the frozen edge list (P2, I6): the run's
/// two end ids and canonical points stay; between them come E's list points
/// strictly inside the run's parameter span, ordered along the run, each
/// placed on the host by the host surface's inversion (hinted by the nearest
/// marched point, verified to E's band) and on the edge-side face at E's
/// exact side uv. `None` when E cannot be identified in 3D or a point does
/// not invert (the caller keeps its own reconstruction).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn table_edge_chord(
    incidence: &super::incidence::Incidence,
    lists: &super::incidence::EdgeLists,
    partner: (usize, u32),
    host_surface: Option<&SharedSurface>,
    host_points: &[[f64; 2]],
    edge_points: &[[f64; 2]],
    canonical: &[[f64; 3]],
    ids: &[u64],
) -> Option<(Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>, Vec<u64>)> {
    use truck_geometry::prelude::SearchNearestParameter;
    let n = ids.len();
    if n < 2 || host_points.len() != n || edge_points.len() != n || canonical.len() != n {
        return None;
    }
    let host_surface = host_surface?;
    let (a, b) = (canonical[0], canonical[n - 1]);
    let gap = |p: [f64; 3], q: [f64; 3]| {
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    // E: the edge-side face's own edge holding both ends and the middle
    let region = incidence.region(partner)?;
    let (key, curve) = region.edges().iter().find_map(|(key, _)| {
        let curve = incidence.edge(*key)?;
        let band = curve.band();
        let on = |p: [f64; 3], slack: f64| curve.project(p).gap <= slack;
        (on(a, band) && on(b, band) && on(canonical[n / 2], band.max(super::incidence::SAMPLE_SAG)))
            .then_some((*key, curve))
    })?;
    let band = curve.band();
    let (ta, tb) = (curve.project(a).t, curve.project(b).t);
    let (lo, hi) = (ta.min(tb), ta.max(tb));
    let mut inside: Vec<super::incidence::EdgePoint> = lists
        .points(key)
        .iter()
        .filter(|q| q.t > lo && q.t < hi && gap(q.point, a) > band && gap(q.point, b) > band)
        // LOOK_TABLE_NO_SAMPLES (debug only): named points only
        .filter(|q| {
            !crate::boolean::diag::on("LOOK_TABLE_NO_SAMPLES")
                || !(((q.id >> 24) & 0x00ff_ffff) >= super::incidence::SAMPLE_ORDINAL_BASE
                    && ((q.id >> 24) & 0x00ff_ffff) < 0x00d0_0000)
        })
        .copied()
        .collect();
    if ta > tb {
        inside.reverse();
    }
    let mut host_uv = vec![host_points[0]];
    let mut edge_uv = vec![edge_points[0]];
    let mut models = vec![a];
    let mut kept = vec![ids[0]];
    for q in inside {
        // hint: the marched point nearest in 3D
        let nearest = (0..n)
            .min_by(|&i, &j| gap(canonical[i], q.point).total_cmp(&gap(canonical[j], q.point)))
            .unwrap_or(0);
        let hint = host_points[nearest];
        let target = Point3::new(q.point[0], q.point[1], q.point[2]);
        let (u, v) = host_surface.search_nearest_parameter(target, Some((hint[0], hint[1])), 20)?;
        let image = host_surface.subs(u, v);
        if gap([image.x, image.y, image.z], q.point) > band {
            return None;
        }
        host_uv.push([u, v]);
        edge_uv.push(curve.uv_on(partner.1, q.t)?);
        models.push(q.point);
        kept.push(q.id);
    }
    host_uv.push(host_points[n - 1]);
    edge_uv.push(edge_points[n - 1]);
    models.push(b);
    kept.push(ids[n - 1]);
    Some((host_uv, edge_uv, models, kept))
}

fn exact_curved_chord(
    host: Option<&SharedSurface>,
    edge: Option<&SharedSurface>,
    host_points: &[[f64; 2]],
    edge_points: &[[f64; 2]],
    side: Option<usize>,
    canonical: &[[f64; 3]],
    ids: &[u64],
) -> Option<(Vec<[f64; 2]>, Vec<[f64; 2]>, Vec<[f64; 3]>, Vec<u64>)> {
    use truck_geometry::prelude::SearchNearestParameter;
    let (host, edge, side) = (host?, edge?, side?);
    let n = ids.len();
    if n <= 2 || host_points.len() != n || edge_points.len() != n || canonical.len() != n {
        return None;
    }
    let (a, b) = (canonical[0], canonical[n - 1]);
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let d2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if !(d2 > 0.0) {
        return None;
    }
    let off_chord = |p: [f64; 3]| {
        let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / d2)
            .clamp(0.0, 1.0);
        ((p[0] - a[0] - t * d[0]).powi(2)
            + (p[1] - a[1] - t * d[1]).powi(2)
            + (p[2] - a[2] - t * d[2]).powi(2))
        .sqrt()
    };
    // A straight E collapses to its ends only when the host's uv chord IS
    // the 3D chord: on a non-affine host chart (a cap triangle with curved
    // rim sides) the uv segment between the ends bows off E (gridshell
    // capcut_flat_bare: 0.125 mm at the midpoint, the cutter line then met
    // the inner rim at an unnamed vertex). `LOOK_NO_CHART_BOW=1` = old.
    let bows = !crate::boolean::diag::on("LOOK_NO_CHART_BOW") && {
        let (ua, ub) = (host_points[0], host_points[n - 1]);
        let mid = host.subs(0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1]));
        let chord_mid = [
            0.5 * (a[0] + b[0]),
            0.5 * (a[1] + b[1]),
            0.5 * (a[2] + b[2]),
        ];
        ((mid.x - chord_mid[0]).powi(2)
            + (mid.y - chord_mid[1]).powi(2)
            + (mid.z - chord_mid[2]).powi(2))
        .sqrt()
            > same_point(&[chord_mid])
    };
    if !bows
        && !canonical[1..n - 1]
            .iter()
            .any(|p| off_chord(*p) > same_point(&[*p]))
    {
        return None;
    }
    super::witness::event_if("cover", "edge_chord_chart_bow", bows); // @witness(cover.edge_chord_chart_bow)
    let mut host_uv = vec![host_points[0]];
    let mut edge_uv = vec![edge_points[0]];
    let mut models = vec![a];
    let mut kept = vec![ids[0]];
    for i in 1..n - 1 {
        let mut uv = edge_points[i];
        match side {
            0 => uv[0] = 0.0,
            1 => uv[0] = 1.0,
            2 => uv[1] = 0.0,
            _ => uv[1] = 1.0,
        }
        let p = edge.subs(uv[0], uv[1]);
        let model = [p.x, p.y, p.z];
        let last = models[models.len() - 1];
        let step = ((model[0] - last[0]).powi(2)
            + (model[1] - last[1]).powi(2)
            + (model[2] - last[2]).powi(2))
        .sqrt();
        if step <= same_point(&[model]) {
            continue;
        }
        let hint = (host_points[i][0], host_points[i][1]);
        let (u, v) = host.search_nearest_parameter(p, Some(hint), 20)?;
        let q = host.subs(u, v);
        let miss = ((q.x - p.x).powi(2) + (q.y - p.y).powi(2) + (q.z - p.z).powi(2)).sqrt();
        if miss > same_point(&[model]) {
            return None;
        }
        host_uv.push([u, v]);
        edge_uv.push(uv);
        models.push(model);
        kept.push(ids[i]);
    }
    host_uv.push(host_points[n - 1]);
    edge_uv.push(edge_points[n - 1]);
    models.push(b);
    kept.push(ids[n - 1]);
    Some((host_uv, edge_uv, models, kept))
}

/// One identity, one place per face. An identity is one point, so on one
/// face every placement of it should be a uv whose image is that point. A
/// trace arc can carry an identity it marched through at the tracer's uv while
/// another arc (an overlay imprint line, an exact chart) places it where the
/// surface actually realizes the point (corner_fl m015 face 19:26: seed 0x2a
/// at u 0.328651 on traced arc 2173, 1.45e-3 mm off its point, and at
/// u 0.328568 on the imprint line, exact; the arrangement minted a local
/// vertex where the two copies cross and R4 saw one cell with two partners).
/// A placement whose image misses the identity's point by more than S9a moves
/// to the nearest (in uv) placement on the same face that realizes it within
/// S9a. Placements that all realize the point (a seam carrying a vertex
/// twice) never move; with no realizing placement nothing moves.
fn unify_face_placements(
    surfaces: &BTreeMap<(usize, u32), SharedSurface>,
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    enum PlaceSlot {
        One(usize, usize, [f64; 2], [f64; 3]),
        Many(Vec<(usize, usize, [f64; 2], [f64; 3])>),
    }
    super::witness::event("ran", "unify_face_placements"); // @witness(ran.unify_face_placements)
    let trace = super::diag::on("LOOK_PLACEMENT_TRACE");
    let mut moved = 0u64;
    let mut unrealized = 0u64;
    let mut places: rustc_hash::FxHashMap<u64, PlaceSlot> = rustc_hash::FxHashMap::default();
    let mut updates: Vec<(usize, usize, [f64; 2])> = Vec::new();
    for (&face, arcs) in out.iter_mut() {
        let Some(surface) = surfaces.get(&face) else {
            continue;
        };
        let miss = |uv: [f64; 2], point: [f64; 3]| {
            let image = surface.subs(uv[0], uv[1]);
            ((image.x - point[0]).powi(2)
                + (image.y - point[1]).powi(2)
                + (image.z - point[2]).powi(2))
            .sqrt()
        };
        // id -> [(arc, index, uv, point)]; single-occurrence ids stay inline
        // without heap Vec allocation.
        places.clear();
        for (a, arc) in arcs.iter().enumerate() {
            if arc.canonical.len() != arc.points.len() || arc.ids.len() != arc.points.len() {
                continue;
            }
            if arc
                .ids
                .iter()
                .any(|id| super::identity_census::id_kind(*id) == 2)
            {
                continue;
            }
            for (k, ((id, uv), point)) in arc
                .ids
                .iter()
                .zip(arc.points.iter())
                .zip(arc.canonical.iter())
                .enumerate()
            {
                match places.entry(*id) {
                    std::collections::hash_map::Entry::Vacant(slot) => {
                        slot.insert(PlaceSlot::One(a, k, *uv, *point));
                    }
                    std::collections::hash_map::Entry::Occupied(mut slot) => match slot.get_mut() {
                        PlaceSlot::One(a0, k0, uv0, p0) => {
                            let first = (*a0, *k0, *uv0, *p0);
                            *slot.get_mut() = PlaceSlot::Many(vec![first, (a, k, *uv, *point)]);
                        }
                        PlaceSlot::Many(list) => list.push((a, k, *uv, *point)),
                    },
                }
            }
        }
        updates.clear();
        for (&id, slot) in &places {
            let PlaceSlot::Many(list) = slot else {
                continue;
            };
            let first = list[0].2;
            if list.iter().all(|entry| entry.2 == first) {
                continue;
            }
            let misses: Vec<f64> = list.iter().map(|entry| miss(entry.2, entry.3)).collect();
            if trace {
                let parts: Vec<String> = list
                    .iter()
                    .zip(misses.iter())
                    .map(|(entry, m)| {
                        format!(
                            "arc{}[{}] uv=({:.12},{:.12}) miss={:.3e}",
                            entry.0, entry.1, entry.2[0], entry.2[1], m
                        )
                    })
                    .collect();
                eprintln!(
                    "PLACEMENT face={}:{} id={id:#x} {}",
                    face.0,
                    face.1,
                    parts.join(" ")
                );
            }
            let realizing: Vec<usize> = (0..list.len())
                .filter(|&i| misses[i] <= same_point(&[list[i].3]))
                .collect();
            for i in 0..list.len() {
                if misses[i] <= same_point(&[list[i].3]) {
                    continue;
                }
                let uv = list[i].2;
                let best = realizing
                    .iter()
                    .copied()
                    .filter(|&j| {
                        // The same point: the identities' coordinates agree.
                        let (p, q) = (list[i].3, list[j].3);
                        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2))
                            .sqrt()
                            <= same_point(&[p, q])
                    })
                    .min_by(|&x, &y| {
                        let d = |j: usize| {
                            let w = list[j].2;
                            (w[0] - uv[0]).powi(2) + (w[1] - uv[1]).powi(2)
                        };
                        d(x).total_cmp(&d(y))
                    });
                match best {
                    Some(j) => {
                        updates.push((list[i].0, list[i].1, list[j].2));
                        moved += 1;
                        let (from, to, missed) = (list[i].2, list[j].2, misses[i]);
                        super::provenance::note(id, || {
                            format!("unify_face_placements: face {face:?} uv {from:?} -> {to:?} (missed its point by {missed:.3e})")
                        });
                    }
                    None => unrealized += 1,
                }
            }
        }
        for &(a, k, uv) in &updates {
            if let Some(slot) = arcs.get_mut(a).and_then(|arc| arc.points.get_mut(k)) {
                *slot = uv;
            }
        }
    }
    super::witness::event_by("cover", "placement_unified", moved); // @witness(cover.placement_unified)
    super::witness::event_by("cover", "placement_unrealized", unrealized); // @witness(cover.placement_unrealized)
}

/// The parameter `t` of the point of a face's uv side `uv_a -> uv_b` (the
/// image of an authored edge, curved or straight) nearest `model`, and that
/// distance: 64 samples, then golden section around the best. The one
/// point-to-edge-parameter primitive for curved edges (a chord ratio is the
/// edge's parameter only when the edge is a uniformly parameterized line).
pub(super) fn side_param<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    model: [f64; 3],
) -> (f64, f64) {
    let gap = |t: f64| {
        let p = surface.subs(
            uv_a[0] + t * (uv_b[0] - uv_a[0]),
            uv_a[1] + t * (uv_b[1] - uv_a[1]),
        );
        (p.x - model[0]).powi(2) + (p.y - model[1]).powi(2) + (p.z - model[2]).powi(2)
    };
    const SAMPLES: usize = 64;
    let step = 1.0 / SAMPLES as f64;
    let best = super::incidence::first_least_sample(SAMPLES, gap);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    (lo, hi) = super::incidence::golden_section(lo, hi, 80, &gap);
    let t = 0.5 * (lo + hi);
    (t, gap(t).sqrt())
}

/// The parameter overshoot past the unit square that is rounding: a march
/// clipped onto a face side lands a few ulps to 1e-9 outside it (corner_fl
/// m009 arc 0 on face 2:6 ends at v = 1 + 1e-9); left outside, the
/// arrangement drops the point's identity (a local fallback id) on that
/// face only.
const ARC_UV_OVERSHOOT: f64 = 1.0e-8;

/// Places every arc point within `ARC_UV_OVERSHOOT` outside the unit square
/// on its boundary, on every face.
fn clamp_arc_points_onto_square(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    let mut clamped = 0u64;
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for point in arc.points.iter_mut() {
                for value in point.iter_mut() {
                    let over = (-*value).max(*value - 1.0);
                    if over > 0.0 && over <= ARC_UV_OVERSHOOT {
                        *value = value.clamp(0.0, 1.0);
                        clamped += 1;
                    }
                }
            }
        }
    }
    super::witness::event_by("cover", "arc_uv_clamped_onto_square", clamped); // @witness(cover.arc_uv_clamped_onto_square)
}

/// LOOK_RECIPE_CENSUS (debug only, decides nothing): coincidences between
/// input leaves as R1 built them. Planar faces of different leaves on one
/// plane (normals parallel, offsets equal) with overlapping boxes, bucketed
/// by the largest distance of one face's vertices to the other's plane;
/// identical leaves; and authored vertices of one leaf lying on a planar
/// face plane of another inside its box. Prints RECIPECOPLANAR,
/// RECIPEDUP and RECIPEVERTEX lines and one RECIPECENSUS summary.
fn recipe_census(leaves: &[LeafSolid]) {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // (leaf, face, unit normal, offset, bbox lo, bbox hi, vertices)
    let mut planes: Vec<(usize, u32, P, f64, P, P, Vec<P>)> = Vec::new();
    let mut extent = 0.0f64;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let boundary = leaf.boundary();
        let vertices = boundary.vertices();
        for v in vertices {
            extent = extent.max(v[0].abs()).max(v[1].abs()).max(v[2].abs());
        }
        for (face_index, face) in boundary.faces().iter().enumerate() {
            let points: Vec<P> = face
                .loop_()
                .iter()
                .filter_map(|&i| vertices.get(i).copied())
                .collect();
            if points.len() < 3 {
                continue;
            }
            let mut n = [0.0f64; 3];
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                n[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let len = dot(n, n).sqrt();
            if !(len > 0.0) {
                continue;
            }
            let n = [n[0] / len, n[1] / len, n[2] / len];
            let d = dot(n, points[0]);
            let flat = points
                .iter()
                .all(|p| (dot(n, *p) - d).abs() <= 1.0e-9 * extent.max(1.0));
            if !flat {
                continue;
            }
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for p in &points {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            planes.push((leaf_index, face_index as u32, n, d, lo, hi, points));
        }
    }
    let overlap = |alo: P, ahi: P, blo: P, bhi: P, pad: f64| {
        (0..3).all(|k| alo[k] <= bhi[k] + pad && blo[k] <= ahi[k] + pad)
    };
    let mut buckets = [0usize; 6]; // 0, <1e-12, <1e-9, <1e-6, <1e-3, (unused)
    let mut shown = 0usize;
    for i in 0..planes.len() {
        for j in i + 1..planes.len() {
            let (a, b) = (&planes[i], &planes[j]);
            if a.0 == b.0 {
                continue;
            }
            let c = dot(a.2, b.2);
            if c.abs() < 1.0 - 1.0e-12 {
                continue;
            }
            if !overlap(a.4, a.5, b.4, b.5, 1.0e-6) {
                continue;
            }
            let residual =
                b.6.iter()
                    .map(|p| (dot(a.2, *p) - a.3).abs())
                    .fold(0.0, f64::max);
            if residual > 1.0e-3 {
                continue;
            }
            let bucket = if residual == 0.0 {
                0
            } else if residual < 1.0e-12 {
                1
            } else if residual < 1.0e-9 {
                2
            } else if residual < 1.0e-6 {
                3
            } else {
                4
            };
            buckets[bucket] += 1;
            if shown < 400 {
                shown += 1;
                eprintln!(
                    "RECIPECOPLANAR {}:{} {}:{} facing={} residual={residual:e}",
                    a.0,
                    a.1,
                    b.0,
                    b.1,
                    if c > 0.0 { "same" } else { "opposite" }
                );
            }
        }
    }
    let mut duplicates = 0usize;
    for i in 0..leaves.len() {
        for j in i + 1..leaves.len() {
            if leaves[i].boundary().vertices() == leaves[j].boundary().vertices() {
                duplicates += 1;
                eprintln!("RECIPEDUP {i} {j}");
            }
        }
    }
    let mut on_plane = 0usize;
    let mut vertex_shown = 0usize;
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        for (vertex_index, v) in leaf.boundary().vertices().iter().enumerate() {
            for plane in &planes {
                if plane.0 == leaf_index || !overlap(*v, *v, plane.4, plane.5, 1.0e-6) {
                    continue;
                }
                let gap = (dot(plane.2, *v) - plane.3).abs();
                if gap <= 1.0e-6 {
                    on_plane += 1;
                    if vertex_shown < 200 {
                        vertex_shown += 1;
                        eprintln!(
                            "RECIPEVERTEX {leaf_index}:v{vertex_index} on {}:{} gap={gap:e}",
                            plane.0, plane.1
                        );
                    }
                }
            }
        }
    }
    let _ = sub;
    eprintln!(
        "RECIPECENSUS planar_faces={} coplanar_pairs exact={} <1e-12={} <1e-9={} <1e-6={} <1e-3={} duplicate_leaves={duplicates} vertices_on_other_planes={on_plane}",
        planes.len(),
        buckets[0],
        buckets[1],
        buckets[2],
        buckets[3],
        buckets[4]
    );
}

/// Planar faces of DIFFERENT leaves that lie in one plane (normals parallel
/// to 1e-12, offsets equal to 1e-9 of the extent) with overlapping boxes:
/// coincident by construction. The recipe census found every such pair
/// exact or within 1 ulp, with nothing between 1e-9 and 1e-3, so this is a
/// clean separation. Keys are sorted (face, face).
pub(super) fn coplanar_face_pairs(leaves: &[LeafSolid]) -> BTreeSet<((usize, u32), (usize, u32))> {
    if std::env::var_os("LOOK_PLANE_OF").is_none() {
        thread_local! {
            static MEMO: std::cell::RefCell<Option<(u64, std::rc::Rc<BTreeSet<((usize, u32), (usize, u32))>>)>> =
                const { std::cell::RefCell::new(None) };
        }
        let key = super::membership::leaf_set_key(leaves);
        if let Some(hit) = MEMO.with(|m| {
            m.borrow()
                .as_ref()
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| v.clone())
        }) {
            super::witness::event_by("cover", "coplanar_face_pairs", hit.len() as u64);
            return (*hit).clone();
        }
        let computed = std::rc::Rc::new(compute_coplanar_face_pairs(leaves));
        MEMO.with(|m| *m.borrow_mut() = Some((key, computed.clone())));
        super::witness::event_by("cover", "coplanar_face_pairs", computed.len() as u64);
        return (*computed).clone();
    }
    let out = compute_coplanar_face_pairs(leaves);
    out
}

fn compute_coplanar_face_pairs(leaves: &[LeafSolid]) -> BTreeSet<((usize, u32), (usize, u32))> {
    type P = [f64; 3];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let mut extent = 1.0f64;
    let mut planes: Vec<((usize, u32), P, f64, P, P, Vec<P>)> = Vec::new();
    for (leaf_index, leaf) in leaves.iter().enumerate() {
        let vertices = leaf.boundary().vertices();
        for v in vertices {
            extent = extent.max(v[0].abs()).max(v[1].abs()).max(v[2].abs());
        }
        for (face_index, face) in leaf.boundary().faces().iter().enumerate() {
            let points: Vec<P> = face
                .loop_()
                .iter()
                .filter_map(|&i| vertices.get(i).copied())
                .collect();
            if points.len() < 3 {
                continue;
            }
            let mut n = [0.0f64; 3];
            for i in 0..points.len() {
                let (a, b) = (points[i], points[(i + 1) % points.len()]);
                n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                n[2] += (a[0] - b[0]) * (a[1] + b[1]);
            }
            let len = dot(n, n).sqrt();
            if !(len > 0.0) {
                continue;
            }
            let mut n = [n[0] / len, n[1] / len, n[2] / len];
            // Canonical orientation, so both facings share one key.
            let flip = n
                .iter()
                .find(|c| c.abs() > 1.0e-9)
                .is_some_and(|c| *c < 0.0);
            if flip {
                n = [-n[0], -n[1], -n[2]];
            }
            let d = dot(n, points[0]);
            if !points
                .iter()
                .all(|p| (dot(n, *p) - d).abs() <= 1.0e-9 * extent)
                || !super::support_audit::net_on_plane(
                    leaves,
                    (leaf_index, face_index as u32),
                    n,
                    d,
                )
            {
                continue;
            }
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for p in &points {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            // Diagnostic: LOOK_PLANE_OF=leaf:face;... prints those planes.
            if let Ok(spec) = std::env::var("LOOK_PLANE_OF") {
                if spec
                    .split(';')
                    .any(|f| f == format!("{leaf_index}:{face_index}"))
                {
                    eprintln!(
                        "PLANEOF {leaf_index}:{face_index} n={n:?} d={d:e} lo={lo:?} hi={hi:?}"
                    );
                }
            }
            planes.push(((leaf_index, face_index as u32), n, d, lo, hi, points));
        }
    }
    let mut buckets: BTreeMap<[i64; 4], Vec<usize>> = BTreeMap::new();
    for (index, plane) in planes.iter().enumerate() {
        let key = [
            (plane.1[0] * 1.0e6).round() as i64,
            (plane.1[1] * 1.0e6).round() as i64,
            (plane.1[2] * 1.0e6).round() as i64,
            (plane.2 * 1.0e3).round() as i64,
        ];
        buckets.entry(key).or_default().push(index);
    }
    let mut out = BTreeSet::new();
    for members in buckets.values() {
        for (position, &i) in members.iter().enumerate() {
            for &j in &members[position + 1..] {
                let (a, b) = (&planes[i], &planes[j]);
                if a.0 .0 == b.0 .0
                    || dot(a.1, b.1) < 1.0 - 1.0e-12
                    || !super::interact::leaves_interact(a.0 .0, b.0 .0)
                {
                    continue;
                }
                let pad = 1.0e-6;
                if !(0..3).all(|k| a.3[k] <= b.4[k] + pad && b.3[k] <= a.4[k] + pad) {
                    continue;
                }
                if b.5
                    .iter()
                    .all(|p| (dot(a.1, *p) - a.2).abs() <= 1.0e-9 * extent)
                {
                    out.insert((a.0.min(b.0), a.0.max(b.0)));
                }
            }
        }
    }
    out
}

/// The kind of an identity, for the census.
fn identity_kind(id: u64) -> &'static str {
    if id < LOCAL_ID_BASE {
        "authored"
    } else if id < SHARED_ID_BASE {
        "local"
    } else if id < SHARED_ARC_BASE {
        "seed"
    } else if id < TRIPLE_POINT_BASE {
        "arc"
    } else if id < 0x8000_0000_0000_0000 {
        "triple"
    } else {
        "band"
    }
}

/// The census key of an identity: shared identities weld across leaves, so
/// they are global; every other identity is keyed by its leaf.
fn census_key(leaf: usize, id: u64) -> (usize, u64) {
    if super::nassemble::is_shared_identity(id) {
        (usize::MAX, id)
    } else {
        (leaf, id)
    }
}

fn census_root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// LOOK_IDENTITY_CENSUS (debug only, decides nothing): unions every
/// identity on the final face arcs, plus the authored vertices of those
/// faces, by model position, and reports point classes that carry more than
/// one identity where the assembly would not weld them (two shared ids, or a
/// shared id with a leaf id, or two ids of one leaf), and identities placed
/// at more than one point. Two tiers: rounding (1e-6 mm) and `tau_in`.
fn identity_census(leaves: &[LeafSolid], tau_in: f64, out: &BTreeMap<(usize, u32), Vec<FaceArc>>) {
    let gap = |a: [f64; 3], b: [f64; 3]| {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    };
    let mut nodes: Vec<((usize, u64), [f64; 3], (usize, u32))> = Vec::new();
    for (&face, arcs) in out {
        for arc in arcs {
            for (id, model) in arc.ids.iter().zip(&arc.canonical) {
                nodes.push((census_key(face.0, *id), *model, face));
            }
        }
        if let Some(leaf) = leaves.get(face.0) {
            let vertices = leaf.boundary().vertices();
            if let Some(authored) = leaf.boundary().faces().get(face.1 as usize) {
                for &vertex in authored.loop_() {
                    if let Some(model) = vertices.get(vertex) {
                        nodes.push(((face.0, vertex as u64), *model, face));
                    }
                }
            }
        }
    }
    let mut places: BTreeMap<(usize, u64), [f64; 3]> = BTreeMap::new();
    let mut moved: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut moved_shown = 0;
    for (key, model, face) in &nodes {
        match places.get(key) {
            None => {
                places.insert(*key, *model);
            }
            Some(first) => {
                let distance = gap(*first, *model);
                if distance > 1.0e-6 {
                    *moved.entry(identity_kind(key.1)).or_default() += 1;
                    if moved_shown < 6 {
                        moved_shown += 1;
                        eprintln!(
                            "CENSUSMOVED key={}:{:#x} face={face:?} gap={distance:e}",
                            key.0 as i64, key.1
                        );
                    }
                }
            }
        }
    }
    let keys: Vec<(usize, u64)> = places.keys().copied().collect();
    for (tier, limit) in [("round", 1.0e-6_f64), ("tau", tau_in), ("vtau", tau_in)] {
        let mut parent: Vec<usize> = (0..keys.len()).collect();
        let cell = limit.max(1.0e-9);
        let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
        for (i, key) in keys.iter().enumerate() {
            // vtau: vertex-like identities only (no arc interior points, which
            // sit within a march step of their own seed by construction).
            if tier == "vtau" && identity_kind(key.1) == "arc" {
                continue;
            }
            let p = places[key];
            let c = [
                (p[0] / cell).floor() as i64,
                (p[1] / cell).floor() as i64,
                (p[2] / cell).floor() as i64,
            ];
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                            for &j in list {
                                if gap(places[&keys[j]], p) <= limit {
                                    let a = census_root(&mut parent, i);
                                    let b = census_root(&mut parent, j);
                                    if a != b {
                                        parent[a] = b;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            grid.entry(c).or_default().push(i);
        }
        let mut classes: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for i in 0..keys.len() {
            let r = census_root(&mut parent, i);
            classes.entry(r).or_default().push(i);
        }
        let mut split = 0usize;
        let mut by_kinds: BTreeMap<String, usize> = BTreeMap::new();
        for members in classes.values() {
            if members.len() < 2 {
                continue;
            }
            let shared = members.iter().filter(|&&i| keys[i].0 == usize::MAX).count();
            let mut leaf_list: Vec<usize> = members
                .iter()
                .filter(|&&i| keys[i].0 != usize::MAX)
                .map(|&i| keys[i].0)
                .collect();
            let leaf_ids = leaf_list.len();
            leaf_list.sort_unstable();
            leaf_list.dedup();
            let two_in_one_leaf = leaf_ids > leaf_list.len();
            // Several leaf ids of different leaves at one point with no
            // shared id is two leaves' own vertices meeting: not a split.
            if shared < 2 && !two_in_one_leaf && !(shared == 1 && leaf_ids > 0) {
                continue;
            }
            split += 1;
            let mut kinds: Vec<&'static str> =
                members.iter().map(|&i| identity_kind(keys[i].1)).collect();
            kinds.sort_unstable();
            kinds.dedup();
            *by_kinds.entry(kinds.join("+")).or_default() += 1;
            let rendered: Vec<String> = members
                .iter()
                .map(|&i| {
                    if keys[i].0 == usize::MAX {
                        format!("S:{:#x}", keys[i].1)
                    } else {
                        format!("{}:{:#x}", keys[i].0, keys[i].1)
                    }
                })
                .collect();
            eprintln!("CENSUSCLASS tier={tier} keys={}", rendered.join(","));
        }
        eprintln!(
            "CENSUS tier={tier} ids={} split_classes={split} kinds={by_kinds:?}",
            keys.len()
        );
    }
    eprintln!("CENSUS moved={moved:?}");
}

/// Two producers can emit the same arc on one face (a border spike recorded
/// once per chord that meets it). An arc whose identity sequence equals an
/// earlier arc's, either way round, is the same curve on that face and is
/// kept once; otherwise its 1-cells are counted twice and never pair.
fn drop_duplicate_arcs(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    super::witness::event("ran", "drop_duplicate_arcs"); // @witness(ran.drop_duplicate_arcs)
    let mut dropped = 0u64;
    for arcs in out.values_mut() {
        let mut seen: Vec<Vec<u64>> = Vec::new();
        // (kept index, dropped arc's partner, its 1-cells)
        let mut merged: Vec<(usize, usize, Vec<(u64, u64)>)> = Vec::new();
        let mut keep = vec![true; arcs.len()];
        for (index, arc) in arcs.iter().enumerate() {
            let forward = arc.ids.clone();
            let mut backward = forward.clone();
            backward.reverse();
            if let Some(first) = seen
                .iter()
                .position(|ids| *ids == forward || *ids == backward)
            {
                dropped += 1;
                keep[index] = false;
                // The first arc with these ids is the kept copy.
                let kept = (0..index).filter(|&k| keep[k]).nth(first).unwrap_or(first);
                if let Some(leaf) = arc.partner {
                    let pairs = forward
                        .windows(2)
                        .map(|pair| (pair[0].min(pair[1]), pair[0].max(pair[1])))
                        .collect();
                    merged.push((kept, leaf, pairs));
                }
            } else {
                seen.push(forward);
            }
        }
        for (kept, leaf, pairs) in merged {
            if let Some(arc) = arcs.get_mut(kept) {
                if arc.partner != Some(leaf) {
                    for pair in pairs {
                        if !arc.also.contains(&(pair, leaf)) {
                            arc.also.push((pair, leaf));
                        }
                    }
                }
            }
        }
        let mut position = 0;
        arcs.retain(|_| {
            let kept = keep[position];
            position += 1;
            kept
        });
    }
    if dropped > 0 {
        super::witness::event_by("cover", "duplicate_arc_dropped", dropped); // @witness(cover.duplicate_arc_dropped)
    }
}

/// An arc endpoint that lands on another arc's interior (a T-junction: three
/// leaves' curves meeting at one point on a face) is a vertex of the hit
/// arc too. The face's arrangement splits the hit arc there with a LOCAL
/// identity, while the hit arc's copy on its partner face is not split, so
/// the 1-cells never pair. The endpoint (its identity and model point) is
/// inserted into the hit arc on every face that carries that arc (same
/// origin), at the same segment and parameter (copies share point ids by
/// index).

/// Whether two arcs' partner faces are one plane by construction (tagged by
/// `coplanar_face_pairs`): on their common face they are one curve.
fn partners_coplanar(
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
    a: &FaceArc,
    b: &FaceArc,
) -> bool {
    match (a.origin, b.origin) {
        (Some((_, pa)), Some((_, pb))) => pa != pb && coplanar.contains(&(pa.min(pb), pa.max(pb))),
        _ => false,
    }
}

/// The gap, as a fraction of the hit segment's model length, at which an end
/// of one arc lies on another arc of the same face whose partner face is
/// tagged coplanar with its own: the two are one curve (the tag is the
/// incidence reason), so the gap is chord sag, the same ratio the coplanar
/// run merge allows (corner_rl m015 face 1:66: arc 737 against 0:255 ends at
/// seed 0x0a on arc 1209 against 25:23; the two zig-zag across each other
/// 24 times. corner_fl m015 face 5:10: arc 545 ends 1.1e-3 mm off arc 1991,
/// 3e-3 of its 0.39 mm segment).
const COPLANAR_JOIN_RATIO: f64 = COPLANAR_RUN_RATIO;

fn insert_arc_t_junctions(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    insert_arc_t_junctions_with(out, &BTreeSet::new());
}

fn insert_arc_t_junctions_with(
    out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>,
    coplanar: &BTreeSet<((usize, u32), (usize, u32))>,
) {
    const UV_GAP: f64 = 1.0e-9;
    let tagged_trace = crate::boolean::diag::on("LOOK_COPLANAR_TJ_TRACE");
    let mut tagged_ids: BTreeSet<u64> = BTreeSet::new();
    // (origin, segment index, parameter, id, model), found per face.
    // (segment endpoint ids, parameter, id, model): copies of the hit arc
    // share point identities by index, so the segment is found by its ids.
    let mut inserts: Vec<((u64, u64), f64, u64, [f64; 3])> = Vec::new();
    let mut insert_keys: rustc_hash::FxHashSet<((u64, u64), u64)> =
        rustc_hash::FxHashSet::default();
    let is_spike_arc = |arc: &FaceArc| {
        arc.ids.last().is_some_and(|&id| {
            (SHARED_ARC_BASE..TRIPLE_POINT_BASE).contains(&id)
                && ((id >> 24) & 0x00ff_ffff) >= 0x00d0_0000
        })
    };
    let spikes_closed = !crate::boolean::diag::on("LOOK_TJ_INTO_SPIKES");
    let has_coplanar = !coplanar.is_empty();
    let mut arc_boxes: Vec<[f64; 4]> = Vec::new();
    for arcs in out.values() {
        if arcs.len() < 2 {
            continue;
        }
        arc_boxes.clear();
        arc_boxes.reserve(arcs.len());
        for arc in arcs {
            let mut bb = [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ];
            for p in &arc.points {
                bb[0] = bb[0].min(p[0]);
                bb[1] = bb[1].max(p[0]);
                bb[2] = bb[2].min(p[1]);
                bb[3] = bb[3].max(p[1]);
            }
            arc_boxes.push(bb);
        }
        for (hit_index, hit) in arcs.iter().enumerate() {
            if hit.points.len() < 2 || (spikes_closed && is_spike_arc(hit)) {
                continue;
            }
            let hbb = arc_boxes[hit_index];
            for (other_index, other) in arcs.iter().enumerate() {
                if other_index == hit_index {
                    continue;
                }
                let coplanar_pair = has_coplanar && partners_coplanar(coplanar, hit, other);
                let end_last = other.points.len().saturating_sub(1);
                let ends: &[usize] = if end_last == 0 { &[0] } else { &[0, end_last] };
                for &end in ends {
                    let (Some(&uv), Some(&id), Some(&model)) = (
                        other.points.get(end),
                        other.ids.get(end),
                        other.canonical.get(end),
                    ) else {
                        continue;
                    };
                    if !coplanar_pair
                        && (uv[0] < hbb[0] - UV_GAP
                            || uv[0] > hbb[1] + UV_GAP
                            || uv[1] < hbb[2] - UV_GAP
                            || uv[1] > hbb[3] + UV_GAP)
                    {
                        continue;
                    }
                    if hit.ids.contains(&id) {
                        continue;
                    }
                    for segment in 0..hit.points.len().saturating_sub(1) {
                        let (a, b) = (hit.points[segment], hit.points[segment + 1]);
                        if !coplanar_pair
                            && (uv[0] < a[0].min(b[0]) - UV_GAP
                                || uv[0] > a[0].max(b[0]) + UV_GAP
                                || uv[1] < a[1].min(b[1]) - UV_GAP
                                || uv[1] > a[1].max(b[1]) + UV_GAP)
                        {
                            continue;
                        }
                        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                        let length2 = dx * dx + dy * dy;
                        if !(length2 > 0.0) {
                            continue;
                        }
                        let t = ((uv[0] - a[0]) * dx + (uv[1] - a[1]) * dy) / length2;
                        if !(t > 1.0e-6 && t < 1.0 - 1.0e-6) {
                            continue;
                        }
                        let gx = uv[0] - a[0] - t * dx;
                        let gy = uv[1] - a[1] - t * dy;
                        let gap2 = gx * gx + gy * gy;
                        if !coplanar_pair && gap2 > UV_GAP * UV_GAP {
                            continue;
                        }
                        let gap = gap2.sqrt();
                        let key = (hit.ids[segment], hit.ids[segment + 1]);
                        let tagged = gap > UV_GAP
                            && coplanar_pair
                            && {
                                let (ca, cb) = (hit.canonical[segment], hit.canonical[segment + 1]);
                                let q = [
                                    ca[0] + t * (cb[0] - ca[0]),
                                    ca[1] + t * (cb[1] - ca[1]),
                                    ca[2] + t * (cb[2] - ca[2]),
                                ];
                                let model_gap = ((q[0] - model[0]).powi(2)
                                    + (q[1] - model[1]).powi(2)
                                    + (q[2] - model[2]).powi(2))
                                .sqrt();
                                if tagged_trace {
                                    eprintln!(
                                        "COPLANARTJ hit={:?} other={:?} id={id:#x} uv_gap={gap:e} model_gap={model_gap:e} segment={:e}",
                                        hit.origin, other.origin,
                                        ((cb[0] - ca[0]).powi(2) + (cb[1] - ca[1]).powi(2) + (cb[2] - ca[2]).powi(2)).sqrt()
                                    );
                                }
                                let segment_length = ((cb[0] - ca[0]).powi(2)
                                    + (cb[1] - ca[1]).powi(2)
                                    + (cb[2] - ca[2]).powi(2))
                                .sqrt();
                                model_gap <= COPLANAR_JOIN_RATIO * segment_length
                            };
                        if (gap <= UV_GAP || tagged) && insert_keys.insert((key, id)) {
                            if tagged {
                                super::witness::event("cover", "coplanar_t_junction"); // @witness(cover.coplanar_t_junction)
                                tagged_ids.insert(id);
                            }
                            inserts.push((key, t, id, model));
                        }
                    }
                }
            }
        }
    }
    if inserts.is_empty() {
        return;
    }
    super::witness::event_by("cover", "arc_t_junction_inserted", inserts.len() as u64); // @witness(cover.arc_t_junction_inserted)
                                                                                        // Apply per arc copy, last segment first so indices stay valid. Copies
                                                                                        // are matched by origin ordinal (the producing trace arc).
                                                                                        // Several junctions on one segment: insert in order of parameter along
                                                                                        // the segment as stored (largest first keeps earlier ones in place).
    inserts.sort_by(|left, right| right.1.total_cmp(&left.1));
    // Each arc visits, in the global order, only the inserts whose segment
    // names an id the arc carries at that moment (an insert whose segment
    // ids are absent cannot match); an id an insert adds brings in the later
    // inserts that name it. Same visits, same order, same result as looping
    // over every insert for every arc.
    let mut by_id: rustc_hash::FxHashMap<u64, Vec<usize>> = rustc_hash::FxHashMap::default();
    for (index, ((from, to), _, _, _)) in inserts.iter().enumerate() {
        by_id.entry(*from).or_default().push(index);
        by_id.entry(*to).or_default().push(index);
    }
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            let mut pending: BTreeSet<usize> = arc
                .ids
                .iter()
                .filter_map(|id| by_id.get(id))
                .flatten()
                .copied()
                .collect();
            // Ids this pass inserted into this arc: a segment already split by
            // an earlier junction is the run from `from` to `to` with only
            // these between (powertrain block face 0:64: junctions e4, e5, e6
            // all on one segment of arc 19; keyed by the original pair, only
            // the first applied and e4 was dropped, leaving two copies of one
            // line). `LOOK_NO_SPLIT_SEGMENT_TJ=1` = old (direct pair only).
            let mut added: std::collections::HashSet<u64> = std::collections::HashSet::new();
            let split_runs = !crate::boolean::diag::on("LOOK_NO_SPLIT_SEGMENT_TJ");
            while let Some(current) = pending.pop_first() {
                let ((from, to), t, id, model) = &inserts[current];
                if arc.ids.contains(id) {
                    continue;
                }
                let direct = (0..arc.ids.len().saturating_sub(1)).find(|&index| {
                    (arc.ids[index] == *from && arc.ids[index + 1] == *to)
                        || (arc.ids[index] == *to && arc.ids[index + 1] == *from)
                });
                let run = direct.map(|segment| (segment, segment + 1)).or_else(|| {
                    if !split_runs {
                        return None;
                    }
                    (0..arc.ids.len()).find_map(|i| {
                        if arc.ids[i] != *from && arc.ids[i] != *to {
                            return None;
                        }
                        let other = if arc.ids[i] == *from { *to } else { *from };
                        let mut j = i + 1;
                        while j < arc.ids.len() && added.contains(&arc.ids[j]) {
                            j += 1;
                        }
                        (j < arc.ids.len() && j > i + 1 && arc.ids[j] == other).then_some((i, j))
                    })
                });
                let Some((lo, hi)) = run else {
                    continue;
                };
                // The parameter is measured from `from`; a reversed copy
                // runs the segment the other way.
                let t = if arc.ids[lo] == *from { *t } else { 1.0 - *t };
                let (a, b) = (arc.points[lo], arc.points[hi]);
                let uv = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                // Place it among the junctions already in the run by their
                // parameter along the original segment.
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let length2 = (dx * dx + dy * dy).max(f64::MIN_POSITIVE);
                let mut at = lo + 1;
                while at < hi {
                    let p = arc.points[at];
                    let s = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length2;
                    if s > t {
                        break;
                    }
                    at += 1;
                }
                if hi > lo + 1 {
                    super::witness::event("cover", "arc_t_junction_split_segment");
                    // @witness(cover.arc_t_junction_split_segment)
                }
                arc.points.insert(at, uv);
                arc.ids.insert(at, *id);
                arc.canonical.insert(at, *model);
                added.insert(*id);
                for &later in by_id.get(id).into_iter().flatten() {
                    if later > current {
                        pending.insert(later);
                    }
                }
            }
        }
    }
    // A tagged junction's point was placed on the hit arc by its parameter,
    // chord sag away from where the other arc ends on the same face. One
    // identity is one place on a face: it takes the uv of the arc that ends
    // there (suspension_rear showed a 7e-4 uv split drops both arcs).
    if !tagged_ids.is_empty() {
        for arcs in out.values_mut() {
            let mut at_end: BTreeMap<u64, [f64; 2]> = BTreeMap::new();
            for arc in arcs.iter() {
                for end in [0usize, arc.ids.len().saturating_sub(1)] {
                    if let (Some(&id), Some(&uv)) = (arc.ids.get(end), arc.points.get(end)) {
                        if tagged_ids.contains(&id) {
                            at_end.entry(id).or_insert(uv);
                        }
                    }
                }
            }
            if at_end.is_empty() {
                continue;
            }
            for arc in arcs.iter_mut() {
                for (id, uv) in arc.ids.iter().zip(arc.points.iter_mut()) {
                    if let Some(place) = at_end.get(id) {
                        *uv = *place;
                    }
                }
            }
        }
    }
}

/// LOOK_COPY_AUDIT (debug only, decides nothing): every trace arc has a copy
/// on each of its two faces (the copy on F has origin (ordinal, P), the copy
/// on P has origin (ordinal, F)). One curve must carry one identity sequence
/// on both. Per stage, prints how many ordinals have both copies with
/// different id sets ("diverged") or a copy on one face only ("single"), and
/// the first few ordinals this stage newly diverged. At the last stage,
/// prints a COPYDIV line per diverged ordinal (the ids only one copy has).
fn copy_audit(
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
    stage: &str,
    diverged: &mut BTreeSet<usize>,
    last: bool,
) {
    // ordinal -> face -> (partner, id set)
    let mut copies: BTreeMap<usize, BTreeMap<(usize, u32), ((usize, u32), BTreeSet<u64>)>> =
        BTreeMap::new();
    for (&face, arcs) in out {
        for arc in arcs {
            let Some((ordinal, partner)) = arc.origin else {
                continue;
            };
            let entry = copies
                .entry(ordinal)
                .or_default()
                .entry(face)
                .or_insert_with(|| (partner, BTreeSet::new()));
            entry.1.extend(arc.ids.iter().copied());
        }
    }
    let mut now: BTreeSet<usize> = BTreeSet::new();
    let mut single = 0usize;
    let mut lines: Vec<String> = Vec::new();
    for (&ordinal, faces) in &copies {
        if faces.len() < 2 {
            single += 1;
            continue;
        }
        let mut sets = faces.iter();
        let (Some((fa, (_, a))), Some((fb, (_, b)))) = (sets.next(), sets.next()) else {
            continue;
        };
        if a != b {
            now.insert(ordinal);
            let only_a: Vec<String> = a.difference(b).map(|id| format!("{id:#x}")).collect();
            let only_b: Vec<String> = b.difference(a).map(|id| format!("{id:#x}")).collect();
            lines.push(format!(
                "ordinal={ordinal} faces={fa:?}/{fb:?} only_a={only_a:?} only_b={only_b:?}"
            ));
        }
    }
    let fresh: Vec<usize> = now.difference(diverged).copied().collect();
    let healed = diverged.difference(&now).count();
    eprintln!(
        "COPYAUDIT stage={stage} arcs={} diverged={} single={single} new={} healed={healed} new_examples={:?}",
        copies.len(),
        now.len(),
        fresh.len(),
        fresh.iter().take(6).collect::<Vec<_>>()
    );
    if last {
        for line in &lines {
            eprintln!("COPYDIV {line}");
        }
    }
    *diverged = now;
}

/// Identity by construction, step 1 (coplanar imprint): for each pair of
/// coplanar planar faces of different leaves (host H, guest G), every
/// authored edge of G is clipped exactly against H's convex polygon. A
/// clipped piece crossing H's interior (not along H's border) bounds G's
/// footprint on H and becomes a chord on H, partner G's leaf, from the seeds
/// at its two ends. The edge is known from R1; no march is needed
/// (drivetrain m014: leaf 3's cap-rim edge across leaf 2's coplanar wall
/// facets 2:0 and 2:4 was marched 0.7% of the way, so those facets were
/// never split at the rim). Pieces already carried by an arc are skipped.
/// The uv of `point` on a planar `face` whose authored chart is affine: the
/// map is fitted on three loop corners and must reproduce every corner to
/// 1e-9; the result is snapped onto 0/1 within 1e-9 and must lie in the unit
/// square. `None` for a non-planar face, a non-affine chart, or a point off
/// the face's plane by more than the identity band (`incidence::same_point`).
pub(super) fn affine_chart_uv(
    leaves: &[LeafSolid],
    face: (usize, u32),
    point: [f64; 3],
) -> Option<[f64; 2]> {
    type P = [f64; 3];
    let sub = |a: P, b: P| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: P, b: P| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: P, b: P| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let leaf = leaves.get(face.0)?;
    let uvs = authored_loop_uv(leaf, FaceRef::new(face.0, face.1))?;
    let vertices = leaf.boundary().vertices();
    let corners: Vec<P> = leaf
        .boundary()
        .faces()
        .get(face.1 as usize)?
        .loop_()
        .iter()
        .map(|&v| vertices.get(v).copied())
        .collect::<Option<Vec<_>>>()?;
    if corners.len() < 3 || corners.len() != uvs.len() {
        return None;
    }
    // The widest corner triangle at corner 0.
    let o = corners[0];
    let mut best = (1usize, 2usize, 0.0f64);
    for i in 1..corners.len() {
        for j in i + 1..corners.len() {
            let c = cross(sub(corners[i], o), sub(corners[j], o));
            if dot(c, c) > best.2 {
                best = (i, j, dot(c, c));
            }
        }
    }
    if !(best.2 > 0.0) {
        return None;
    }
    let (e1, e2) = (sub(corners[best.0], o), sub(corners[best.1], o));
    let normal = cross(e1, e2);
    let n2 = dot(normal, normal);
    // Barycentric-style coordinates of x in the (e1, e2) frame.
    let coords = |x: P| -> (f64, f64, f64) {
        let r = sub(x, o);
        let a = dot(cross(r, e2), normal) / n2;
        let b = dot(cross(e1, r), normal) / n2;
        let off = dot(r, normal) / n2.sqrt();
        (a, b, off)
    };
    let (u0, u1, u2) = (uvs[0], uvs[best.0], uvs[best.1]);
    let map = |a: f64, b: f64| {
        [
            u0[0] + a * (u1[0] - u0[0]) + b * (u2[0] - u0[0]),
            u0[1] + a * (u1[1] - u0[1]) + b * (u2[1] - u0[1]),
        ]
    };
    for (corner, uv) in corners.iter().zip(&uvs) {
        let (a, b, off) = coords(*corner);
        let m = map(a, b);
        if off.abs() > same_point(&[*corner])
            || (m[0] - uv[0]).abs() > 1.0e-9
            || (m[1] - uv[1]).abs() > 1.0e-9
        {
            return None;
        }
    }
    let (a, b, off) = coords(point);
    if off.abs() > same_point(&[point]) {
        return None;
    }
    let snap = |value: f64| {
        if value.abs() <= 1.0e-9 {
            0.0
        } else if (value - 1.0).abs() <= 1.0e-9 {
            1.0
        } else {
            value
        }
    };
    let m = map(a, b);
    let uv = [snap(m[0]), snap(m[1])];
    uv.iter()
        .all(|value| (0.0..=1.0).contains(value))
        .then_some(uv)
}

/// Interior points of coplanar imprint chords whose host chart bows.
///
/// A straight guest side imprinted on a host with a non-affine chart (a cap
/// triangle with curved rim sides) is not the uv segment between its ends:
/// that segment bows off the 3D line (gridshell capcut_bare: 1.2 mm on the
/// outer cap, where it crossed the inner rim at an unnamed vertex). The
/// planning pass places points ON the line (named seeds on it, then
/// bisection until the chart's uv midpoint is within the identity band of
/// the 3D midpoint) and the guest's authored edge is split at the same ids on
/// every face of it. Opt-in (`LOOK_IMPRINT_BOW=1`): it fixes gridshell
/// capcut_bare but refuses hypercar brakes (R6), so it is not yet default.
#[derive(Default)]
struct ImprintBow {
    /// (host, start id, end id) -> interior (id, host uv, model), in order.
    chords: BTreeMap<((usize, u32), u64, u64), Vec<(u64, [f64; 2], [f64; 3])>>,
    /// The guest's authored edge -> the new interior points on it.
    edges: BTreeMap<(usize, usize, usize), Vec<(u64, [f64; 3])>>,
}

/// Bisects the host chart's image of the 3D segment a-b until the chart's uv
/// midpoint lies within `tol` of the 3D midpoint; pushes the interior points
/// in order. `false` when an inversion misses the line (nothing usable).
#[allow(clippy::type_complexity)]
fn imprint_bow_split(
    surface: &SharedSurface,
    a: (u64, [f64; 2], [f64; 3]),
    b: (u64, [f64; 2], [f64; 3]),
    tol: f64,
    depth: u32,
    next_id: &mut dyn FnMut() -> u64,
    out: &mut Vec<(u64, [f64; 2], [f64; 3])>,
) -> bool {
    use truck_geometry::prelude::SearchNearestParameter;
    let mid = [
        0.5 * (a.2[0] + b.2[0]),
        0.5 * (a.2[1] + b.2[1]),
        0.5 * (a.2[2] + b.2[2]),
    ];
    let uv = [0.5 * (a.1[0] + b.1[0]), 0.5 * (a.1[1] + b.1[1])];
    let gap = |q: Point3| {
        ((q.x - mid[0]).powi(2) + (q.y - mid[1]).powi(2) + (q.z - mid[2]).powi(2)).sqrt()
    };
    if gap(surface.subs(uv[0], uv[1])) <= tol || depth == 0 {
        return true;
    }
    let target = Point3::new(mid[0], mid[1], mid[2]);
    let Some((u, v)) = surface.search_nearest_parameter(target, Some((uv[0], uv[1])), 20) else {
        return false;
    };
    if gap(surface.subs(u, v)) > same_point(&[mid]) {
        return false;
    }
    let m = (next_id(), [u, v], mid);
    if !imprint_bow_split(surface, a, m, tol, depth - 1, next_id, out) {
        return false;
    }
    out.push(m);
    imprint_bow_split(surface, m, b, tol, depth - 1, next_id, out)
}

#[allow(clippy::too_many_arguments)]
fn coplanar_imprint(
    leaves: &[LeafSolid],
    mut out: Option<&mut BTreeMap<(usize, u32), Vec<FaceArc>>>,
    bow: &mut ImprintBow,
    mut surfaces: Option<&mut BTreeMap<(usize, u32), SharedSurface>>,
    lists: Option<(&super::incidence::Incidence, &super::incidence::EdgeLists)>,
    replaceable: &BTreeSet<((usize, u32), usize)>,
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    overlay: Option<(
        &super::plane_consume::Plan,
        &super::realization::Realizations,
    )>,
) -> BTreeSet<((usize, u32), (usize, u32))> {
    let mut resolved: BTreeSet<((usize, u32), (usize, u32))> = BTreeSet::new();
    type P = [f64; 3];
    fn sub(a: P, b: P) -> P {
        [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
    }
    fn dot(a: P, b: P) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
    fn cross(a: P, b: P) -> P {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }
    fn dist(a: P, b: P) -> f64 {
        dot(sub(a, b), sub(a, b)).sqrt()
    }
    let on = same_point_cell(seeds.iter().map(|seed| &seed.model));
    let pairs = coplanar_face_pairs(leaves);
    if pairs.is_empty() {
        return resolved;
    }
    let mut on_face: BTreeMap<(usize, u32), Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        for (face, _) in &seed.uv_incident {
            on_face.entry(*face).or_default().push(index);
        }
        on_face
            .entry((seed.id.other_leaf, seed.id.other_face))
            .or_default()
            .push(index);
    }
    let seed_at = |host: (usize, u32), point: P| -> Option<(u64, [f64; 2], P)> {
        if let Some(found) =
            overlay.and_then(|(plan, owned)| plan.lookup(owned, leaves, host, point))
        {
            return Some(found);
        }
        on_face
            .get(&host)?
            .iter()
            .find_map(|&index| {
                let seed = &seeds[index];
                let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                if dist(model, point) > on {
                    return None;
                }
                // An imprint end clipped at H's border lies on it by
                // construction: a coordinate within 1e-9 of 0 or 1 (either side)
                // is placed on the square side, or the arrangement keeps it
                // 1e-12 inside and never splits the border edge there
                // (suspension_rear m000: seed 0x11e at u = 1.2e-12 on 6:26).
                let uv = seed.uv_on(host)?;
                let snap = |value: f64| {
                    if value.abs() <= 1.0e-9 {
                        0.0
                    } else if (value - 1.0).abs() <= 1.0e-9 {
                        1.0
                    } else {
                        value
                    }
                };
                Some((*seed_ids.get(&seed.id)?, [snap(uv[0]), snap(uv[1])], model))
            })
            .or_else(|| {
                // A point on the host that no host-incident seed names: an
                // edge-edge contact (two authored edges crossing on the host's
                // border, e.g. the corners of a flush footprint; synthetic grid
                // ff_flush d = 0) keeps one seed, incident to the other leaf's
                // faces only. Its identity is that seed's; its host uv is the
                // host's affine chart at the seed's model point.
                if crate::boolean::diag::on("LOOK_NO_IMPRINT_AFFINE_END") {
                    return None;
                }
                let (id, model) = seeds.iter().find_map(|seed| {
                    let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                    (dist(model, point) <= on)
                        .then(|| seed_ids.get(&seed.id).map(|id| (*id, model)))?
                })?;
                let uv = affine_chart_uv(leaves, host, model)?;
                super::witness::event("cover", "coplanar_imprint_affine_end"); // @witness(cover.coplanar_imprint_affine_end)
                Some((id, uv, model))
            })
    };
    let polygon = |face: (usize, u32)| -> Option<Vec<P>> {
        let leaf = leaves.get(face.0)?;
        let vertices = leaf.boundary().vertices();
        leaf.boundary()
            .faces()
            .get(face.1 as usize)?
            .loop_()
            .iter()
            .map(|&v| vertices.get(v).copied())
            .collect()
    };
    let mut serial = 0usize;
    let mut added = 0u64;
    let mut missing = 0u64;
    for &(a, b) in &pairs {
        for (host, guest) in [(a, b), (b, a)] {
            let (Some(h), Some(g)) = (polygon(host), polygon(guest)) else {
                continue;
            };
            if h.len() < 3 || g.len() < 2 {
                continue;
            }
            let mut n = [0.0f64; 3];
            for i in 0..h.len() {
                let (p, q) = (h[i], h[(i + 1) % h.len()]);
                n[0] += (p[1] - q[1]) * (p[2] + q[2]);
                n[1] += (p[2] - q[2]) * (p[0] + q[0]);
                n[2] += (p[0] - q[0]) * (p[1] + q[1]);
            }
            let length = dot(n, n).sqrt();
            if !(length > 0.0) {
                continue;
            }
            let n = [n[0] / length, n[1] / length, n[2] / length];
            let convex = (0..h.len()).all(|i| {
                let (p, q, r) = (h[i], h[(i + 1) % h.len()], h[(i + 2) % h.len()]);
                dot(cross(sub(q, p), sub(r, q)), n) >= -1.0e-12
            });
            if !convex {
                continue;
            }
            // All or nothing per footprint: a partly imprinted footprint
            // leaves a chord dangling inside H (a slit; suspension_rear m000
            // face 7:9).
            #[allow(clippy::type_complexity)]
            let mut pieces: Vec<(
                (u64, [f64; 2], P),
                (u64, [f64; 2], P),
                (usize, usize, usize),
            )> = Vec::new();
            let mut unresolved = false;
            for i in 0..g.len() {
                if let Some((plan, _)) = overlay {
                    let ring = leaves[guest.0].boundary().faces()[guest.1 as usize].loop_();
                    if plan.faces.contains(&host)
                        && !plan.boundary_side(guest, ring[i], ring[(i + 1) % ring.len()])
                    {
                        continue;
                    }
                }
                // A CURVED guest side is not its chord: the footprint is left
                // to the marched trace, whose two copies are one curve with
                // shared ids (audit 2026-11-22 #1: the chord replaced the
                // cap's copy of the inner rim, hypercar body/glazing R6).
                // `LOOK_IMPRINT_CURVED_CHORD=1` = old.
                {
                    let ring = leaves[guest.0].boundary().faces()[guest.1 as usize].loop_();
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    let face = &leaves[guest.0].boundary().faces()[guest.1 as usize];
                    if !crate::boolean::diag::on("LOOK_IMPRINT_CURVED_CHORD")
                        && super::plane_overlay::side_is_straight(
                            leaves,
                            guest,
                            face,
                            a.min(b),
                            a.max(b),
                        ) != Some(true)
                    {
                        super::witness::event("cover", "imprint_curved_side_left_to_trace"); // @witness(cover.imprint_curved_side_left_to_trace)
                        unresolved = true;
                        break;
                    }
                }
                let (s0, s1) = (g[i], g[(i + 1) % g.len()]);
                if dot(n, sub(s0, h[0])).abs() > on || dot(n, sub(s1, h[0])).abs() > on {
                    continue;
                }
                let d = sub(s1, s0);
                let (mut t0, mut t1) = (0.0f64, 1.0f64);
                let mut empty = false;
                for j in 0..h.len() {
                    let (p, q) = (h[j], h[(j + 1) % h.len()]);
                    let inward = cross(n, sub(q, p));
                    let scale = dot(inward, inward).sqrt();
                    let num = dot(inward, sub(s0, p));
                    let den = dot(inward, d);
                    if den.abs() <= 1.0e-12 * scale * dot(d, d).sqrt() {
                        if num < -on * scale {
                            empty = true;
                            break;
                        }
                        continue;
                    }
                    let t = -num / den;
                    if den > 0.0 {
                        t0 = t0.max(t);
                    } else {
                        t1 = t1.min(t);
                    }
                }
                if empty || t1 - t0 <= 1.0e-12 {
                    continue;
                }
                let pa = [s0[0] + t0 * d[0], s0[1] + t0 * d[1], s0[2] + t0 * d[2]];
                let pb = [s0[0] + t1 * d[0], s0[1] + t1 * d[1], s0[2] + t1 * d[2]];
                if dist(pa, pb) <= on {
                    continue;
                }
                let on_border = (0..h.len()).any(|j| {
                    let (p, q) = (h[j], h[(j + 1) % h.len()]);
                    let e = sub(q, p);
                    let e2 = dot(e, e);
                    if !(e2 > 0.0) {
                        return false;
                    }
                    let off = |x: P| {
                        let t = dot(sub(x, p), e) / e2;
                        dist(x, [p[0] + t * e[0], p[1] + t * e[1], p[2] + t * e[2]])
                    };
                    off(pa) <= on && off(pb) <= on
                });
                if on_border {
                    continue;
                }
                let (Some(start), Some(end)) = (seed_at(host, pa), seed_at(host, pb)) else {
                    missing += 1;
                    unresolved = true;
                    if crate::boolean::diag::on("LOOK_IMPRINT_TRACE") {
                        eprintln!(
                            "IMPRINTMISS host={host:?} guest={guest:?} a={pa:?} b={pb:?} found=({},{})",
                            seed_at(host, pa).is_some(),
                            seed_at(host, pb).is_some()
                        );
                        for seed in seeds {
                            let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                            if dist(model, pa) <= 1.0e-3 || dist(model, pb) <= 1.0e-3 {
                                eprintln!(
                                    "IMPRINTSEED id={:?} model={model:?} sid={:?} incident={:?}",
                                    seed_ids.get(&seed.id).map(|v| format!("{v:#x}")),
                                    seed.id,
                                    seed.uv_incident.iter().map(|(f, _)| *f).collect::<Vec<_>>()
                                );
                            }
                        }
                    }
                    continue;
                };
                if start.0 != end.0 {
                    let ring = leaves[guest.0].boundary().faces()[guest.1 as usize].loop_();
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    pieces.push((start, end, (guest.0, a.min(b), a.max(b))));
                }
            }
            if unresolved || pieces.is_empty() {
                continue;
            }
            resolved.insert((host, guest));
            // Planning pass, P2 (table mode): the chord is
            // the guest edge's frozen list between its ends, the same points
            // and ids every copy of the edge carries; E's own faces are split
            // at them through `bow.edges`.
            if let (Some(surfaces), Some((incidence, lists))) = (surfaces.as_deref_mut(), lists) {
                if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(host) {
                    if let Ok(face) = face_surface(&leaves[host.0], FaceRef::new(host.0, host.1)) {
                        slot.insert(face.surface);
                    }
                }
                if let Some(surface) = surfaces.get(&host) {
                    for (start, end, edge) in &pieces {
                        let key = (host, start.0, end.0);
                        if bow.chords.contains_key(&key) {
                            continue;
                        }
                        let edge_key = super::incidence::EdgeKey::new(edge.0, edge.1, edge.2);
                        let Some(curve) = incidence.edge(edge_key) else {
                            continue;
                        };
                        let band = curve.band();
                        let (ta, tb) = (curve.project(start.2).t, curve.project(end.2).t);
                        let (lo, hi) = (ta.min(tb), ta.max(tb));
                        let mut inside: Vec<super::incidence::EdgePoint> = lists
                            .points(edge_key)
                            .iter()
                            .filter(|q| {
                                q.t > lo
                                    && q.t < hi
                                    && dist(q.point, start.2) > band
                                    && dist(q.point, end.2) > band
                            })
                            .copied()
                            .collect();
                        if ta > tb {
                            inside.reverse();
                        }
                        let mut interior: Vec<(u64, [f64; 2], P)> = Vec::new();
                        let mut ok = true;
                        for q in inside {
                            // the overlay's node at the point keeps its name
                            if let Some(node) = overlay
                                .and_then(|(plan, owned)| plan.lookup(owned, leaves, host, q.point))
                            {
                                if node.0 != start.0 && node.0 != end.0 {
                                    interior.push(node);
                                }
                                continue;
                            }
                            use truck_geometry::prelude::SearchNearestParameter;
                            let f = if hi > lo { (q.t - ta) / (tb - ta) } else { 0.5 };
                            let hint = [
                                start.1[0] + f * (end.1[0] - start.1[0]),
                                start.1[1] + f * (end.1[1] - start.1[1]),
                            ];
                            let Some((u, v)) = surface.search_nearest_parameter(
                                Point3::new(q.point[0], q.point[1], q.point[2]),
                                Some((hint[0], hint[1])),
                                20,
                            ) else {
                                ok = false;
                                break;
                            };
                            let r = surface.subs(u, v);
                            if dist([r.x, r.y, r.z], q.point) > band {
                                ok = false;
                                break;
                            }
                            interior.push((q.id, [u, v], q.point));
                        }
                        super::witness::event_if("cover", "imprint_from_table", ok); // @witness(cover.imprint_from_table)
                        if !ok || interior.is_empty() {
                            continue;
                        }
                        let list = bow.edges.entry(*edge).or_default();
                        for point in interior.iter().map(|p| (p.0, p.2)) {
                            if !list.iter().any(|existing| existing.0 == point.0) {
                                list.push(point);
                            }
                        }
                        bow.chords.insert(key, interior);
                    }
                }
            } else if let (Some(surfaces), true) = (
                surfaces.as_deref_mut(),
                crate::boolean::diag::on("LOOK_IMPRINT_BOW"),
            ) {
                if let std::collections::btree_map::Entry::Vacant(slot) = surfaces.entry(host) {
                    if let Ok(face) = face_surface(&leaves[host.0], FaceRef::new(host.0, host.1)) {
                        slot.insert(face.surface);
                    }
                }
                if let Some(surface) = surfaces.get(&host) {
                    for (start, end, edge) in &pieces {
                        let key = (host, start.0, end.0);
                        if bow.chords.contains_key(&key) {
                            continue;
                        }
                        let (pa, pb) = (start.2, end.2);
                        let mid = [
                            0.5 * (pa[0] + pb[0]),
                            0.5 * (pa[1] + pb[1]),
                            0.5 * (pa[2] + pb[2]),
                        ];
                        let q = surface
                            .subs(0.5 * (start.1[0] + end.1[0]), 0.5 * (start.1[1] + end.1[1]));
                        if dist([q.x, q.y, q.z], mid) <= on {
                            continue;
                        }
                        // The overlay's own nodes on the line, when it plans
                        // the host; otherwise the named seeds ON the line,
                        // strictly between the ends.
                        let planned = overlay.map(|(plan, owned)| {
                            let arc = plan.subdivide(owned, leaves, host, *start, *end);
                            (0..arc.ids.len())
                                .map(|k| (arc.ids[k], arc.points[k], arc.canonical[k]))
                                .collect::<Vec<_>>()
                        });
                        let d = sub(pb, pa);
                        let dd = dot(d, d);
                        let mut nodes: Vec<(f64, (u64, [f64; 2], P))> = Vec::new();
                        for seed in seeds {
                            let Some(&id) = seed_ids.get(&seed.id) else {
                                continue;
                            };
                            if id == start.0 || id == end.0 || nodes.iter().any(|n| n.1 .0 == id) {
                                continue;
                            }
                            let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
                            let t = dot(sub(model, pa), d) / dd;
                            if !(1.0e-9..1.0 - 1.0e-9).contains(&t) {
                                continue;
                            }
                            let foot = [pa[0] + t * d[0], pa[1] + t * d[1], pa[2] + t * d[2]];
                            if dist(foot, model) > on {
                                continue;
                            }
                            let uv = seed.uv_on(host).or_else(|| {
                                use truck_geometry::prelude::SearchNearestParameter;
                                let hint = [
                                    start.1[0] + t * (end.1[0] - start.1[0]),
                                    start.1[1] + t * (end.1[1] - start.1[1]),
                                ];
                                let (u, v) = surface.search_nearest_parameter(
                                    Point3::new(model[0], model[1], model[2]),
                                    Some((hint[0], hint[1])),
                                    20,
                                )?;
                                let r = surface.subs(u, v);
                                (dist([r.x, r.y, r.z], model) <= on).then_some([u, v])
                            });
                            // The overlay names a point it has a node at: one
                            // point, one name (hypercar brakes: seed 0x20 beside
                            // the overlay's node at the same point, R6).
                            let named = overlay
                                .and_then(|(plan, owned)| plan.lookup(owned, leaves, host, model))
                                .or_else(|| uv.map(|uv| (id, uv, model)));
                            if let Some(node) = named {
                                if node.0 != start.0
                                    && node.0 != end.0
                                    && !nodes
                                        .iter()
                                        .any(|n| n.1 .0 == node.0 || dist(n.1 .2, node.2) <= on)
                                    && dist(node.2, pa) > on
                                    && dist(node.2, pb) > on
                                {
                                    nodes.push((t, node));
                                }
                            }
                        }
                        nodes.sort_by(|x, y| x.0.total_cmp(&y.0));
                        // Overlay nodes and named seeds together, ordered along
                        // the line (one id once).
                        for node in planned.unwrap_or_default() {
                            if node.0 == start.0
                                || node.0 == end.0
                                || dist(node.2, pa) <= on
                                || dist(node.2, pb) <= on
                            {
                                continue;
                            }
                            // An overlay node replaces a seed copy of its point.
                            nodes.retain(|n| n.1 .0 != node.0 && dist(n.1 .2, node.2) > on);
                            let t = dot(sub(node.2, pa), d) / dd;
                            nodes.push((t, node));
                        }
                        nodes.sort_by(|x, y| x.0.total_cmp(&y.0));
                        let mut chain = vec![*start];
                        chain.extend(nodes.into_iter().map(|n| n.1));
                        chain.push(*end);
                        let ordinal = 0x00c8_0000 + bow.chords.len() as u64;
                        let mut index = 0u64;
                        let mut next_id = || {
                            index += 1;
                            shared_arc_identity(ordinal, index)
                        };
                        let mut interior: Vec<(u64, [f64; 2], P)> = Vec::new();
                        let mut fresh: Vec<(u64, P)> = Vec::new();
                        let mut ok = true;
                        for (k, pair) in chain.windows(2).enumerate() {
                            if k > 0 {
                                interior.push(pair[0]);
                            }
                            let before = interior.len();
                            if !imprint_bow_split(
                                surface,
                                pair[0],
                                pair[1],
                                same_point(&[pa, pb]),
                                10,
                                &mut next_id,
                                &mut interior,
                            ) {
                                ok = false;
                                break;
                            }
                            fresh.extend(interior[before..].iter().map(|p| (p.0, p.2)));
                        }
                        if !ok {
                            super::witness::event("cover", "imprint_chart_bow_unplaced"); // @witness(cover.imprint_chart_bow_unplaced)
                            continue;
                        }
                        if fresh.is_empty() {
                            continue;
                        }
                        super::witness::event("cover", "imprint_chart_bow"); // @witness(cover.imprint_chart_bow)
                        super::witness::event_by("cover", "imprint_bow_points", fresh.len() as u64); // @witness(cover.imprint_bow_points)
                                                                                                     // Every interior point, named ones too: a seed on the
                                                                                                     // line that E's faces do not carry would be a vertex on
                                                                                                     // the host copy only (gridshell capcut: seed 0x215).
                        let list = bow.edges.entry(*edge).or_default();
                        for point in interior.iter().map(|p| (p.0, p.2)) {
                            if !list.iter().any(|existing| existing.0 == point.0) {
                                list.push(point);
                            }
                        }
                        bow.chords.insert(key, interior);
                    }
                }
            }
            let Some(out) = out.as_deref_mut() else {
                continue;
            };
            for (start, end, _) in pieces {
                let same_ends = |arc: &FaceArc| {
                    let ends = (arc.ids.first().copied(), arc.ids.last().copied());
                    ends == (Some(start.0), Some(end.0)) || ends == (Some(end.0), Some(start.0))
                };
                // A replaceable traced copy between the same ends gives way to
                // the exact chord.
                if let Some(arcs) = out.get_mut(&host) {
                    let before = arcs.len();
                    // Along the chord: every model point within the coplanar
                    // run ratio of the chord's length from the segment.
                    let chord = sub(end.2, start.2);
                    let chord2 = dot(chord, chord);
                    let along = |arc: &FaceArc| {
                        let tol = COPLANAR_RUN_RATIO * chord2.sqrt();
                        let ends_match = match (arc.canonical.first(), arc.canonical.last()) {
                            (Some(&a), Some(&b)) => {
                                (dist(a, start.2) <= tol && dist(b, end.2) <= tol)
                                    || (dist(a, end.2) <= tol && dist(b, start.2) <= tol)
                            }
                            _ => false,
                        };
                        chord2 > 0.0
                            && ends_match
                            && arc.canonical.iter().all(|point| {
                                let t = (dot(sub(*point, start.2), chord) / chord2).clamp(0.0, 1.0);
                                let foot = [
                                    start.2[0] + t * chord[0],
                                    start.2[1] + t * chord[1],
                                    start.2[2] + t * chord[2],
                                ];
                                dist(*point, foot) <= COPLANAR_RUN_RATIO * chord2.sqrt()
                            })
                    };
                    arcs.retain(|arc| {
                        !((same_ends(arc) || along(arc))
                            && arc
                                .origin
                                .is_some_and(|origin| replaceable.contains(&(host, origin.0))))
                    });
                    super::witness::event_by(
                        "cover",
                        "coplanar_imprint_replaced",
                        (before - arcs.len()) as u64,
                    ); // @witness(cover.coplanar_imprint_replaced)
                }
                let carried = out.get(&host).is_some_and(|arcs| {
                    arcs.iter().any(|arc| {
                        same_ends(arc)
                            || arc.ids.windows(2).any(|pair| {
                                (pair[0] == start.0 && pair[1] == end.0)
                                    || (pair[0] == end.0 && pair[1] == start.0)
                            })
                    })
                });
                if carried {
                    // The copy already carrying the pair reads the same
                    // subdivision E's faces were split at (one list, every
                    // copy: hypercar brakes face 0:1, ids 0x07-0x29 kept as
                    // one segment while leaf 14's faces took 0x5000c8..).
                    if let (Some(interior), Some(arcs)) =
                        (bow.chords.get(&(host, start.0, end.0)), out.get_mut(&host))
                    {
                        let mut spliced = 0u64;
                        for arc in arcs.iter_mut() {
                            let n = arc.ids.len().min(arc.points.len()).min(arc.canonical.len());
                            let Some(k) = (1..n).find(|&k| {
                                (arc.ids[k - 1] == start.0 && arc.ids[k] == end.0)
                                    || (arc.ids[k - 1] == end.0 && arc.ids[k] == start.0)
                            }) else {
                                continue;
                            };
                            let forward = arc.ids[k - 1] == start.0;
                            let mut chain: Vec<(u64, [f64; 2], P)> = interior.clone();
                            if !forward {
                                chain.reverse();
                            }
                            for (offset, point) in chain.into_iter().enumerate() {
                                arc.ids.insert(k + offset, point.0);
                                arc.points.insert(k + offset, point.1);
                                arc.canonical.insert(k + offset, point.2);
                            }
                            spliced += 1;
                        }
                        super::witness::event_by("cover", "imprint_bow_spliced", spliced);
                        // @witness(cover.imprint_bow_spliced)
                    }
                    continue;
                }
                serial += 1;
                added += 1;
                let bowed = bow.chords.get(&(host, start.0, end.0)).map(|interior| {
                    let mut chain = vec![start];
                    chain.extend(interior.iter().copied());
                    chain.push(end);
                    FaceArc {
                        points: chain.iter().map(|p| p.1).collect(),
                        ids: chain.iter().map(|p| p.0).collect(),
                        canonical: chain.iter().map(|p| p.2).collect(),
                        ..FaceArc::default()
                    }
                });
                let mut arc = match bowed {
                    Some(arc) => arc,
                    None => overlay
                        .map(|(plan, owned)| plan.subdivide(owned, leaves, host, start, end))
                        .unwrap_or_else(|| FaceArc {
                            points: vec![start.1, end.1],
                            ids: vec![start.0, end.0],
                            canonical: vec![start.2, end.2],
                            ..FaceArc::default()
                        }),
                };
                arc.partner = Some(guest.0);
                arc.origin = Some((0x00c0_0000 + serial, guest));
                out.entry(host).or_default().push(arc);
            }
        }
    }
    if out.is_some() {
        super::witness::event_by("cover", "coplanar_imprint_chord", added); // @witness(cover.coplanar_imprint_chord)
        super::witness::event_by("cover", "coplanar_imprint_no_seed", missing); // @witness(cover.coplanar_imprint_no_seed)
    }
    resolved
}

/// LOOK_IDENTITY_TABLE_AUDIT (debug only, decides nothing): identity-table
/// slice 1. Measures how today's scattered identity decisions would read as
/// one table: (1) seed merge classes, size and spread (largest member
/// distance); (2) classes with a member more than 1e-6 mm off another
/// member's straight authored edge while within tau_in of it (a corner snap
/// of two different points: corner_fl m009, suspension_rear m006);
/// (3) per face, shared identities used at two uv positions more than 1e-9
/// apart (one id, two places); (4) seeds within 1e-6 mm of an authored
/// vertex of another leaf (the R6 position weld). Prints IDTABLE lines.
fn identity_table_audit(
    leaves: &[LeafSolid],
    seeds: &[super::float_trace::EdgeFaceSeed],
    seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
    seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
    out: &BTreeMap<(usize, u32), Vec<FaceArc>>,
) {
    type P = [f64; 3];
    let dist =
        |a: P, b: P| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
    // (1) classes
    let mut classes: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (index, seed) in seeds.iter().enumerate() {
        if let Some(id) = seed_ids.get(&seed.id) {
            classes.entry(*id).or_default().push(index);
        }
    }
    let mut spread_bins = [0usize; 6]; // <=1e-9, <=1e-6, <=1e-4, <=1e-2, <=1e-1, >1e-1
    let mut multi = 0usize;
    let mut off_edge_classes = 0usize;
    let mut off_edge_examples: Vec<String> = Vec::new();
    let straight_segment = |edge: (usize, usize, usize)| -> Option<(P, P)> {
        let leaf = leaves.get(edge.0)?;
        let straight = leaf.boundary().faces().iter().any(|face| {
            let loop_ = face.loop_();
            let count = loop_.len();
            (0..count).any(|i| {
                let (x, y) = (loop_[i], loop_[(i + 1) % count]);
                ((x == edge.1 && y == edge.2) || (x == edge.2 && y == edge.1))
                    && matches!(
                        face.carriers().get(i),
                        Some(super::nary::CarrierClass::Line)
                    )
            })
        });
        if !straight {
            return None;
        }
        let vertices = leaf.boundary().vertices();
        Some((*vertices.get(edge.1)?, *vertices.get(edge.2)?))
    };
    let off_segment = |m: P, (p, q): (P, P)| {
        let e = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
        let e2 = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
        if !(e2 > 0.0) {
            return dist(m, p);
        }
        let t = (((m[0] - p[0]) * e[0] + (m[1] - p[1]) * e[1] + (m[2] - p[2]) * e[2]) / e2)
            .clamp(0.0, 1.0);
        dist(m, [p[0] + t * e[0], p[1] + t * e[1], p[2] + t * e[2]])
    };
    for (id, members) in &classes {
        if members.len() < 2 {
            continue;
        }
        multi += 1;
        let mut spread = 0.0f64;
        for (i, &a) in members.iter().enumerate() {
            for &b in &members[i + 1..] {
                spread = spread.max(dist(seeds[a].model, seeds[b].model));
            }
        }
        let bin = [1.0e-9, 1.0e-6, 1.0e-4, 1.0e-2, 1.0e-1]
            .iter()
            .position(|limit| spread <= *limit)
            .unwrap_or(5);
        spread_bins[bin] += 1;
        // (2) a member off another member's straight edge (beyond rounding)
        let mut worst = 0.0f64;
        for &a in members {
            for &b in members {
                if a == b || seeds[a].id.edge_leaf == seeds[b].id.edge_leaf {
                    continue;
                }
                let edge = (
                    seeds[b].id.edge_leaf,
                    seeds[b].id.edge_lo,
                    seeds[b].id.edge_hi,
                );
                if let Some(segment) = straight_segment(edge) {
                    worst = worst.max(off_segment(seeds[a].model, segment));
                }
            }
        }
        if worst > same_point(&[seeds[members[0]].model]) {
            off_edge_classes += 1;
            if off_edge_examples.len() < 6 {
                off_edge_examples.push(format!("{id:#x}:off={worst:.3e}:spread={spread:.3e}"));
            }
        }
    }
    // (3) one id, two places
    let mut two_places = 0usize;
    let mut two_place_examples: Vec<String> = Vec::new();
    for (face, arcs) in out {
        let mut at: BTreeMap<u64, [f64; 2]> = BTreeMap::new();
        let mut flagged: BTreeSet<u64> = BTreeSet::new();
        for arc in arcs {
            for (id, uv) in arc.ids.iter().zip(arc.points.iter()) {
                if !super::nassemble::is_shared_identity(*id) {
                    continue;
                }
                match at.get(id) {
                    None => {
                        at.insert(*id, *uv);
                    }
                    Some(first) => {
                        let gap = (first[0] - uv[0]).hypot(first[1] - uv[1]);
                        if gap > 1.0e-9 && flagged.insert(*id) {
                            two_places += 1;
                            if two_place_examples.len() < 6 {
                                two_place_examples.push(format!("{face:?}:{id:#x}:{gap:.2e}"));
                            }
                        }
                    }
                }
            }
        }
    }
    // (4) seeds at another leaf's authored vertex
    let mut at_vertex = 0usize;
    for seed in seeds {
        let model = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
        let Some(leaf) = leaves.get(seed.id.other_leaf) else {
            continue;
        };
        if leaf
            .boundary()
            .vertices()
            .iter()
            .any(|v| dist(*v, model) <= same_point(&[model]))
        {
            at_vertex += 1;
        }
    }
    // (5) exact planar identity (theory Â§2.3): seeds of a straight edge
    // against an exactly planar facet are LPIs; their classes under exact
    // equality against today's classes.
    {
        use truck_certified::formal::implicit::{same_point, ImplicitPoint, Plane};
        let mut planes: BTreeMap<(usize, u32), Option<Plane>> = BTreeMap::new();
        let mut plane_of = |face: (usize, u32)| -> Option<Plane> {
            planes
                .entry(face)
                .or_insert_with(|| {
                    let leaf = leaves.get(face.0)?;
                    let vertices = leaf.boundary().vertices();
                    let loop_ = leaf.boundary().faces().get(face.1 as usize)?.loop_();
                    let points: Vec<P> = loop_
                        .iter()
                        .filter_map(|&v| vertices.get(v).copied())
                        .collect();
                    if points.len() < 3 {
                        return None;
                    }
                    // Three vertices spanning the largest triangle from the first.
                    let (a, mut best) = (points[0], (0usize, 0usize, 0.0f64));
                    for i in 1..points.len() {
                        for j in i + 1..points.len() {
                            let (u, w) = (
                                [
                                    points[i][0] - a[0],
                                    points[i][1] - a[1],
                                    points[i][2] - a[2],
                                ],
                                [
                                    points[j][0] - a[0],
                                    points[j][1] - a[1],
                                    points[j][2] - a[2],
                                ],
                            );
                            let c = [
                                u[1] * w[2] - u[2] * w[1],
                                u[2] * w[0] - u[0] * w[2],
                                u[0] * w[1] - u[1] * w[0],
                            ];
                            let area = c[0] * c[0] + c[1] * c[1] + c[2] * c[2];
                            if area > best.2 {
                                best = (i, j, area);
                            }
                        }
                    }
                    if best.2 == 0.0 {
                        return None;
                    }
                    let plane = Plane::through(a, points[best.0], points[best.1]);
                    // Exactly planar: every vertex on the plane.
                    let planar = points.iter().all(|&p| {
                        plane.side(&ImplicitPoint::Explicit(p))
                            == truck_certified::formal::exact::CertifiedSign::Zero
                    });
                    planar.then_some(plane)
                })
                .clone()
        };
        let mut lpis: Vec<(usize, ImplicitPoint, P)> = Vec::new();
        for (index, seed) in seeds.iter().enumerate() {
            let edge = (seed.id.edge_leaf, seed.id.edge_lo, seed.id.edge_hi);
            let Some((p, q)) = straight_segment(edge) else {
                continue;
            };
            let Some(plane) = plane_of((seed.id.other_leaf, seed.id.other_face)) else {
                continue;
            };
            let lpi = ImplicitPoint::lpi(p, q, plane);
            let Some(approx) = lpi.approx() else {
                continue;
            };
            lpis.push((index, lpi, approx));
        }
        // Bucket by approximate position (1e-6 cells), then decide exactly.
        let cell = 1.0e-6;
        let key = |p: P| {
            [
                (p[0] / cell).floor() as i64,
                (p[1] / cell).floor() as i64,
                (p[2] / cell).floor() as i64,
            ]
        };
        let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
        for (slot, (_, _, approx)) in lpis.iter().enumerate() {
            grid.entry(key(*approx)).or_default().push(slot);
        }
        let (mut exact_pairs, mut wrong_merges, mut missed_merges) = (0usize, 0usize, 0usize);
        let mut wrong_rounding = 0usize;
        let mut wrong_examples: Vec<String> = Vec::new();
        let id_of = |index: usize| seed_ids.get(&seeds[index].id).copied();
        // Pairs equal exactly but in different classes (missed merges).
        for (slot, (index, lpi, approx)) in lpis.iter().enumerate() {
            let k = key(*approx);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(list) = grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]) else {
                            continue;
                        };
                        for &other in list {
                            if other <= slot {
                                continue;
                            }
                            let (other_index, other_lpi, _) = &lpis[other];
                            if same_point(lpi, other_lpi) == Some(true) {
                                exact_pairs += 1;
                                if id_of(*index) != id_of(*other_index) {
                                    missed_merges += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        // Pairs merged today but not exactly equal (wrong merges).
        let mut by_id: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
        for (slot, (index, _, _)) in lpis.iter().enumerate() {
            if let Some(id) = id_of(*index) {
                by_id.entry(id).or_default().push(slot);
            }
        }
        for (id, slots) in &by_id {
            for (i, &a) in slots.iter().enumerate() {
                for &b in &slots[i + 1..] {
                    if same_point(&lpis[a].1, &lpis[b].1) == Some(false) {
                        wrong_merges += 1;
                        if dist(lpis[a].2, lpis[b].2) <= 1.0e-9 {
                            wrong_rounding += 1;
                        }
                        if wrong_examples.len() < 6 {
                            wrong_examples
                                .push(format!("{id:#x}:{:.3e}", dist(lpis[a].2, lpis[b].2)));
                        }
                    }
                }
            }
        }
        eprintln!(
            "IDTABLE exact planar_seeds={} of {} exact_equal_pairs={exact_pairs} wrong_merges={wrong_merges} (rounding_level={wrong_rounding}) missed_merges={missed_merges} examples={}",
            lpis.len(),
            seeds.len(),
            wrong_examples.join(" ")
        );
    }
    eprintln!(
        "IDTABLE seeds={} classes={} multi={} spread[<=1e-9,<=1e-6,<=1e-4,<=1e-2,<=1e-1,>1e-1]={spread_bins:?} off_edge_classes={off_edge_classes} two_places={two_places} seeds_at_other_vertex={at_vertex}",
        seeds.len(),
        classes.len(),
        multi
    );
    if !off_edge_examples.is_empty() {
        eprintln!("IDTABLE off_edge {}", off_edge_examples.join(" "));
    }
    if !two_place_examples.is_empty() {
        eprintln!("IDTABLE two_places {}", two_place_examples.join(" "));
    }
}

fn weld_coincident_arc_points(out: &mut BTreeMap<(usize, u32), Vec<FaceArc>>) {
    const GAP: f64 = 1.0e-6;
    // Spike tips (arc ordinals 0x00d0_0000 and up) only split a border and
    // are dropped as slits; two tips a fraction of GAP from one border point
    // on two faces are different points and never weld.
    let is_spike = |id: u64| ((id >> 24) & 0x00ff_ffff) >= 0x00d0_0000;
    let is_arc_point =
        |id: u64| (SHARED_ARC_BASE..TRIPLE_POINT_BASE).contains(&id) && !is_spike(id);
    // An interior arc point within GAP of its own arc's end carries no
    // geometry (a trace's first or last micro-step). Left in place, two arcs
    // leaving one seed on two faces can weld such points into one identity,
    // putting the same micro-edge inside both faces. Every copy of an arc has
    // the same model points, so the copies stay aligned.
    let near = |a: [f64; 3], b: [f64; 3]| {
        (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2) <= GAP * GAP
    };
    let mut trimmed = 0u64;
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            while arc.ids.len() > 2
                && arc.canonical.len() == arc.ids.len()
                && arc.points.len() == arc.ids.len()
                && is_arc_point(arc.ids[1])
                && near(arc.canonical[0], arc.canonical[1])
            {
                arc.ids.remove(1);
                arc.points.remove(1);
                arc.canonical.remove(1);
                trimmed += 1;
            }
            while arc.ids.len() > 2
                && arc.canonical.len() == arc.ids.len()
                && arc.points.len() == arc.ids.len()
                && is_arc_point(arc.ids[arc.ids.len() - 2])
                && near(
                    arc.canonical[arc.ids.len() - 1],
                    arc.canonical[arc.ids.len() - 2],
                )
            {
                let index = arc.ids.len() - 2;
                arc.ids.remove(index);
                arc.points.remove(index);
                arc.canonical.remove(index);
                trimmed += 1;
            }
        }
    }
    if trimmed > 0 {
        super::witness::event_by("cover", "arc_end_microstep_dropped", trimmed);
        // @witness(cover.arc_end_microstep_dropped)
    }
    let mut points: Vec<(u64, [f64; 3])> = Vec::new();
    let mut seen_points: rustc_hash::FxHashSet<(u64, [u64; 3])> = rustc_hash::FxHashSet::default();
    for arcs in out.values() {
        for arc in arcs {
            for (id, model) in arc.ids.iter().zip(arc.canonical.iter()) {
                if is_arc_point(*id)
                    && seen_points.insert((
                        *id,
                        [model[0].to_bits(), model[1].to_bits(), model[2].to_bits()],
                    ))
                {
                    points.push((*id, *model));
                }
            }
        }
    }
    points.sort_by(|left, right| left.1[0].total_cmp(&right.1[0]));
    // Tilted-axis 1D sort-and-sweep: unit direction with irrational ratios so
    // no axis-aligned plane piles up at one coordinate. By Cauchy-Schwarz,
    // |p.d - q.d| <= ||p - q||, so scanning proj_j - proj_i <= sweep_tol has
    // zero false negatives while avoiding 27-cell hash-grid probing.
    const SWEEP_DIR: [f64; 3] = [0.8023039618207144, 0.4958511160448078, 0.3323251789861733];
    let sweep_tol = GAP * (1.0 + 1.0e-9) + 1.0e-15;
    let mut swept: Vec<(f64, usize)> = points
        .iter()
        .enumerate()
        .map(|(index, (_, p))| {
            (
                p[0] * SWEEP_DIR[0] + p[1] * SWEEP_DIR[1] + p[2] * SWEEP_DIR[2],
                index,
            )
        })
        .collect();
    swept.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..swept.len() {
        let (ti, idx_i) = swept[i];
        let (id_i, pi) = points[idx_i];
        let limit = ti + sweep_tol;
        for &(tj, idx_j) in &swept[i + 1..] {
            if tj > limit {
                break;
            }
            let (id_j, pj) = points[idx_j];
            if id_i == id_j {
                continue;
            }
            if (pi[0] - pj[0]).abs() <= GAP
                && (pi[1] - pj[1]).abs() <= GAP
                && (pi[2] - pj[2]).abs() <= GAP
            {
                let (lo, hi) = if idx_i < idx_j {
                    (idx_i, idx_j)
                } else {
                    (idx_j, idx_i)
                };
                pairs.push((lo, hi));
            }
        }
    }
    pairs.sort_unstable();
    let mut target: rustc_hash::FxHashMap<u64, (u64, [f64; 3])> = rustc_hash::FxHashMap::default();
    for (index, other_index) in pairs {
        let ((id, model), (other, other_model)) = (&points[index], &points[other_index]);
        {
            if other == id {
                continue;
            }
            let gap = ((model[0] - other_model[0]).powi(2)
                + (model[1] - other_model[1]).powi(2)
                + (model[2] - other_model[2]).powi(2))
            .sqrt();
            if gap <= GAP {
                let (keep, keep_model, drop) = if id < other {
                    (*id, *model, *other)
                } else {
                    (*other, *other_model, *id)
                };
                let resolved = target.get(&keep).copied().unwrap_or((keep, keep_model)); // @allow(R2-semantic-default): an unmapped keeper maps to itself
                target.entry(drop).or_insert(resolved);
            }
        }
    }
    if target.is_empty() {
        return;
    }
    super::witness::event_by("cover", "coincident_arc_points_welded", target.len() as u64); // @witness(cover.coincident_arc_points_welded)
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for (id, model) in arc.ids.iter_mut().zip(arc.canonical.iter_mut()) {
                if let Some(&(keep, keep_model)) = target.get(id) {
                    *id = keep;
                    *model = keep_model;
                }
            }
        }
    }
}

/// The first identity of the triple-point sub-namespace. It lies inside the
/// shared range (`is_shared_identity`), above the seed (`0x4...`) and arc-point
/// (`0x5...`) sub-ranges, so R6 welds it across operands.
const TRIPLE_POINT_BASE: u64 = 0x6000_0000_0000_0000;

/// A crossing this close to either end of a segment, as a fraction of the
/// segment, is that polyline vertex, which already carries an identity
/// (H-3: dimensionless segment parameter).
const CROSSING_END_MARGIN: f64 = 1.0e-9;

type FaceKey2 = (usize, u32);

/// One proper crossing of two traced arcs on one face.
struct ArcCrossing {
    face: FaceKey2,
    triple: [FaceKey2; 3],
    /// `(trace arc ordinal, segment index, segment parameter)` per arc.
    arcs: [(usize, usize, f64); 2],
    uv: [f64; 2],
    model: [f64; 3],
}

/// One triple-point insertion into both copies of one trace arc: keep points
/// `..=lo`, insert the point, keep points `hi..`.
struct TripleEdit {
    lo: usize,
    hi: usize,
    /// Position along the arc (segment index plus fraction, mean of the two
    /// face copies): orders several crossings inside one segment.
    position: f64,
    id: u64,
    model: [f64; 3],
    uv: BTreeMap<FaceKey2, [f64; 2]>,
}

/// Welds triple points across faces (I5 for 3-surface vertices).
///
/// A point where faces `a`, `b`, `c` of three operands meet lies on three
/// trace arcs: `k1 = aâˆ©b`, `k2 = aâˆ©c`, `k3 = bâˆ©c`. Face `a`'s arrangement
/// sees it as `k1 Ã— k2`, face `b` as `k1 Ã— k3`, face `c` as `k2 Ã— k3`. Each
/// face computes that crossing from its own chords, so the three copies differ
/// by chord sag and each would get a face-private LOCAL id: the trace 1-cells
/// incident to it can never weld in R6 (ladder/02: 48 of 45470 trace cells,
/// four triple points). Every two copies share an arc whose two face copies
/// carry the same point indices, so copies are grouped by (face triple, shared
/// arc, position along it within one segment). A group gets one shared id and
/// one coordinate (the mean of its copies, `FloatDecided`), and the point is
/// inserted into both copies of each arc whose two faces are in the group, at
/// the same index range on both, so the id sequences agree. Anything that does
/// not group cleanly is left alone and counted.
#[cfg(test)]
fn weld_triple_points(out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>) {
    weld_triple_points_with(out, None);
}

/// [`weld_triple_points`], with the faces' exact surfaces: a complete group's
/// point is solved as the common point of its three surfaces and each face is
/// placed at its own solved parameter (the chord crossings differ by chord
/// sag, up to 0.1 mm off their surfaces in the 2026-11-20 corpus census: 6,008
/// placements). A solve that fails, is singular, leaves a face's parameter
/// square or moves farther than tau_in keeps the mean of the copies.
/// LOOK_NO_TRIPLE_SOLVE=1 keeps the mean always.
fn weld_triple_points_with(
    out: &mut BTreeMap<FaceKey2, Vec<FaceArc>>,
    surfaces: Option<&BTreeMap<FaceKey2, SharedSurface>>,
) {
    let solve = surfaces.filter(|_| !crate::boolean::diag::on("LOOK_NO_TRIPLE_SOLVE"));
    let started = std::time::Instant::now();
    let crossings = arc_crossings(out);
    if std::env::var("LOOK_TRIPLE_TIMING").is_ok() {
        eprintln!(
            "TRIPLE timing: faces={} crossings={} crossing_search_s={:.3}",
            out.len(),
            crossings.len(),
            started.elapsed().as_secs_f64()
        );
    }
    if crossings.is_empty() {
        return;
    }

    // Diagnostic: LOOK_TRIPLE_NEAR=x,y,z prints every face's crossing copy
    // within 0.5 mm of the point (which faces saw the triple point).
    if let Ok(spec) = std::env::var("LOOK_TRIPLE_NEAR") {
        let v: Vec<f64> = spec
            .split(',')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        if let [x, y, z] = v.as_slice() {
            for c in &crossings {
                let g = ((c.model[0] - x).powi(2)
                    + (c.model[1] - y).powi(2)
                    + (c.model[2] - z).powi(2))
                .sqrt();
                if g < 0.5 {
                    eprintln!(
                        "TRIPLENEAR face={:?} triple={:?} arcs={:?} model={:?} gap={:e}",
                        c.face, c.triple, c.arcs, c.model, g
                    );
                }
            }
        }
    }
    // Group copies: per (triple, arc), join each crossing to the nearest
    // crossing of another face within one segment along the arc.
    let mut parent: Vec<usize> = (0..crossings.len()).collect();
    let mut by_arc: BTreeMap<([FaceKey2; 3], usize), Vec<(usize, FaceKey2, f64)>> = BTreeMap::new();
    for (index, crossing) in crossings.iter().enumerate() {
        for &(ordinal, segment, t) in &crossing.arcs {
            by_arc.entry((crossing.triple, ordinal)).or_default().push((
                index,
                crossing.face,
                segment as f64 + t,
            ));
        }
    }
    for list in by_arc.values() {
        for &(index, face, position) in list {
            let nearest = list
                .iter()
                .filter(|other| other.1 != face)
                .map(|other| (other.0, (other.2 - position).abs()))
                .filter(|other| other.1 <= 1.0)
                .min_by(|left, right| left.1.total_cmp(&right.1));
            if let Some((other, _)) = nearest {
                let a = find_seed_root(&mut parent, index);
                let b = find_seed_root(&mut parent, other);
                if a != b {
                    if let Some(slot) = parent.get_mut(a.max(b)) {
                        *slot = a.min(b);
                    }
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for index in 0..crossings.len() {
        let root = find_seed_root(&mut parent, index);
        groups.entry(root).or_default().push(index);
    }

    let mut edits: BTreeMap<usize, Vec<TripleEdit>> = BTreeMap::new();
    let mut next_id = 0u64;
    let mut welded_members: BTreeSet<usize> = BTreeSet::new();
    for members in groups.values() {
        let group: Vec<&ArcCrossing> = members.iter().filter_map(|&m| crossings.get(m)).collect();
        if group.len() < 2 {
            super::witness::event("cover", "triple_point_single"); // @witness(cover.triple_point_single)
            continue;
        }
        let faces: BTreeSet<FaceKey2> = group.iter().map(|c| c.face).collect();
        if faces.len() != group.len() {
            super::witness::event("cover", "triple_point_ambiguous"); // @witness(cover.triple_point_ambiguous)
            continue;
        }
        // Only a complete group welds: one copy on each face of its triple.
        // A partial weld would give two of the three arcs the shared point
        // while the third still crosses them at a nearby LOCAL vertex.
        let complete = group.len() == 3
            && group.first().is_some_and(|first| {
                group.iter().all(|c| c.triple == first.triple)
                    && first.triple.iter().all(|face| faces.contains(face))
            });
        if !complete {
            super::witness::event("cover", "triple_point_incomplete"); // @witness(cover.triple_point_incomplete)
            continue;
        }
        let mut model = [0.0f64; 3];
        for crossing in &group {
            for (axis, value) in model.iter_mut().enumerate() {
                *value += crossing.model.get(axis).copied().unwrap_or(0.0) / group.len() as f64;
                // @allow(R2-semantic-default): axis < 3 always; the default is unreachable
            }
        }
        let mut solved_uv: BTreeMap<FaceKey2, [f64; 2]> = BTreeMap::new();
        if let (Some(surfaces), [g0, g1, g2]) = (solve, group.as_slice()) {
            if let (Some(s0), Some(s1), Some(s2)) = (
                surfaces.get(&g0.face),
                surfaces.get(&g1.face),
                surfaces.get(&g2.face),
            ) {
                let in_square = |uv: &[f64; 2]| {
                    uv.iter()
                        .all(|value| (-1.0e-9..=1.0 + 1.0e-9).contains(value))
                };
                match super::realization::solve_triple_point([s0, s1, s2], [g0.uv, g1.uv, g2.uv]) {
                    Some((uvs, point))
                        if uvs.iter().all(in_square)
                            && ((point[0] - model[0]).powi(2)
                                + (point[1] - model[1]).powi(2)
                                + (point[2] - model[2]).powi(2))
                            .sqrt()
                                <= Policy::default_construction().tau_in =>
                    {
                        super::witness::event("cover", "triple_point_solved"); // @witness(cover.triple_point_solved)
                        model = point;
                        for (crossing, uv) in [g0, g1, g2].iter().zip(uvs) {
                            solved_uv.insert(crossing.face, uv);
                        }
                    }
                    Some(_) => {
                        super::witness::event("cover", "triple_point_solve_rejected");
                        // @witness(cover.triple_point_solve_rejected)
                    }
                    None => {
                        super::witness::event("cover", "triple_point_solve_failed");
                        // @witness(cover.triple_point_solve_failed)
                    }
                }
            }
        }
        let id = TRIPLE_POINT_BASE | (next_id & 0x0fff_ffff_ffff_ffff);
        next_id += 1;
        // Per arc: the members that carry it (one per face copy).
        let mut carriers: BTreeMap<usize, Vec<(FaceKey2, f64, [f64; 2])>> = BTreeMap::new();
        for crossing in &group {
            for &(ordinal, segment, t) in &crossing.arcs {
                carriers.entry(ordinal).or_default().push((
                    crossing.face,
                    segment as f64 + t,
                    solved_uv
                        .get(&crossing.face)
                        .copied()
                        .unwrap_or(crossing.uv),
                ));
            }
        }
        let mut applied = false;
        for (ordinal, list) in carriers {
            let [(f0, p0, uv0), (f1, p1, uv1)] = match list.as_slice() {
                [a, b] if a.0 != b.0 => [*a, *b],
                _ => {
                    super::witness::event("cover", "triple_point_incomplete_arc"); // @witness(cover.triple_point_incomplete_arc)
                    continue;
                }
            };
            let lo = p0.min(p1).floor() as usize;
            let hi = p0.max(p1).floor() as usize + 1;
            super::witness::event_if("cover", "triple_point_skew", hi - lo > 1); // @witness(cover.triple_point_skew)
            let mut uv = BTreeMap::new();
            uv.insert(f0, uv0);
            uv.insert(f1, uv1);
            edits.entry(ordinal).or_default().push(TripleEdit {
                lo,
                hi,
                position: 0.5 * (p0 + p1),
                id,
                model,
                uv,
            });
            applied = true;
        }
        super::witness::event_if("cover", "triple_point_welded", applied); // @witness(cover.triple_point_welded)
        if applied {
            welded_members.extend(members.iter().copied());
        }
    }
    // Census of the crossings left unwelded (decides nothing).
    for (index, crossing) in crossings.iter().enumerate() {
        if welded_members.contains(&index) {
            continue;
        }
        let face = crossing.face;
        let partner_of = |ordinal: usize| -> Option<FaceKey2> {
            out.get(&face)?
                .iter()
                .find(|arc| arc.origin.is_some_and(|origin| origin.0 == ordinal))
                .and_then(|arc| arc.origin.map(|origin| origin.1))
        };
        let segment_dir = |ordinal: usize, segment: usize| -> Option<[f64; 2]> {
            let arc = out
                .get(&face)?
                .iter()
                .find(|arc| arc.origin.is_some_and(|origin| origin.0 == ordinal))?;
            let (a, b) = (arc.points.get(segment)?, arc.points.get(segment + 1)?);
            Some([b[0] - a[0], b[1] - a[1]])
        };
        let ((a, sa, _), (b, sb, _)) = (crossing.arcs[0], crossing.arcs[1]);
        let (Some(pa), Some(pb)) = (partner_of(a), partner_of(b)) else {
            super::witness::event("cover", "unwelded_no_partner"); // @witness(cover.unwelded_no_partner)
            continue;
        };
        let sine = match (segment_dir(a, sa), segment_dir(b, sb)) {
            (Some(u), Some(v)) => {
                let (nu, nv) = (
                    (u[0] * u[0] + u[1] * u[1]).sqrt(),
                    (v[0] * v[0] + v[1] * v[1]).sqrt(),
                );
                if nu > 0.0 && nv > 0.0 {
                    ((u[0] * v[1] - u[1] * v[0]) / (nu * nv)).abs()
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };
        let third = out.get(&pa).is_some_and(|arcs| {
            arcs.iter()
                .any(|arc| arc.origin.is_some_and(|origin| origin.1 == pb))
        });
        let kind = if pa.0 == pb.0 {
            "unwelded_same_partner_leaf"
        } else if sine < 1.0e-3 {
            "unwelded_near_parallel"
        } else if third {
            "unwelded_third_exists"
        } else {
            "unwelded_no_third"
        };
        super::witness::event("cover", kind); // @witness(cover.unwelded_same_partner_leaf) @witness(cover.unwelded_near_parallel) @witness(cover.unwelded_third_exists) @witness(cover.unwelded_no_third)
        if kind == "unwelded_third_exists" && crate::boolean::diag::on("LOOK_UNWELDED_TRACE") {
            let mut nearest: Option<(f64, u64, FaceKey2)> = None;
            for (key, arcs) in out.iter() {
                for arc in arcs {
                    for (id, model) in arc.ids.iter().zip(arc.canonical.iter()) {
                        if !(SHARED_ID_BASE..SHARED_ARC_BASE).contains(id) {
                            continue;
                        }
                        let d = ((model[0] - crossing.model[0]).powi(2)
                            + (model[1] - crossing.model[1]).powi(2)
                            + (model[2] - crossing.model[2]).powi(2))
                        .sqrt();
                        if nearest.is_none_or(|(current, ..)| d < current) {
                            nearest = Some((d, *id, *key));
                        }
                    }
                }
            }
            eprintln!(
                "UNWELDED face={face:?} arcs={:?} partners=({pa:?},{pb:?}) model={:?} sine={sine:e} nearest_seed={nearest:?}",
                crossing.arcs, crossing.model
            );
        }
    }

    // Apply per arc, highest range first; an overlapping range on one arc is
    // skipped on every copy alike (the edit set is per arc, not per copy).
    for (ordinal, mut list) in edits {
        // Highest range first, and within one segment the farthest crossing
        // first: each insertion goes right after `lo`, so applying in
        // descending position leaves them in order along the arc. Several
        // crossings inside one single segment do not overlap (an exact
        // two-point chord crossed by several arcs); only overlapping ranges
        // conflict.
        list.sort_by(|left, right| {
            right
                .lo
                .cmp(&left.lo)
                .then(right.position.total_cmp(&left.position))
        });
        let mut accepted: Vec<&TripleEdit> = Vec::new();
        for edit in &list {
            let same_segment = |previous: &&TripleEdit| {
                edit.hi == edit.lo + 1 && previous.lo == edit.lo && previous.hi == edit.hi
            };
            if accepted
                .last()
                .is_some_and(|previous| edit.hi > previous.lo && !same_segment(previous))
            {
                super::witness::event("cover", "triple_point_conflict"); // @witness(cover.triple_point_conflict)
                continue;
            }
            accepted.push(edit);
        }
        for (face, arcs) in out.iter_mut() {
            for arc in arcs
                .iter_mut()
                .filter(|arc| arc.origin.is_some_and(|origin| origin.0 == ordinal))
            {
                for edit in &accepted {
                    let Some(&uv) = edit.uv.get(face) else {
                        // @allow(R2-silent-loss): an edit names only the two face copies of its arc; another face's copy is not this arc
                        continue;
                    };
                    if edit.hi >= arc.points.len()
                        || arc.ids.len() != arc.points.len()
                        || arc.canonical.len() != arc.points.len()
                    {
                        super::witness::event("cover", "triple_point_copy_mismatch"); // @witness(cover.triple_point_copy_mismatch)
                        continue;
                    }
                    let tail_points = arc.points.split_off(edit.hi);
                    let tail_ids = arc.ids.split_off(edit.hi);
                    let tail_canonical = arc.canonical.split_off(edit.hi);
                    arc.points.truncate(edit.lo + 1);
                    arc.ids.truncate(edit.lo + 1);
                    arc.canonical.truncate(edit.lo + 1);
                    arc.points.push(uv);
                    arc.ids.push(edit.id);
                    arc.canonical.push(edit.model);
                    arc.points.extend(tail_points);
                    arc.ids.extend(tail_ids);
                    arc.canonical.extend(tail_canonical);
                }
            }
        }
    }
}

/// Every proper crossing between two traced arcs of one face whose other faces
/// differ from each other and from the face (a three-face crossing).
fn arc_crossings(out: &BTreeMap<FaceKey2, Vec<FaceArc>>) -> Vec<ArcCrossing> {
    let mut crossings = Vec::new();
    for (&face, arcs) in out {
        let traced: Vec<(usize, &FaceArc, FaceKey2, [f64; 4])> = arcs
            .iter()
            .filter_map(|arc| {
                let (ordinal, other) = arc.origin?;
                if arc.points.len() < 2 || arc.canonical.len() != arc.points.len() {
                    return None;
                }
                Some((ordinal, arc, other, uv_box(&arc.points)))
            })
            .collect();
        let mut b_segs: Vec<(f64, f64, f64, f64, usize, [f64; 2], [f64; 2])> = Vec::new();
        let mut b_sweep: Vec<(f64, f64, f64, usize)> = Vec::new();
        let mut b_hits: Vec<usize> = Vec::new();
        for (i, &(oi, ai, fi, bi)) in traced.iter().enumerate() {
            for &(oj, aj, fj, bj) in traced.iter().skip(i + 1) {
                if fi == fj || fi == face || fj == face || !uv_boxes_meet(bi, bj) {
                    continue;
                }
                let mut triple = [face, fi, fj];
                triple.sort_unstable();
                b_segs.clear();
                for (b, pb) in aj.points.windows(2).enumerate() {
                    let (Some(&q0), Some(&q1)) = (pb.first(), pb.get(1)) else {
                        continue;
                    };
                    let qx0 = q0[0].min(q1[0]);
                    let qy0 = q0[1].min(q1[1]);
                    let qx1 = q0[0].max(q1[0]);
                    let qy1 = q0[1].max(q1[1]);
                    if qx0 <= bi[2] && bi[0] <= qx1 && qy0 <= bi[3] && bi[1] <= qy1 {
                        b_segs.push((qx0, qy0, qx1, qy1, b, q0, q1));
                    }
                }
                if b_segs.is_empty() {
                    continue;
                }
                let use_sweep = ai.points.len().saturating_sub(1) * b_segs.len() > 64;
                if use_sweep {
                    b_sweep.clear();
                    for (idx, &(qx0, _, qx1, _, _, _, _)) in b_segs.iter().enumerate() {
                        b_sweep.push((qx0, qx1, qx1, idx));
                    }
                    b_sweep.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.3.cmp(&y.3)));
                    let mut run_max = f64::NEG_INFINITY;
                    for entry in &mut b_sweep {
                        run_max = run_max.max(entry.1);
                        entry.2 = run_max;
                    }
                }
                let segments_i = ai.points.windows(2).zip(ai.canonical.windows(2));
                for (a, (pa, ca)) in segments_i.enumerate() {
                    let (Some(&p0), Some(&p1), Some(&c0), Some(&c1)) =
                        (pa.first(), pa.get(1), ca.first(), ca.get(1))
                    else {
                        continue;
                    };
                    let px0 = p0[0].min(p1[0]);
                    let py0 = p0[1].min(p1[1]);
                    let px1 = p0[0].max(p1[0]);
                    let py1 = p0[1].max(p1[1]);
                    if px0 > bj[2] || bj[0] > px1 || py0 > bj[3] || bj[1] > py1 {
                        continue;
                    }
                    if use_sweep {
                        let hi = b_sweep.partition_point(|e| e.0 <= px1);
                        b_hits.clear();
                        for j in (0..hi).rev() {
                            let (_, qx1, pmax, idx) = b_sweep[j];
                            if pmax < px0 {
                                break;
                            }
                            if qx1 < px0 {
                                continue;
                            }
                            let (_, qy0, _, qy1, _, _, _) = b_segs[idx];
                            if py0 <= qy1 && qy0 <= py1 {
                                b_hits.push(idx);
                            }
                        }
                        b_hits.sort_unstable();
                        for &idx in &b_hits {
                            let (_, _, _, _, b, q0, q1) = b_segs[idx];
                            let Some((t, u)) = segment_crossing(p0, p1, q0, q1) else {
                                continue;
                            };
                            let inside =
                                |x: f64| x > CROSSING_END_MARGIN && x < 1.0 - CROSSING_END_MARGIN;
                            if !inside(t) || !inside(u) {
                                continue;
                            }
                            crossings.push(ArcCrossing {
                                face,
                                triple,
                                arcs: [(oi, a, t), (oj, b, u)],
                                uv: [p0[0] + t * (p1[0] - p0[0]), p0[1] + t * (p1[1] - p0[1])],
                                model: [
                                    c0[0] + t * (c1[0] - c0[0]),
                                    c0[1] + t * (c1[1] - c0[1]),
                                    c0[2] + t * (c1[2] - c0[2]),
                                ],
                            });
                        }
                    } else {
                        for &(qx0, qy0, qx1, qy1, b, q0, q1) in &b_segs {
                            if px0 > qx1 || qx0 > px1 || py0 > qy1 || qy0 > py1 {
                                continue;
                            }
                            let Some((t, u)) = segment_crossing(p0, p1, q0, q1) else {
                                continue;
                            };
                            let inside =
                                |x: f64| x > CROSSING_END_MARGIN && x < 1.0 - CROSSING_END_MARGIN;
                            if !inside(t) || !inside(u) {
                                continue;
                            }
                            crossings.push(ArcCrossing {
                                face,
                                triple,
                                arcs: [(oi, a, t), (oj, b, u)],
                                uv: [p0[0] + t * (p1[0] - p0[0]), p0[1] + t * (p1[1] - p0[1])],
                                model: [
                                    c0[0] + t * (c1[0] - c0[0]),
                                    c0[1] + t * (c1[1] - c0[1]),
                                    c0[2] + t * (c1[2] - c0[2]),
                                ],
                            });
                        }
                    }
                }
            }
        }
    }
    crossings
}

fn uv_box(points: &[[f64; 2]]) -> [f64; 4] {
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for point in points {
        out[0] = out[0].min(point[0]);
        out[1] = out[1].min(point[1]);
        out[2] = out[2].max(point[0]);
        out[3] = out[3].max(point[1]);
    }
    out
}

fn uv_boxes_meet(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// The parameters `(t, u)` of the crossing of segments `p0p1` and `q0q1`;
/// `None` when they are parallel or do not meet.
fn segment_crossing(p0: [f64; 2], p1: [f64; 2], q0: [f64; 2], q1: [f64; 2]) -> Option<(f64, f64)> {
    let r = [p1[0] - p0[0], p1[1] - p0[1]];
    let s = [q1[0] - q0[0], q1[1] - q0[1]];
    let denominator = r[0] * s[1] - r[1] * s[0];
    if denominator == 0.0 {
        return None;
    }
    let w = [q0[0] - p0[0], q0[1] - p0[1]];
    let t = (w[0] * s[1] - w[1] * s[0]) / denominator;
    let u = (w[0] * r[1] - w[1] * r[0]) / denominator;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some((t, u))
}

/// Dedups consecutive points and, when identity and coordinate are present in
/// lockstep, their triples. A point with no `ids`/`canonical` (a certified
/// fallback arc) is still kept: `ordered` expresses the absence, and the old
/// `let ... else { continue }` dropped the whole arc on it.
fn dedup_face_arc(arc: FaceArc) -> FaceArc {
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(arc.points.len());
    let mut ids: Vec<u64> = Vec::with_capacity(arc.ids.len());
    let mut canonical: Vec<[f64; 3]> = Vec::with_capacity(arc.canonical.len());
    let ordered = arc.ids.len() == arc.points.len() && arc.canonical.len() == arc.points.len();
    for index in 0..arc.points.len() {
        let point = arc.points[index];
        let duplicate = points.last().is_some_and(|last| {
            (last[0] - point[0]).abs() <= POINT_TOL && (last[1] - point[1]).abs() <= POINT_TOL
        });
        if duplicate {
            continue;
        }
        points.push(point);
        if ordered {
            if let (Some(&id), Some(&coordinate)) = (arc.ids.get(index), arc.canonical.get(index)) {
                ids.push(id);
                canonical.push(coordinate);
            }
        }
    }
    FaceArc {
        points,
        ids: if ordered { ids } else { Vec::new() },
        canonical: if ordered { canonical } else { Vec::new() },
        partner: arc.partner,
        origin: arc.origin,
        also: arc.also,
    }
}

/// The authored loop parameters of one face, in loop order.
///
/// The recorded `loop_uv` candidate set can be transposed relative to the
/// authored loop (the same corner parameters in a different order). Each loop
/// vertex is matched to the nearest unused candidate on the exact surface, the
/// same correction the trace uses, so a corner id is attached to the DCEL
/// vertex that actually carries that authored vertex.
pub(super) fn authored_loop_uv(leaf: &LeafSolid, reference: FaceRef) -> Option<Vec<[f64; 2]>> {
    // Pure in (leaf, face), like `face_surface`: computed once per process.
    type Cache =
        std::sync::Mutex<std::collections::HashMap<(u64, u32, u64), Option<Vec<[f64; 2]>>>>;
    static CACHE: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let key = (
        leaf.witness(),
        reference.face(),
        face_fingerprint(leaf, reference.face()),
    );
    // This thread's copy first (no lock), then the process cache.
    type Local = std::collections::HashMap<(u64, u32, u64), Option<Vec<[f64; 2]>>>;
    thread_local! {
        static LOCAL: std::cell::RefCell<Local> = std::cell::RefCell::new(Local::new());
    }
    if let Some(hit) = LOCAL.with(|local| local.borrow().get(&key).cloned()) {
        super::witness::event("perf", "authored_loop_uv_cached"); // @witness(perf.authored_loop_uv_cached)
        return hit;
    }
    if let Some(hit) = cache.lock().ok().and_then(|map| map.get(&key).cloned()) {
        super::witness::event("perf", "authored_loop_uv_cached"); // @witness(perf.authored_loop_uv_cached)
        LOCAL.with(|local| local.borrow_mut().insert(key, hit.clone()));
        return hit;
    }
    let built = authored_loop_uv_uncached(leaf, reference);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, built.clone());
    }
    LOCAL.with(|local| local.borrow_mut().insert(key, built.clone()));
    built
}

fn authored_loop_uv_uncached(leaf: &LeafSolid, reference: FaceRef) -> Option<Vec<[f64; 2]>> {
    let face = leaf.boundary().faces().get(reference.face() as usize)?;
    let loop_ = face.loop_();
    let candidates: Vec<[f64; 2]> = if let Some(net) = face.net() {
        net.loop_uv().to_vec()
    } else if loop_.len() == 4 {
        vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
    } else {
        return None;
    };
    if candidates.len() != loop_.len() {
        return None;
    }
    let surface = face_surface(leaf, reference).ok()?.surface;
    let mut used = vec![false; candidates.len()];
    let mut out = Vec::with_capacity(loop_.len());
    for &vertex in loop_ {
        let authored = leaf.boundary().vertices().get(vertex)?;
        let target = Point3::new(authored[0], authored[1], authored[2]);
        let mut best: Option<(f64, usize, [f64; 2])> = None;
        for (index, uv) in candidates.iter().enumerate() {
            // @allow(R2-semantic-default): index comes from candidates.iter().enumerate(), so the read is always present
            if used.get(index).copied().unwrap_or(true) {
                // @allow(R2-semantic-default): index comes from candidates.iter().enumerate(), so the read is always present
                continue;
            }
            let point = surface.subs(uv[0], uv[1]);
            let gap = ((point.x - target.x).powi(2)
                + (point.y - target.y).powi(2)
                + (point.z - target.z).powi(2))
            .sqrt();
            if best.is_none_or(|(current, _, _)| gap < current) {
                best = Some((gap, index, *uv));
            }
        }
        let (_, index, uv) = best?;
        if let Some(slot) = used.get_mut(index) {
            *slot = true;
        }
        out.push(uv);
    }
    Some(out)
}

/// The uv distance from a point to the segment `a..b`.
pub(super) fn point_segment_gap_uv(point: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let length2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if length2 > 0.0 {
        (((point[0] - a[0]) * ab[0]) + ((point[1] - a[1]) * ab[1])) / length2
    } else {
        0.0
    }
    .clamp(0.0, 1.0);
    let nearest = [a[0] + t * ab[0], a[1] + t * ab[1]];
    ((point[0] - nearest[0]).powi(2) + (point[1] - nearest[1]).powi(2)).sqrt()
}

/// The authored edge nearest a uv point, with the uv distance to it.
fn authored_edge_for(
    leaf: &LeafSolid,
    reference: FaceRef,
    uv: [f64; 2],
) -> Option<((usize, usize), f64)> {
    let face = leaf.boundary().faces().get(reference.face() as usize)?;
    let loop_ = face.loop_();
    let parameters = authored_loop_uv(leaf, reference)?;
    if loop_.is_empty() || parameters.len() != loop_.len() {
        return None;
    }
    let count = loop_.len();
    let mut best: Option<((usize, usize), f64)> = None;
    for index in 0..count {
        let a = parameters[index];
        let b = parameters[(index + 1) % count];
        let gap = point_segment_gap_uv(uv, a, b);
        if best.is_none_or(|(_, current)| gap < current) {
            best = Some(((loop_[index], loop_[(index + 1) % count]), gap));
        }
    }
    best
}

/// The authored edge a fallback arc end lands on when no seed can give it the
/// shared identity its neighbour uses. `None` when the end is not on an
/// authored edge or a matching seed already covers it. A seed counts only when
/// it names the same authored edge (on the same leaf), its partner leaf is the
/// pair's partner, and its model point is within `tau_in` of the arc end. The
/// edge is named, never minted from coordinates.
fn fallback_end_edge_without_seed(
    leaf: &LeafSolid,
    key: (usize, u32),
    uv: [f64; 2],
    end_model: [f64; 3],
    partner_leaf: usize,
    seeds: &[super::float_trace::EdgeFaceSeed],
    tau_in: f64,
) -> Option<(usize, usize)> {
    let (edge, distance) = authored_edge_for(leaf, FaceRef::new(key.0, key.1), uv)?;
    if distance > POINT_TOL {
        return None;
    }
    let (edge_lo, edge_hi) = if edge.0 <= edge.1 {
        edge
    } else {
        (edge.1, edge.0)
    };
    let has_seed = seeds.iter().any(|seed| {
        if seed.id.edge_leaf != key.0
            || seed.id.other_leaf != partner_leaf
            || (seed.id.edge_lo, seed.id.edge_hi) != (edge_lo, edge_hi)
        {
            return false;
        }
        let dx = seed.model[0] - end_model[0];
        let dy = seed.model[1] - end_model[1];
        let dz = seed.model[2] - end_model[2];
        (dx * dx + dy * dy + dz * dz).sqrt() <= tau_in
    });
    if has_seed {
        None
    } else {
        Some(edge)
    }
}

/// The canonical identity/coordinate of every DCEL vertex of one face.
fn canonical_vertices(
    leaf: &LeafSolid,
    reference: FaceRef,
    certificate: &crate::face_arrangement::FaceArrangementCertificate,
    arc_records: &[Option<(Vec<u64>, Vec<[f64; 3]>)>],
    authored: &BTreeMap<[u64; 3], (u64, [f64; 3])>,
) -> BTreeMap<usize, (u64, [f64; 3])> {
    let mut out = BTreeMap::new();
    let dcel_index = DcelVertexIndex::new(&certificate.dcel.vertices);
    let mut margins = super::witness::MarginRecord::default();
    for (arc_index, record) in arc_records.iter().enumerate() {
        let Some((ids, coordinates)) = record else {
            continue;
        };
        let Some(arc) = certificate.arcs.get(arc_index) else {
            continue;
        };
        for (index, uv) in arc.vertices.iter().enumerate() {
            let (Some(&identity), Some(&coordinate)) = (ids.get(index), coordinates.get(index))
            else {
                continue;
            };
            if let Some(vertex) = dcel_index.find(&certificate.dcel.vertices, *uv, &mut margins) {
                out.entry(vertex).or_insert((identity, coordinate));
                let second = out
                    .get(&vertex)
                    .is_some_and(|existing| existing.0 != identity);
                super::witness::event_if("cover", "vertex_second_identity", second);
                // @witness(cover.vertex_second_identity)
                if second && crate::boolean::diag::on("LOOK_IDENTITY_COLLISION") {
                    let existing = out.get(&vertex).copied().unwrap_or((0, [0.0; 3]));
                    let place = certificate
                        .dcel
                        .vertices
                        .get(vertex)
                        .copied()
                        .unwrap_or([f64::NAN; 2]);
                    let duv = (place[0] - uv[0]).hypot(place[1] - uv[1]);
                    let dmodel = (0..3)
                        .map(|axis| (existing.1[axis] - coordinate[axis]).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    eprintln!(
                        "IDENTCOLLIDE face={}:{} dcel={vertex} uv={uv:?} vertex_uv={place:?} duv={duv:e} keep={:#x}({})@{:?} drop={:#x}({})@{:?} dmodel={dmodel:e}",
                        reference.leaf(),
                        reference.face(),
                        existing.0,
                        identity_kind(existing.0),
                        existing.1,
                        identity,
                        identity_kind(identity),
                        coordinate
                    );
                }
            } else {
                super::witness::event("cover", "identity_vertex_missed"); // @witness(cover.identity_vertex_missed)
            }
        }
    }
    // Authored vertices win over an arc endpoint at the same corner: both
    // faces of an authored edge carry the same global identity and coordinate.
    if let Some(face) = leaf.boundary().faces().get(reference.face() as usize) {
        if let Some(parameters) = authored_loop_uv(leaf, reference) {
            for (&vertex, uv) in face.loop_().iter().zip(parameters.iter()) {
                let Some(coordinate) = leaf.boundary().vertices().get(vertex) else {
                    continue;
                };
                if let Some(dcel) = dcel_index.find(&certificate.dcel.vertices, *uv, &mut margins) {
                    // The identity table's class id and one position (S9a):
                    // coincident corners of two leaves are one identity with
                    // one coordinate (gridcaps flush unions).
                    let (identity, position) = authored
                        .get(&bits3(*coordinate))
                        .copied()
                        .unwrap_or((vertex as u64, *coordinate));
                    out.insert(dcel, (identity, position));
                } else {
                    super::witness::event("cover", "authored_vertex_missed"); // @witness(cover.authored_vertex_missed)
                }
            }
        }
    }
    super::witness::margin_merge("cover.find_dcel_vertex", &margins);
    // Census (decides nothing): what passes through each DCEL vertex that no
    // arc record or authored corner named (the future local ids).
    for (vertex, _) in certificate.dcel.vertices.iter().enumerate() {
        if out.contains_key(&vertex) {
            continue;
        }
        let mut arcs: BTreeSet<usize> = BTreeSet::new();
        let (mut ring, mut bridge) = (false, false);
        for edge in &certificate.dcel.edges {
            if edge.from != vertex && edge.to != vertex {
                continue;
            }
            match edge.arc {
                Some(arc) => {
                    arcs.insert(arc);
                }
                None if edge.segment == usize::MAX => bridge = true,
                None => ring = true,
            }
        }
        let kind = match (arcs.len(), ring, bridge) {
            (0, _, _) => "unnamed_ring_only",
            (1, false, false) => "unnamed_single_arc",
            (1, true, _) => "unnamed_arc_ring",
            (1, false, true) => "unnamed_arc_bridge",
            _ => "unnamed_arc_arc",
        };
        super::witness::event("cover", kind); // @witness(cover.unnamed_ring_only) @witness(cover.unnamed_single_arc) @witness(cover.unnamed_arc_ring) @witness(cover.unnamed_arc_bridge) @witness(cover.unnamed_arc_arc)
    }
    out
}

/// The sorted DCEL vertex set of one lifted cell, keyed through the exact
/// model-coordinate map.
fn cell_vertex_key(
    cell: &RegularLeaf,
    bits_to_vertex: &BTreeMap<[u64; 3], usize>,
) -> Option<Vec<usize>> {
    let mut key = Vec::with_capacity(cell.vertices().len());
    for coordinate in cell.vertices() {
        super::witness::event_if(
            "cover",
            "cell_key_miss",
            !bits_to_vertex.contains_key(&bits3(*coordinate)),
        ); // @witness(cover.cell_key_miss)
        key.push(*bits_to_vertex.get(&bits3(*coordinate))?);
    }
    key.sort_unstable();
    key.dedup();
    Some(key)
}

/// The authored-vertex map of one leaf by exact coordinate bits: the identity
/// table's class id (S9a) and the class's one model position. A shared class
/// whose members differ by rounding must name the same point on both leaves,
/// so consumers read the class position, never the member's own coordinate.
fn authored_vertex_map(
    leaf_solid: &LeafSolid,
    leaf: usize,
    table: &super::identity_table::IdentityTable,
) -> BTreeMap<[u64; 3], (u64, [f64; 3])> {
    leaf_solid.boundary().vertices().iter().enumerate().fold(
        BTreeMap::new(),
        |mut map, (index, point)| {
            let id = table
                .vertex_ids
                .get(&(leaf, index))
                .copied()
                .unwrap_or((leaf as u64) << 32 | index as u64);
            let position = table
                .vertex_points
                .get(&(leaf, index))
                .copied()
                .unwrap_or(*point);
            map.entry(bits3(*point)).or_insert((id, position));
            map
        },
    )
}

/// The canonical identity/coordinate of one cell vertex under the float path's
/// identity namespaces (I-ID): a coordinate bit-equal to an authored vertex
/// keeps that authored id; a coordinate bit-equal to a trace canonical point
/// carries the cross-operand shared id and coordinate; anything else gets the
/// per-face local id. Identity is decided by exact bits, never a tolerance.
fn canonical_cell_identity(
    coordinate: [f64; 3],
    position: usize,
    authored: &BTreeMap<[u64; 3], (u64, [f64; 3])>,
    bits_to_vertex: &BTreeMap<[u64; 3], usize>,
    canonical: &BTreeMap<usize, (u64, [f64; 3])>,
    leaf: usize,
    face: u32,
    on_boundary: bool,
) -> (u64, [f64; 3]) {
    let bits = bits3(coordinate);
    if let Some(&(identity, point)) = authored.get(&bits) {
        // The authored vertex class's one position (S9a): a shared class
        // whose members differ by rounding names the same point on both
        // leaves, so R6 welds the two copies by identity.
        return (identity, point);
    }
    let (identity, point) = match bits_to_vertex.get(&bits).copied() {
        Some(vertex) => match canonical.get(&vertex) {
            Some((identity, canonical_coordinate)) => (*identity, *canonical_coordinate),
            None => {
                // The DCEL vertex exists but no arc record gave it an identity.
                super::witness::event("cover", "identity_fallback_no_record"); // @witness(cover.identity_fallback_no_record)
                (local_vertex_identity(leaf, face, vertex), coordinate)
            }
        },
        None => {
            // The coordinate has no DCEL vertex at all; identity is per-face local.
            super::witness::event("cover", "identity_fallback_no_vertex"); // @witness(cover.identity_fallback_no_vertex)
            (
                local_vertex_identity(leaf, face, 0x0f_ffff & position),
                coordinate,
            )
        }
    };
    if (LOCAL_ID_BASE..SHARED_ID_BASE).contains(&identity) {
        // A LOCAL id minted on the authored face boundary is the defect the
        // ladder measures; it is counted, never renamed here.
        super::witness::event_if("cover", "local_on_authored_edge", on_boundary);
        // @witness(cover.local_on_authored_edge)
        if super::provenance::on() {
            let distance = |other: [f64; 3]| {
                ((other[0] - point[0]).powi(2)
                    + (other[1] - point[1]).powi(2)
                    + (other[2] - point[2]).powi(2))
                .sqrt()
            };
            let named = canonical
                .values()
                .map(|(id, at)| (*id, distance(*at)))
                .chain(authored.values().map(|(id, at)| (*id, distance(*at))))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            super::provenance::note(identity, || {
                format!(
                    "arrangement: local vertex minted on face {leaf}:{face} (on_boundary={on_boundary}); nearest named {:?}",
                    named.map(|(id, gap)| (format!("{id:#x}"), format!("{gap:.3e}")))
                )
            });
        }
        // LOOK_LOCAL_TRACE=leaf:face (debug only): why a vertex has no name.
        // A local id next to a named vertex is the "arrangement minted its own
        // crossing" signature (corner m015: 1.6e-5 mm from seed 0x15).
        if super::diag::face("LOOK_LOCAL_TRACE", leaf, face) {
            let distance = |other: [f64; 3]| {
                ((other[0] - point[0]).powi(2)
                    + (other[1] - point[1]).powi(2)
                    + (other[2] - point[2]).powi(2))
                .sqrt()
            };
            let named = canonical
                .values()
                .map(|(id, at)| (*id, distance(*at)))
                .chain(authored.values().map(|(id, at)| (*id, distance(*at))))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            eprintln!(
                "LOCALID {identity:#x} face={leaf}:{face} at={point:?} on_boundary={on_boundary} dcel_vertex={} nearest_named={:?}",
                bits_to_vertex.contains_key(&bits),
                named.map(|(id, gap)| (format!("{id:#x}"), gap))
            );
        }
    }
    (identity, point)
}

/// Rewrites one lifted float cell so every vertex carries a unique identity:
/// authored corners keep their global authored id, arc vertices carry the
/// cross-operand shared id/coordinate, and everything else gets a face-local
/// id. This removes the per-DCEL-face synthetic ids that collide across faces.
///
/// Canonical identities make a dangling slit visible: a DCEL face that retraces
/// the same arc out and back (`X -> seed -> X`) yields the same id at both
/// passes, which the cell audit forbids. Such an immediate backtrack encloses
/// no area, so the canonical cell drops the two retraced edges and rebuilds the
/// loop from the surviving directed edges.
fn remap_float_cell(
    cell: &RegularLeaf,
    authored: &BTreeMap<[u64; 3], (u64, [f64; 3])>,
    bits_to_vertex: &BTreeMap<[u64; 3], usize>,
    canonical: &BTreeMap<usize, (u64, [f64; 3])>,
    partners: &BTreeMap<u64, usize>,
    face_partner: Option<usize>,
    on_boundary: &[bool],
    reverse: bool,
    leaf: usize,
    face: u32,
    conformity: &mut SeedConformity,
    edge_traces: Option<&BTreeMap<(u64, u64), usize>>,
    also_by_pair: &BTreeMap<(u64, u64), u128>,
    shared_edges: Option<&Vec<super::identity_table::SharedEdgeStretch>>,
) -> Option<RegularLeaf> {
    let loops = cell.loops().to_vec();
    let mut ids = Vec::with_capacity(cell.vertices().len());
    let mut vertices = Vec::with_capacity(cell.vertices().len());
    let mut dcel_vertices: Vec<Option<usize>> = Vec::with_capacity(cell.vertices().len());
    for (position, coordinate) in cell.vertices().iter().enumerate() {
        let dcel_vertex = bits_to_vertex.get(&bits3(*coordinate)).copied();
        let on_boundary_here = dcel_vertex // @allow(R2-semantic-default): a missing DCEL vertex is not on the boundary, the conservative answer
            .and_then(|vertex| on_boundary.get(vertex).copied())
            .unwrap_or(false);
        let (identity, point) = canonical_cell_identity(
            *coordinate,
            position,
            authored,
            bits_to_vertex,
            canonical,
            leaf,
            face,
            on_boundary_here,
        );
        ids.push(identity);
        vertices.push(point);
        dcel_vertices.push(dcel_vertex);
    }
    let sources: Vec<CellSegmentSource> = cell
        .segments()
        .iter()
        .map(|segment| segment.source())
        .collect();
    // The partner the lift read off each segment's producing arc.
    let arc_partners: Vec<Option<usize>> = cell
        .segments()
        .iter()
        .map(|segment| segment.partner())
        .collect();
    let mut cursor = 0usize;
    let mut loop_edges: Vec<Vec<(usize, usize, CellSegmentSource, bool, Option<usize>)>> =
        Vec::new();
    for loop_ in &loops {
        let count = loop_.len();
        let mut edges = Vec::with_capacity(count);
        for step in 0..count {
            let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count)) else {
                continue;
            };
            let arc_partner = arc_partners.get(cursor).copied().flatten();
            let mut source = match sources.get(cursor).copied() {
                Some(source) => source,
                None => {
                    super::witness::event("cover", "segment_source_missing"); // @witness(cover.segment_source_missing)
                    CellSegmentSource::FaceBoundary
                }
            };
            cursor += 1;
            // `produced` is true only for a segment the trace actually
            // produced: a trace 1-cell names its producing pair's other leaf.
            let mut produced = source == CellSegmentSource::Trace;
            // A bridge segment (arc None) joins an off-boundary arc endpoint to
            // the nearest domain-boundary point. It is not an authored edge and
            // must not be a same-side adjacency edge: relabel it as a trace
            // segment so R4 excludes it. A bridge has no producing pair.
            let endpoints_on_boundary = dcel_vertices // @allow(R2-semantic-default): a missing DCEL vertex is not on the boundary, the conservative answer
                .get(from)
                .copied()
                .flatten()
                .and_then(|vertex| on_boundary.get(vertex).copied())
                .unwrap_or(false)
                && dcel_vertices // @allow(R2-semantic-default): a missing DCEL vertex is not on the boundary, the conservative answer
                    .get(to)
                    .copied()
                    .flatten()
                    .and_then(|vertex| on_boundary.get(vertex).copied())
                    .unwrap_or(false);
            if source == CellSegmentSource::FaceBoundary && !endpoints_on_boundary {
                source = CellSegmentSource::Trace;
                produced = false;
            }
            edges.push((from, to, source, produced, arc_partner));
        }
        loop_edges.push(edges);
    }
    if reverse {
        for edges in &mut loop_edges {
            edges.reverse();
            for edge in edges.iter_mut() {
                std::mem::swap(&mut edge.0, &mut edge.1);
            }
        }
    }
    // Remove every immediate backtrack `X -> Y -> X` (a dangling slit). The
    // canonical ids expose it as a repeated vertex; the two directed edges
    // enclose no area and are not part of the cell.
    for edges in &mut loop_edges {
        loop {
            let n = edges.len();
            if n < 2 {
                break;
            }
            let mut hit = None;
            for index in 0..n {
                let (Some(&(from, to, _, _, _)), Some(&(next_from, next_to, _, _, _))) =
                    (edges.get(index), edges.get((index + 1) % n))
                else {
                    continue;
                };
                let backtrack = ids.get(from) == ids.get(next_to)
                    && ids.get(to) == ids.get(next_from)
                    && ids.get(from) != ids.get(to);
                if backtrack {
                    hit = Some(index);
                    break;
                }
            }
            let Some(index) = hit else { break };
            let next = (index + 1) % n;
            let (high, low) = if index > next {
                (index, next)
            } else {
                (next, index)
            };
            edges.remove(high);
            edges.remove(low);
            conformity.slits_dropped += 1;
            super::witness::event("cover", "slit_dropped"); // @witness(cover.slit_dropped)
        }
    }
    let mut position_of: BTreeMap<u64, usize> = BTreeMap::new();
    let mut rebuilt_ids: Vec<u64> = Vec::new();
    let mut rebuilt_vertices: Vec<[f64; 3]> = Vec::new();
    let cell_uvs = cell.uvs();
    let keep_uvs = cell_uvs.len() == vertices.len();
    let mut rebuilt_uvs: Vec<[f64; 2]> = Vec::new();
    let mut rebuilt_loops: Vec<Vec<usize>> = Vec::new();
    let mut segments = Vec::new();
    for edges in &loop_edges {
        let mut loop_ = Vec::with_capacity(edges.len());
        for &(from, to, source, produced, arc_partner) in edges {
            let (Some(&id), Some(&to_id)) = (ids.get(from), ids.get(to)) else {
                super::witness::event("cover", "cell_edge_without_id"); // @witness(cover.cell_edge_without_id)
                continue;
            };
            let position = *position_of.entry(id).or_insert_with(|| {
                let index = rebuilt_ids.len();
                rebuilt_ids.push(id);
                rebuilt_vertices.push(vertices[from]);
                if keep_uvs {
                    rebuilt_uvs.push(cell_uvs[from]);
                }
                index
            });
            loop_.push(position);
            // A trace 1-cell names the other leaf of the arc that made it
            // (T3's J(e)). The end vertices' identities are only a fallback:
            // a vertex renamed to an authored or LOCAL id carries no partner,
            // and on a face crossed by several leaves `face_partner` is None,
            // so the old lookup left the cell partnerless (R4 SeedUncertified,
            // f1/ladder/02: partnerless_edges=1525).
            let partner = if produced {
                let known = |key: &u64| {
                    partners
                        .get(key)
                        .copied()
                        .filter(|leaf| *leaf != usize::MAX)
                };
                let by_id = known(&id).or_else(|| known(&to_id)).or(face_partner);
                super::witness::event_if(
                    "cover",
                    "trace_partner_disagrees",
                    matches!((arc_partner, by_id), (Some(a), Some(b)) if a != b),
                ); // @witness(cover.trace_partner_disagrees)
                arc_partner.or(by_id)
            } else {
                None
            };
            // A boundary 1-cell along an authored edge where the other leaf
            // crosses this face's leaf (see EdgeTraceCells) is a trace 1-cell
            // naming the host leaf.
            let edge_trace = edge_traces
                .and_then(|cells| cells.get(&(id.min(to_id), id.max(to_id))).copied())
                .filter(|_| source == CellSegmentSource::FaceBoundary);
            if edge_trace.is_some() && super::diag::face("LOOK_SHARED_TRACE", leaf, face) {
                eprintln!(
                    "EDGETRACECELL {leaf}:{face} {id:#x}->{to_id:#x} host_leaf={edge_trace:?} (chord coverage)"
                );
            }
            // A boundary 1-cell on a stretch shared with another leaf's
            // authored edge, where the two leaves cross (four-face test).
            let edge_trace = edge_trace.or_else(|| {
                let stretches = shared_edges?;
                if source != CellSegmentSource::FaceBoundary {
                    return None;
                }
                let (a, b) = (*vertices.get(from)?, *vertices.get(to)?);
                let found = shared_edge_flip(stretches, a, b);
                if super::diag::face("LOOK_SHARED_TRACE", leaf, face) {
                    let positions: Vec<_> = stretches
                        .iter()
                        .map(|st| {
                            (
                                st.other_leaf,
                                polyline_position(&st.points, a),
                                polyline_position(&st.points, b),
                            )
                        })
                        .collect();
                    eprintln!(
                        "SHAREDCELL {leaf}:{face} {id:#x}->{to_id:#x} a={a:?} b={b:?} found={found:?} pos={positions:?}"
                    );
                }
                super::witness::event_if("cover", "shared_edge_retagged", found.is_some()); // @witness(cover.shared_edge_retagged)
                found
            });
            let (source, partner) = match edge_trace {
                Some(host_leaf) => {
                    super::witness::event("cover", "edge_trace_retagged"); // @witness(cover.edge_trace_retagged)
                    (CellSegmentSource::Trace, Some(host_leaf))
                }
                None => (source, partner),
            };
            let also = if source == CellSegmentSource::Trace {
                also_by_pair
                    .get(&(id.min(to_id), id.max(to_id)))
                    .copied()
                    .unwrap_or(0)
            } else {
                0
            };
            segments.push(CellSegment::with_partner(id, to_id, source, partner).with_also(also));
        }
        rebuilt_loops.push(loop_);
    }
    let ids = rebuilt_ids;
    let vertices = rebuilt_vertices;
    let loops = rebuilt_loops;
    super::witness::event_if(
        "cover",
        "rebuild_certified",
        matches!(cell.grade(), P2Grade::Certified),
    ); // @witness(cover.rebuild_certified)
       // Every loop collapsed below three distinct identities: the cell's
       // vertices all welded onto at most two points, so it encloses no area.
    let collapsed = loops.iter().all(|loop_| {
        let mut distinct: Vec<u64> = loop_.iter().filter_map(|&v| ids.get(v).copied()).collect();
        distinct.sort_unstable();
        distinct.dedup();
        distinct.len() < 3
    });
    let rebuild_trace = crate::boolean::diag::on("LOOK_REBUILD_TRACE")
        .then(|| (loops.clone(), ids.clone(), vertices.clone()));
    let rebuilt = match cell.grade() {
        P2Grade::Certified => RegularLeaf::certified_with_cell(
            leaf,
            face,
            cell.param(),
            vertices,
            loops,
            ids,
            cell.chart().clone(),
            cell.side(),
            segments,
        ),
        _ => RegularLeaf::graded_with_cell(
            leaf,
            face,
            cell.param(),
            vertices,
            loops,
            ids,
            cell.chart().clone(),
            cell.side(),
            segments,
            cell.grade().clone(),
            cell.measure(),
        ),
    };
    match rebuilt {
        Some(cell) => Some(if keep_uvs {
            cell.with_uvs(rebuilt_uvs)
        } else {
            cell
        }),
        None => {
            if let Some((loops, ids, vertices)) = &rebuild_trace {
                eprintln!(
                    "REBUILD_REJECTED leaf={leaf} face={face} loops={loops:?} ids={ids:x?} vertices={vertices:?}"
                );
            }
            super::witness::event("cover", "rebuild_fallback"); // @witness(cover.rebuild_fallback)
            if collapsed {
                // A zero-area cell is dropped; the raw cell would carry its
                // provisional per-DCEL ids into the cover (r3_identity).
                super::witness::event("cover", "degenerate_cell_dropped"); // @witness(cover.degenerate_cell_dropped)
                return None;
            }
            conformity.rebuild_rejected += 1;
            Some(cell.clone())
        }
    }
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

    // The exact conversion census. The trace builds its own face cache; this
    // loop keeps the L1/L5 counters and the typed conversion residuals.
    let mut surfaces: BTreeMap<(usize, u32), SharedSurface> = BTreeMap::new();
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

    // The complete-start-set trace: edgeâ€“face seeds first, then arcs between
    // them glued by identity. No mesh SSI, no proximity joins.
    let cover_started = std::time::Instant::now();
    let trace = super::float_trace::trace_operands(leaves, pairs, trace_state);
    super::witness::stage_time("R3.cover.trace_total", cover_started, "");
    let arcs_started = std::time::Instant::now();
    report.seeds = trace.report.seeds;
    report.degree_hist = trace.report.degree_hist.clone();
    report.broadphase_misses = trace.report.broadphase_misses;
    report.edge_side_gap_max = trace.report.edge_side_gap_max;
    report.seeds_on_non_crossed = trace.report.seeds_on_non_crossed;
    report.pairs_tested = trace.report.pairs_tested;
    report.loop_free_pass = trace.report.loop_free_pass;
    report.loop_free_fail = trace.report.loop_free_fail;
    report.interior_seeds = trace.report.interior_seeds;
    report.closed_curves = trace.report.closed_curves;
    report.open_curves = trace.report.open_curves;
    report.unmatched_exit = trace.report.unmatched_exit;
    report.trace_max_eta = trace.report.max_eta;
    report.trace_singular = trace.report.singular;
    report.trace_arcs = trace.report.arcs;
    let degrees = trace
        .report
        .degree_hist
        .iter()
        .map(|(degree, count)| format!("{degree}={count}"))
        .collect::<Vec<_>>()
        .join(",");
    eprintln!(
        "G-2 trace: seeds={} degree_hist=[{}] broadphase_misses={} edge_side_gap_max={:.6e} \
         seeds_on_non_crossed={} pairs_tested={} loop_free_pass={} loop_free_fail={} \
         interior_seeds={} closed_curves={} open_curves={} unmatched_exit={} \
         trace_max_eta={:.6e} trace_singular={} trace_arcs={} edge_samples={} loop_free_grid={}",
        trace.report.seeds,
        degrees,
        trace.report.broadphase_misses,
        trace.report.edge_side_gap_max,
        trace.report.seeds_on_non_crossed,
        trace.report.pairs_tested,
        trace.report.loop_free_pass,
        trace.report.loop_free_fail,
        trace.report.interior_seeds,
        trace.report.closed_curves,
        trace.report.open_curves,
        trace.report.unmatched_exit,
        trace.report.max_eta,
        trace.report.singular,
        trace.report.arcs,
        trace.report.edge_samples,
        trace.report.loop_free_grid,
    );
    for item in &trace.report.degree_items {
        eprintln!("G-2 trace degree: {item}");
    }
    if std::env::var("LOOK_G2_TRACE").as_deref() == Ok("1") {
        for item in &trace.report.unmatched_items {
            eprintln!("G-2 trace unmatched: {item}");
        }
        for item in &trace.report.singular_items {
            eprintln!("G-2 trace singular: {item}");
        }
    }

    let mut conformity = SeedConformity::default();
    let mut edge_trace_cells = EdgeTraceCells::new();
    let mut identity_table =
        super::identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
    let mut face_arcs: BTreeMap<(usize, u32), Vec<FaceArc>> = trace_face_arcs(
        leaves,
        &mut surfaces,
        &trace,
        tau_in,
        &mut conformity,
        &mut edge_trace_cells,
        &mut identity_table,
    );
    eprintln!(
        "D3 realization: accepted_unverified={} accepted_outside_trim={} rejected={} max_residual={:.6e}",
        identity_table.realizations.unverified_accepted(),
        identity_table.realizations.outside_trim(),
        identity_table.realizations.rejected(),
        identity_table.realizations.max_residual(),
    );
    let replaced_faces: BTreeSet<_> = if identity_table.overlay.is_some() {
        face_arcs
            .keys()
            .filter(|key| !crossed_set.contains(key))
            .copied()
            .collect()
    } else {
        BTreeSet::new()
    };
    // A support split is a construction obligation even on a face with no
    // transverse intersection. Build that face rather than silently retaining
    // its unsplit whole-face cell from R2.
    crossed.extend(replaced_faces.iter().copied());
    crossed.sort_unstable();
    report.faces = crossed.len();
    for &(leaf, face) in &replaced_faces {
        match face_surface(&leaves[leaf], FaceRef::new(leaf, face)) {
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
    let mut curve_faces: BTreeSet<(usize, u32)> = face_arcs.keys().copied().collect();
    let bad_faces = trace.bad_faces.clone();
    for (key, list) in &trace.per_face_residuals {
        for residual in list {
            let kind = match residual.kind {
                super::float_trace::TraceResidualKind::UnmatchedExit => {
                    FloatResidualKind::UnmatchedExit
                }
                super::float_trace::TraceResidualKind::Singular => FloatResidualKind::Singular,
                super::float_trace::TraceResidualKind::OffIntersection => {
                    FloatResidualKind::OffIntersection
                }
                super::float_trace::TraceResidualKind::Degenerate => FloatResidualKind::Degenerate,
                super::float_trace::TraceResidualKind::EdgeSideGap => {
                    FloatResidualKind::EdgeSideGap
                }
            };
            residuals.entry(*key).or_default().push(FloatResidual::new(
                kind,
                None,
                residual.distance,
                residual.detail.clone(),
            ));
        }
    }

    // Keep certified arcs where the certified path carries them. They are used
    // for a face the trace did not reach, and every endpoint is checked
    // against the edgeâ€“face seeds (a disagreement is a finding, not a repair).
    super::witness::stage_time("R3.cover.arcs_to_faces", arcs_started, "");
    let fallback_started = std::time::Instant::now();
    let mut raw_arcs: BTreeMap<(usize, u32), Vec<RawArc>> = BTreeMap::new();
    let mut next_run = 0usize;
    let mut pair_records = Vec::new();
    let mut fallback_ids = {
        // One identity table per evaluation (theory doc Â§4): the fallback
        // names seeds exactly as trace_face_arcs does (same rules, same
        // leaves, so the planar corner gate holds here too). A second table
        // without the leaves merged planar seeds the cover kept apart, and a
        // fallback end then named one point with another class's id.
        let (seed_ids, seed_models) = if crate::boolean::diag::on("LOOK_FALLBACK_OWN_IDS") {
            let (ids, models, _, _) =
                seed_identities(&trace.seeds, tau_in, &mut SeedConformity::default());
            (ids, models)
        } else {
            (identity_table.ids.clone(), identity_table.models.clone())
        };
        FallbackIds {
            seed_ids,
            seed_models,
            ..FallbackIds::default()
        }
    };
    // The face pairs the trace produced an arc for. The fallback is decided
    // per pair: a face that has traced arcs from other pairs still needs the
    // certified arc of a pair the trace missed (ladder/11: skin face 1024 had
    // traced arcs, so the 0.05 mm curve of leaf 12 face 85 was kept on face
    // 956 only and split the shared edge 1024-1025 on one side).
    let traced_pairs: BTreeSet<((usize, u32), (usize, u32))> = trace
        .arcs
        .iter()
        .map(|arc| (arc.pair.0.min(arc.pair.1), arc.pair.0.max(arc.pair.1)))
        .collect();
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
        let certified = matches!(pair.outcome(), PairOutcome::Certified(_));
        if !certified && !matches!(pair.outcome(), PairOutcome::Unresolved(_)) {
            continue;
        }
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
        let pair_traced =
            traced_pairs.contains(&(left_key.min(right_key), left_key.max(right_key)));
        let needs_left =
            left_crossed && !face_arcs.contains_key(&left_key) && !bad_faces.contains(&left_key);
        let needs_right =
            right_crossed && !face_arcs.contains_key(&right_key) && !bad_faces.contains(&right_key);
        // A face that has traced arcs from other pairs does not take this
        // pair's certified arc outright, but stashes it: it is kept only when
        // it completes an edge crossing a kept fallback arc already uses.
        fallback_ids.stash = [
            left_crossed && !needs_left && !pair_traced && !bad_faces.contains(&left_key),
            right_crossed && !needs_right && !pair_traced && !bad_faces.contains(&right_key),
        ];
        if has_graph && (needs_left || needs_right || fallback_ids.stash.iter().any(|&s| s)) {
            if let Some(chain) = chain {
                append_certified_fallback(
                    chain,
                    [left_key, right_key],
                    [needs_left, needs_right],
                    &crossed_set,
                    &mut next_run,
                    &mut raw_arcs,
                    leaves,
                    &surfaces,
                    &mut residuals,
                    &trace.seeds,
                    (left, right),
                    &mut record,
                    &mut report,
                    tau_in,
                    &mut fallback_ids,
                );
            }
        }

        pair_records.push(record);
    }
    {
        let mut kept_edges: BTreeSet<(usize, u32, u64)> = BTreeSet::new();
        for (key, arcs) in &raw_arcs {
            for arc in arcs {
                for id in [arc.ids.first(), arc.ids.last()].into_iter().flatten() {
                    if is_fallback_edge_id(*id) {
                        kept_edges.insert((key.0, key.1, *id));
                    }
                }
            }
        }
        for (key, arc) in std::mem::take(&mut fallback_ids.pending) {
            let completes = [arc.ids.first(), arc.ids.last()]
                .into_iter()
                .flatten()
                .filter(|id| is_fallback_edge_id(**id))
                .any(|id| {
                    kept_edges
                        .iter()
                        .any(|&(leaf, face, kept)| leaf == key.0 && face != key.1 && kept == *id)
                });
            if completes {
                super::witness::event("cover", "fallback_pulled_for_edge"); // @witness(cover.fallback_pulled_for_edge)
                raw_arcs.entry(key).or_default().push(arc);
            }
        }
    }
    for (key, raw) in raw_arcs {
        for arc in raw {
            if arc.points.len() < 2 {
                continue;
            }
            report.certified_arcs_checked += 1;
            let agrees = surfaces.get(&key).is_some_and(|surface| {
                let ends = [arc.points.first().copied(), arc.points.last().copied()];
                ends.into_iter().flatten().all(|uv| {
                    surface_point(surface, uv).is_some_and(|point| {
                        trace
                            .seeds
                            .iter()
                            .filter(|seed| seed.uv_on(key).is_some())
                            .any(|seed| {
                                let other =
                                    Point3::new(seed.model[0], seed.model[1], seed.model[2]);
                                ((point.x - other.x).powi(2)
                                    + (point.y - other.y).powi(2)
                                    + (point.z - other.z).powi(2))
                                .sqrt()
                                    <= tau_in
                            })
                    })
                })
            });
            if agrees {
                report.certified_agreements += 1;
            }
            curve_faces.insert(key);
            let partner = if arc.pair.0.leaf() == key.0 {
                arc.pair.1.leaf()
            } else {
                arc.pair.0.leaf()
            };
            face_arcs.entry(key).or_default().push(FaceArc {
                points: arc.points,
                ids: arc.ids,
                canonical: arc.canonical,
                partner: Some(partner),
                origin: None,
                also: Vec::new(),
            });
        }
    }

    super::witness::stage_time("R3.cover.fallback", fallback_started, "");
    let faces_started = std::time::Instant::now();
    let (mut assemble_ns, mut lift_ns) = (0u128, 0u128);
    // (faces, assemble ns, arcs) for [spike-only, interior-arc] faces.
    let mut face_categories = [(0usize, 0u128, 0usize); 2];
    let (mut trim_ns, mut pre_ns, mut post_ns) = (0u128, 0u128, 0u128);
    let mut part_ns = [0u128; 5];
    // The authored vertex identity by exact coordinate depends only on the
    // leaf: built once per leaf up front so per-face arrangements run in
    // parallel without sharing mutable state.
    let mut authored_by_leaf: std::collections::HashMap<
        usize,
        BTreeMap<[u64; 3], (u64, [f64; 3])>,
    > = std::collections::HashMap::new();
    for &(leaf, _) in &crossed {
        if let Some(leaf_solid) = leaves.get(leaf) {
            authored_by_leaf
                .entry(leaf)
                .or_insert_with(|| authored_vertex_map(leaf_solid, leaf, &identity_table));
        }
    }
    struct FaceWork {
        leaf: usize,
        face: u32,
        face_residuals: Vec<FloatResidual>,
        border_only: bool,
        polylines: Vec<FaceArc>,
        evidence: bool,
        base_run: usize,
    }
    let mut work: Vec<FaceWork> = Vec::with_capacity(crossed.len());
    for &(leaf, face) in &crossed {
        let key = (leaf, face);
        let face_residuals = residuals.remove(&key).unwrap_or_default();
        let border_only =
            face_arcs.get(&key).is_some_and(Vec::is_empty) && !bad_faces.contains(&key);
        let polylines = face_arcs.remove(&key).unwrap_or_default();
        let evidence = curve_faces.contains(&key);
        let base_run = next_run;
        next_run = next_run.saturating_add(polylines.len());
        work.push(FaceWork {
            leaf,
            face,
            face_residuals,
            border_only,
            polylines,
            evidence,
            base_run,
        });
    }
    struct FaceWorkResult {
        outcome: FloatFaceOutcome,
        conformity: SeedConformity,
        faces_failed: usize,
        faces_restored: usize,
        faces_excluded: usize,
        faces_covered: usize,
        faces_split: usize,
        arrangements_built: usize,
        arrangement_failures: usize,
        dcel_faces: usize,
        faces_multi_leaf: usize,
        leaves_count: usize,
        certified_leaves: usize,
        float_leaves: usize,
        pre_ns: u128,
        trim_ns: u128,
        assemble_ns: u128,
        post_ns: u128,
        lift_ns: u128,
        part_ns: [u128; 5],
        category: Option<(usize, u128, usize)>,
        slowest: (u128, usize, u32, usize),
    }
    let per_face = super::contact::par_map(&work, |item| {
        super::witness::capture(|| {
            let face_started = std::time::Instant::now();
            let leaf = item.leaf;
            let face = item.face;
            let key = (leaf, face);
            let mut face_residuals = item.face_residuals.clone();
            let evidence = item.evidence;
            let mut out_res = FaceWorkResult {
                outcome: FloatFaceOutcome {
                    leaf,
                    face,
                    leaves: Vec::new(),
                    failure: None,
                    residuals: Vec::new(),
                    curve_evidence: evidence,
                },
                conformity: SeedConformity::default(),
                faces_failed: 0,
                faces_restored: 0,
                faces_excluded: 0,
                faces_covered: 0,
                faces_split: 0,
                arrangements_built: 0,
                arrangement_failures: 0,
                dcel_faces: 0,
                faces_multi_leaf: 0,
                leaves_count: 0,
                certified_leaves: 0,
                float_leaves: 0,
                pre_ns: 0,
                trim_ns: 0,
                assemble_ns: 0,
                post_ns: 0,
                lift_ns: 0,
                part_ns: [0u128; 5],
                category: None,
                slowest: (0, 0, 0, 0),
            };
            if item.border_only {
                out_res.faces_failed += 1;
                out_res.faces_restored += 1;
                super::witness::event("cover", "border_arcs_face_restored"); // @witness(cover.border_arcs_face_restored)
                face_residuals.push(FloatResidual::new(
                    FloatResidualKind::NoArcs,
                    None,
                    None,
                    NO_INTERIOR_SPLIT,
                ));
                let failure = failure_witness(leaf, face, &face_residuals);
                out_res.outcome.failure = Some(failure);
                out_res.outcome.residuals = face_residuals;
                return out_res;
            }
            if item.polylines.is_empty() {
                out_res.faces_failed += 1;
                if evidence || bad_faces.contains(&key) {
                    out_res.faces_excluded += 1;
                    if face_residuals.is_empty() {
                        face_residuals.push(FloatResidual::new(
                            FloatResidualKind::NoArcs,
                            None,
                            None,
                            "the trace produced no usable arc",
                        ));
                    }
                } else {
                    out_res.faces_restored += 1;
                    if face_residuals.is_empty() {
                        face_residuals.push(FloatResidual::new(
                            FloatResidualKind::NoArcs,
                            None,
                            None,
                            "no float curve reached the face",
                        ));
                    }
                }
                let failure = failure_witness(leaf, face, &face_residuals);
                out_res.outcome.failure = Some(failure);
                out_res.outcome.residuals = face_residuals;
                return out_res;
            }
            let Some(leaf_solid) = leaves.get(leaf) else {
                out_res.faces_failed += 1;
                out_res.faces_excluded += 1;
                let failure = failure_witness(leaf, face, &face_residuals);
                out_res.outcome.failure = Some(failure);
                out_res.outcome.residuals = face_residuals;
                return out_res;
            };
            if bad_faces.contains(&key) {
                out_res.faces_failed += 1;
                out_res.faces_excluded += 1;
                if face_residuals.is_empty() {
                    face_residuals.push(FloatResidual::new(
                        FloatResidualKind::UnmatchedExit,
                        None,
                        None,
                        "a traced arc on this face left without a matching seed",
                    ));
                }
                let failure = failure_witness(leaf, face, &face_residuals);
                out_res.outcome.failure = Some(failure);
                out_res.outcome.residuals = face_residuals;
                return out_res;
            }
            let mut also_by_pair: BTreeMap<(u64, u64), u128> = BTreeMap::new();
            for polyline in &item.polylines {
                for &(pair, leaf_also) in &polyline.also {
                    if leaf_also < 128 {
                        *also_by_pair.entry(pair).or_default() |= 1u128 << leaf_also;
                    }
                }
            }
            let mut arcs = Vec::new();
            let mut arc_partners: Vec<Option<usize>> = Vec::new();
            let mut arc_keys: Vec<Vec<u64>> = Vec::new();
            let mut arc_records: Vec<Option<(Vec<u64>, Vec<[f64; 3]>)>> = Vec::new();
            let mut partners_by_id: BTreeMap<u64, usize> = BTreeMap::new();
            let mut distinct_partner: Option<usize> = None;
            let mut partner_ambiguous = false;
            let mut local_run = item.base_run;
            for polyline in &item.polylines {
                let face_arc = dedup_face_arc(polyline.clone());
                if face_arc.points.len() < 2 {
                    continue;
                }
                let ids = if face_arc.ids.len() == face_arc.points.len() {
                    face_arc.ids.clone()
                } else {
                    Vec::new()
                };
                arc_partners.push(face_arc.partner);
                if let Some(partner) = face_arc.partner {
                    match distinct_partner {
                        None => distinct_partner = Some(partner),
                        Some(existing) if existing != partner => partner_ambiguous = true,
                        Some(_) => {}
                    }
                    for id in &ids {
                        match partners_by_id.get(id) {
                            Some(&existing) if existing != partner && existing != usize::MAX => {
                                super::witness::event("cover", "partner_by_id_ambiguous"); // @witness(cover.partner_by_id_ambiguous)
                                partners_by_id.insert(*id, usize::MAX);
                            }
                            Some(_) => {}
                            None => {
                                partners_by_id.insert(*id, partner);
                            }
                        }
                    }
                }
                let record = if face_arc.ids.len() == face_arc.points.len()
                    && face_arc.canonical.len() == face_arc.points.len()
                {
                    Some((face_arc.ids, face_arc.canonical))
                } else {
                    None
                };
                arcs.push(ArcDraft {
                    run: local_run,
                    preimages: Vec::new(),
                    vertices: face_arc.points,
                    tube_radius: POINT_TOL,
                });
                arc_keys.push(ids);
                arc_records.push(record);
                local_run = local_run.saturating_add(1);
            }
            let face_partner = if partner_ambiguous {
                None
            } else {
                distinct_partner
            };
            if arcs.is_empty() {
                out_res.faces_failed += 1;
                out_res.faces_restored += 1;
                super::witness::event("cover", "point_arcs_face_restored"); // @witness(cover.point_arcs_face_restored)
                face_residuals.push(FloatResidual::new(
                    FloatResidualKind::NoArcs,
                    None,
                    None,
                    NO_INTERIOR_SPLIT,
                ));
                let failure = failure_witness(leaf, face, &face_residuals);
                out_res.outcome.failure = Some(failure);
                out_res.outcome.residuals = face_residuals;
                return out_res;
            }
            out_res.pre_ns = face_started.elapsed().as_nanos();
            let trim_started = std::time::Instant::now();
            let boundary: Vec<[f64; 2]> = face_trim(leaf_solid, FaceRef::new(leaf, face))
                .map(|trim| trim.polygon)
                .unwrap_or_default();
            let ring = crate::face_arrangement::boundary_ring([[0.0, 0.0], [1.0, 1.0]], &boundary);
            let ring_index = crate::face_arrangement::RingIndex::new(&ring);
            out_res.trim_ns = trim_started.elapsed().as_nanos();
            let arc_count = arcs.len();
            let spike_only = arc_keys.iter().all(|ids| {
                ids.len() == 2
                    && ids
                        .iter()
                        .any(|id| super::identity_census::id_kind(*id) == 2)
            });
            let assemble_started = std::time::Instant::now();
            let assembled = assemble_float_owned_in(
                [[0.0, 0.0], [1.0, 1.0]],
                &boundary,
                arcs,
                arc_keys,
                arc_partners,
            );
            let spent = assemble_started.elapsed().as_nanos();
            out_res.assemble_ns = spent;
            out_res.category = Some((usize::from(!spike_only), spent, arc_count));
            out_res.slowest = (spent, leaf, face, arc_count);
            match assembled {
                Ok(certificate) => {
                    out_res.arrangements_built += 1;
                    let bounded = certificate
                        .dcel
                        .faces
                        .iter()
                        .filter(|dcel_face| dcel_face.bounded)
                        .count();
                    out_res.dcel_faces += bounded;
                    if bounded > 1 {
                        out_res.faces_multi_leaf += 1;
                    }
                    let empty_authored = BTreeMap::new();
                    let authored = authored_by_leaf.get(&leaf).unwrap_or(&empty_authored);
                    let reference = FaceRef::new(leaf, face);
                    let canonical = canonical_vertices(
                        leaf_solid,
                        reference,
                        &certificate,
                        &arc_records,
                        authored,
                    );
                    if super::dlog::on() {
                        let ends = |arc: usize| {
                            arc_records
                                .get(arc)
                                .and_then(|r| r.as_ref())
                                .map(|(ids, _)| {
                                    (
                                        ids.first().copied().unwrap_or(0),
                                        ids.last().copied().unwrap_or(0),
                                    )
                                })
                        };
                        for (index, uv) in certificate.dcel.vertices.iter().enumerate() {
                            if canonical.contains_key(&index) {
                                continue;
                            }
                            let incident: Vec<String> = certificate
                                .dcel
                                .edges
                                .iter()
                                .filter(|e| e.from == index || e.to == index)
                                .map(|e| match e.arc {
                                    Some(arc) => match ends(arc) {
                                        Some((a, b)) => format!(
                                            "arc {arc} seg {} ({} .. {})",
                                            e.segment,
                                            super::provenance::name(a),
                                            super::provenance::name(b)
                                        ),
                                        None => {
                                            format!("arc {arc} seg {} (no record)", e.segment)
                                        }
                                    },
                                    None if e.segment == crate::face_arrangement::CUT_SEGMENT => {
                                        "hole cut".to_string()
                                    }
                                    None => format!("boundary seg {}", e.segment),
                                })
                                .collect();
                            let mut record = super::dlog::record("arrangement", "unnamed_vertex")
                                .outcome("no_record")
                                .face((leaf, face))
                                .text(|| {
                                    format!(
                                        "dcel v{index} uv {uv:?}; edges: {}",
                                        incident.join("; ")
                                    )
                                });
                            if let Some(point) = face_local_patch(leaf_solid, reference)
                                .ok()
                                .and_then(|patch| patch.eval(uv[0], uv[1]).ok())
                            {
                                record = record.point(point);
                            }
                            record.emit();
                        }
                    }
                    let mut mark = std::time::Instant::now();
                    let patch = face_local_patch(leaf_solid, reference).ok();
                    out_res.part_ns[0] = mark.elapsed().as_nanos();
                    mark = std::time::Instant::now();
                    let bits_to_vertex = patch
                        .as_ref()
                        .map(|patch| {
                            let mut map: BTreeMap<[u64; 3], usize> = BTreeMap::new();
                            for (index, uv) in certificate.dcel.vertices.iter().enumerate() {
                                if let Ok(point) = patch.eval(uv[0], uv[1]) {
                                    map.entry(bits3(point)).or_insert(index);
                                }
                            }
                            map
                        })
                        .unwrap_or_default();
                    out_res.part_ns[1] = mark.elapsed().as_nanos();
                    mark = std::time::Instant::now();
                    let on_boundary: Vec<bool> = certificate
                        .dcel
                        .vertices
                        .iter()
                        .map(|uv| ring_index.on_boundary(*uv, POINT_TOL))
                        .collect();
                    out_res.part_ns[2] = mark.elapsed().as_nanos();
                    mark = std::time::Instant::now();
                    let face_seeds: BTreeMap<Vec<usize>, [f64; 3]> = patch
                        .as_ref()
                        .map(|patch| {
                            let mut map: BTreeMap<Vec<usize>, [f64; 3]> = BTreeMap::new();
                            for dcel_face in &certificate.dcel.faces {
                                if !dcel_face.bounded || dcel_face.cycle.len() < 3 {
                                    continue;
                                }
                                let mut key = dcel_face.cycle.clone();
                                key.extend(dcel_face.holes.iter().flatten().copied());
                                key.sort_unstable();
                                key.dedup();
                                if let Ok(seed) = patch.eval(dcel_face.seed[0], dcel_face.seed[1]) {
                                    map.entry(key).or_insert(seed);
                                }
                            }
                            map
                        })
                        .unwrap_or_default();
                    out_res.part_ns[3] = mark.elapsed().as_nanos();
                    let authored_directed: BTreeSet<(u64, u64)> = leaf_solid
                        .boundary()
                        .faces()
                        .get(face as usize)
                        .map(|face| {
                            let loop_ = face.loop_();
                            let count = loop_.len();
                            (0..count)
                                .filter_map(|step| {
                                    let from = *loop_.get(step)?;
                                    let to = *loop_.get((step + 1) % count)?;
                                    Some((from as u64, to as u64))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    out_res.part_ns[4] = mark.elapsed().as_nanos();
                    out_res.post_ns = assemble_started.elapsed().as_nanos() - spent;
                    let lift_started = std::time::Instant::now();
                    let raw_cells =
                        lift_float_leaves(&certificate, leaf_solid, reference, &[], &[]);
                    out_res.lift_ns = lift_started.elapsed().as_nanos();
                    let by_authored_edge = raw_cells.iter().any(|cell| {
                        let ids: Vec<u64> = cell
                            .vertices()
                            .iter()
                            .enumerate()
                            .map(|(position, coordinate)| {
                                let on_boundary_here = bits_to_vertex // @allow(R2-semantic-default): a missing DCEL vertex is not on the boundary, the conservative answer
                                    .get(&bits3(*coordinate))
                                    .and_then(|vertex| on_boundary.get(*vertex).copied())
                                    .unwrap_or(false);
                                canonical_cell_identity(
                                    *coordinate,
                                    position,
                                    authored,
                                    &bits_to_vertex,
                                    &canonical,
                                    leaf,
                                    face,
                                    on_boundary_here,
                                )
                                .0
                            })
                            .collect();
                        cell.loops().iter().any(|loop_| {
                            let count = loop_.len();
                            (0..count).any(|step| {
                                let (Some(&from), Some(&to)) =
                                    (loop_.get(step), loop_.get((step + 1) % count))
                                else {
                                    return false;
                                };
                                let (Some(&ia), Some(&ib)) = (ids.get(from), ids.get(to)) else {
                                    return false;
                                };
                                authored_directed.contains(&(ib, ia))
                            })
                        })
                    });
                    let by_loop = authored_loop_uv(leaf_solid, reference)
                        .map(|loop_uv| crate::face_arrangement::ring_signed_area(&loop_uv) < 0.0);
                    super::witness::event_if(
                        "cover",
                        "orientation_rule_disagrees",
                        by_loop.is_some_and(|reverse| reverse != by_authored_edge),
                    ); // @witness(cover.orientation_rule_disagrees)
                    let reverse_orientation = by_loop.unwrap_or(by_authored_edge);
                    if super::diag::face("LOOK_FACE_CELLS", leaf, face) {
                        for (index, cell) in raw_cells.iter().enumerate() {
                            eprintln!(
                                "RAWCELL {leaf}:{face} #{index} ids={:x?} loops={:?}",
                                cell.ids(),
                                cell.loops()
                            );
                        }
                    }
                    let cells = raw_cells
                        .iter()
                        .filter_map(|cell| {
                            let seed = cell_vertex_key(cell, &bits_to_vertex)
                                .and_then(|key| face_seeds.get(&key).copied());
                            remap_float_cell(
                                cell,
                                authored,
                                &bits_to_vertex,
                                &canonical,
                                &partners_by_id,
                                face_partner,
                                &on_boundary,
                                reverse_orientation,
                                leaf,
                                face,
                                &mut out_res.conformity,
                                edge_trace_cells.get(&(leaf, face)),
                                &also_by_pair,
                                identity_table.shared_edges.get(&(leaf, face)),
                            )
                            .map(|cell| cell.with_seed(seed))
                        })
                        .collect::<Vec<_>>();
                    if super::diag::face("LOOK_FACE_CELLS", leaf, face) {
                        for (index, cell) in cells.iter().enumerate() {
                            eprintln!(
                                "CELL {leaf}:{face} #{index} ids={:x?} loops={:?}",
                                cell.ids(),
                                cell.loops()
                            );
                        }
                    }
                    if cells.is_empty() {
                        out_res.faces_failed += 1;
                        out_res.faces_excluded += 1;
                        face_residuals.push(FloatResidual::new(
                            FloatResidualKind::NoFaces,
                            None,
                            None,
                            "the traced arrangement produced no liftable bounded face",
                        ));
                        let failure = failure_witness(leaf, face, &face_residuals);
                        out_res.outcome.failure = Some(failure);
                        out_res.outcome.residuals = face_residuals;
                    } else {
                        out_res.faces_covered += 1;
                        out_res.faces_split += 1;
                        for cell in &cells {
                            out_res.leaves_count += 1;
                            if matches!(cell.grade(), P2Grade::Certified) {
                                out_res.certified_leaves += 1;
                            } else {
                                out_res.float_leaves += 1;
                            }
                        }
                        out_res.outcome.leaves = cells;
                        out_res.outcome.residuals = face_residuals;
                    }
                }
                Err(refusal) => {
                    out_res.arrangement_failures += 1;
                    face_residuals.push(FloatResidual::new(
                        FloatResidualKind::Arrangement,
                        None,
                        None,
                        format!("the float DCEL refused: {}", refusal_code(&refusal)),
                    ));
                    out_res.faces_failed += 1;
                    out_res.faces_excluded += 1;
                    let failure = failure_witness(leaf, face, &face_residuals);
                    out_res.outcome.failure = Some(failure);
                    out_res.outcome.residuals = face_residuals;
                }
            }
            out_res
        })
    });
    let mut slowest: (u128, usize, u32, usize) = (0, 0, 0, 0);
    let mut faces = Vec::with_capacity(crossed.len());
    for (res, captured) in per_face {
        super::witness::replay(&captured);
        conformity.merge(&res.conformity);
        report.faces_failed += res.faces_failed;
        report.faces_restored += res.faces_restored;
        report.faces_excluded += res.faces_excluded;
        report.faces_covered += res.faces_covered;
        report.faces_split += res.faces_split;
        report.arrangements_built += res.arrangements_built;
        report.arrangement_failures += res.arrangement_failures;
        report.dcel_faces += res.dcel_faces;
        report.faces_multi_leaf += res.faces_multi_leaf;
        report.leaves += res.leaves_count;
        report.certified_leaves += res.certified_leaves;
        report.float_leaves += res.float_leaves;
        pre_ns += res.pre_ns;
        trim_ns += res.trim_ns;
        assemble_ns += res.assemble_ns;
        post_ns += res.post_ns;
        lift_ns += res.lift_ns;
        for i in 0..5 {
            part_ns[i] += res.part_ns[i];
        }
        if let Some((cat, spent, arc_count)) = res.category {
            face_categories[cat].0 += 1;
            face_categories[cat].1 += spent;
            face_categories[cat].2 += arc_count;
        }
        if res.slowest.0 > slowest.0 {
            slowest = res.slowest;
        }
        faces.push(res.outcome);
    }

    if super::diag::on("LOOK_TABLE_TIMING") {
        eprintln!(
            "ARRCAT spike_only_faces={} spike_only_ms={:.1} spike_only_arcs={} interior_faces={} interior_ms={:.1} interior_arcs={}",
            face_categories[0].0,
            face_categories[0].1 as f64 * 1e-6,
            face_categories[0].2,
            face_categories[1].0,
            face_categories[1].1 as f64 * 1e-6,
            face_categories[1].2
        );
    }
    if super::diag::on("LOOK_TABLE_TIMING") {
        let take = |index: usize| {
            crate::face_arrangement::DCEL_SPLIT_NS[index]
                .swap(0, std::sync::atomic::Ordering::Relaxed)
        };
        let ms = |index: usize| take(index) as f64 * 1e-6;
        eprintln!(
            "DCELSPLIT ring_ms={:.1} ring_ends_ms={:.1} pairs_ms={:.1} intersect_ms={:.1} merge_ms={:.1} pairs={} compared={}",
            ms(0),
            ms(1),
            ms(2),
            ms(3),
            ms(4),
            take(5),
            take(6)
        );
    }
    super::witness::stage_time(
        "R3.cover.face_arrangements",
        faces_started,
        &format!(
            "faces={} steps(crossings,dcel,signatures)={:?} dcel(splits,points,edges,faces,holes)={:?} parts(patch,bits,on_boundary,seeds,authored)={:?} pre_s={:.3} trim_s={:.3} post_assemble_s={:.3} assemble_s={:.3} lift_s={:.3} slowest=({:.3}s leaf {} face {} arcs {})",
            faces.len(),
            crate::face_arrangement::ASSEMBLE_STEP_NS
                .iter()
                .take(3)
                .map(|ns| (ns.swap(0, std::sync::atomic::Ordering::Relaxed) as f64 * 1e-6).round() / 1e3)
                .collect::<Vec<_>>(),
            crate::face_arrangement::DCEL_STEP_NS
                .iter()
                .map(|ns| (ns.swap(0, std::sync::atomic::Ordering::Relaxed) as f64 * 1e-6).round() / 1e3)
                .collect::<Vec<_>>(),
            part_ns.iter().map(|ns| (*ns as f64 * 1e-6).round() / 1e3).collect::<Vec<_>>(),
            pre_ns as f64 * 1e-9,
            trim_ns as f64 * 1e-9,
            post_ns as f64 * 1e-9,
            assemble_ns as f64 * 1e-9,
            lift_ns as f64 * 1e-9,
            slowest.0 as f64 * 1e-9,
            slowest.1,
            slowest.2,
            slowest.3
        ),
    );
    let mut areas: Vec<f64> = faces
        .iter()
        .flat_map(|face| face.leaves.iter())
        .map(|cell| cell.measure())
        .filter(|area| area.is_finite())
        .collect();
    areas.sort_by(|left, right| left.total_cmp(right));
    if let Some(first) = areas.first() {
        report.leaf_min_area = *first;
        report.leaf_max_area = *areas.last().unwrap_or(first);
        let middle = areas.len() / 2;
        report.leaf_median_area = if areas.len() % 2 == 0 && middle > 0 {
            0.5 * (areas[middle - 1] + areas[middle])
        } else {
            areas[middle]
        };
        report.leaves_below_tau_in_squared =
            areas.iter().filter(|area| **area < tau_in * tau_in).count();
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
    eprintln!(
        "G-3C cover: corners={} corner_eta_max={:.6e} snapped={} duv_max={:.6e} non_axis={} \
         snap_refused={} slits_dropped={} rebuild_rejected={} dup_vertex_ids={}",
        conformity.corners,
        conformity.corner_eta_max,
        conformity.snapped,
        conformity.duv_max,
        conformity.non_axis,
        conformity.snap_refused,
        conformity.slits_dropped,
        conformity.rebuild_rejected,
        dcel_dup_id_total(),
    );
    eprintln!("{}", super::witness::g_line(&super::witness::snapshot()));
    eprintln!(
        "EC1 residual: checked={} unverified={} unverified_endpoints={} differing={} owned_better={} arc_better={} equal={}",
        conformity.residual_checked,
        conformity.residual_unverified,
        conformity.unverified_endpoints,
        conformity.residual_differing,
        conformity.residual_owned_better,
        conformity.residual_arc_better,
        conformity.residual_equal,
    );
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
        replaced_faces,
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
    let mut regular: Vec<RegularLeaf> = base
        .regular()
        .iter()
        .filter(|cell| !float.replaced_faces.contains(&(cell.leaf(), cell.face())))
        .cloned()
        .collect();
    for face in &float.faces {
        regular.extend(face.leaves.iter().cloned());
    }
    let mut excluded = Vec::new();
    for face in &float.faces {
        if float.replaced_faces.contains(&(face.leaf, face.face)) && face.leaves.is_empty() {
            if let Some(failure) = &face.failure {
                excluded.push(super::nary::ExcludedLeaf::new(
                    face.leaf,
                    face.face,
                    failure.clone(),
                ));
            }
        }
    }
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
    if crate::boolean::diag::on("LOOK_EXCLUDED_TRACE") {
        for cell in &excluded {
            eprintln!(
                "EXCLUDED leaf={} face={} detail={}",
                cell.leaf(),
                cell.face(),
                cell.witness().detail()
            );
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

// ---------------------------------------------------------------------------
// GM-3: the read-only slit-chain census (measurement only).
//
// `remap_float_cell` drops every immediate out-and-back `X -> Y -> X` on a
// lifted float cell. This census reruns the same trace/arrangement/canonical
// identity chain without dropping anything, records every retraced segment,
// and groups the segments into maximal connected chains per face. It touches
// no production value.
// ---------------------------------------------------------------------------

/// One vertex of a retraced slit chain.
#[derive(Clone, Debug, PartialEq)]
pub struct SlitVertex {
    /// The canonical cross-operand identity.
    pub id: u64,
    /// The face parameter.
    pub uv: [f64; 2],
    /// The canonical model point.
    pub model: [f64; 3],
}

/// One maximal out-and-back chain found on a face before the slit drop.
#[derive(Clone, Debug, PartialEq)]
pub struct SlitChainObservation {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning authored face.
    pub face: u32,
    /// The partner leaf the retraced arcs were traced against.
    pub partner_leaf: usize,
    /// The partner face.
    pub partner_face: u32,
    /// The number of retraced segments in the chain.
    pub segments: usize,
    /// The ordered chain vertices (both ends are the far ends).
    pub vertices: Vec<SlitVertex>,
    /// Whether a second arc record on this face carries the same id sequence
    /// (equal or reversed).
    pub duplicate_arc: bool,
    /// The number of non-empty arc identity records on this face.
    pub arc_records: usize,
    /// The number of record pairs that share both endpoint identities.
    pub records_with_shared_ends: usize,
    /// The seed identity of each endpoint, when the endpoint is a boundary seed.
    pub endpoint_seeds: Vec<Option<(usize, usize, usize, usize, u32, usize)>>,
}

/// The stable labels of the slit possibility rows.
pub const SLIT_ROWS: [&str; 9] = ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9"];

fn same_id_sequence(left: &[u64], right: &[u64]) -> bool {
    if left.len() != right.len() || left.len() < 2 {
        return false;
    }
    left == right || left.iter().rev().copied().eq(right.iter().copied())
}

/// Runs the float trace and face arrangement without the slit drop and returns
/// every maximal out-and-back chain, grouped by face.
pub fn slit_chains(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    trace_state: &[Vec<u8>],
) -> Vec<SlitChainObservation> {
    let tau_in = Policy::default_construction().tau_in;
    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();

    let trace = super::float_trace::trace_operands(leaves, pairs, trace_state);
    let mut surfaces: BTreeMap<(usize, u32), SharedSurface> = BTreeMap::new();
    for &(leaf, face) in &crossed {
        if let Some(leaf_solid) = leaves.get(leaf) {
            // @allow(R2-if-let-drop): read-only slit census; an absent leaf is not an observation
            if let Ok(face_surface) = face_surface(leaf_solid, FaceRef::new(leaf, face)) {
                // @allow(R2-if-let-drop): read-only slit census; a non-rational surface has no arc observation
                surfaces.insert((leaf, face), face_surface.surface);
            }
        }
    }
    let mut conformity = SeedConformity::default();
    let mut identity_table =
        super::identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
    let face_arcs = trace_face_arcs(
        leaves,
        &mut surfaces,
        &trace,
        tau_in,
        &mut conformity,
        &mut EdgeTraceCells::new(),
        &mut identity_table,
    );

    // The same table trace_face_arcs used (one authority per evaluation).
    let seed_ids = identity_table.ids.clone();
    let mut seed_key_of_id: BTreeMap<u64, (usize, usize, usize, usize, u32, usize)> =
        BTreeMap::new();
    for (seed, identity) in &seed_ids {
        seed_key_of_id
            .entry(*identity)
            .or_insert_with(|| seed.key());
    }

    let mut partner_of_id: BTreeMap<u64, BTreeSet<(usize, u32)>> = BTreeMap::new();
    let mut duplicate_faces: BTreeSet<(usize, u32)> = BTreeSet::new();
    let mut record_stats: BTreeMap<(usize, u32), (usize, usize)> = BTreeMap::new();
    for (key, arcs) in &face_arcs {
        let mut records = 0usize;
        let mut shared_ends = 0usize;
        for (index, left) in arcs.iter().enumerate() {
            if !left.ids.is_empty() {
                records += 1;
            }
            for right in arcs.iter().skip(index + 1) {
                if same_id_sequence(&left.ids, &right.ids) {
                    duplicate_faces.insert(*key);
                }
                let shared = !left.ids.is_empty()
                    && !right.ids.is_empty()
                    && left.ids.first() == right.ids.first()
                    && left.ids.last() == right.ids.last();
                let reversed = !left.ids.is_empty()
                    && !right.ids.is_empty()
                    && left.ids.first() == right.ids.last()
                    && left.ids.last() == right.ids.first();
                if shared || reversed {
                    shared_ends += 1;
                }
            }
            for id in &left.ids {
                partner_of_id.entry(*id).or_default().insert(*key);
            }
        }
        record_stats.insert(*key, (records, shared_ends));
    }

    let mut chains: Vec<SlitChainObservation> = Vec::new();
    for &(leaf, face) in &crossed {
        let key = (leaf, face);
        let Some(polylines) = face_arcs.get(&key) else {
            continue;
        };
        let Some(leaf_solid) = leaves.get(leaf) else {
            continue;
        };
        let reference = FaceRef::new(leaf, face);
        let mut arcs = Vec::new();
        let mut arc_keys: Vec<Vec<u64>> = Vec::new();
        let mut arc_records: Vec<Option<(Vec<u64>, Vec<[f64; 3]>)>> = Vec::new();
        let mut run = 0usize;
        for polyline in polylines {
            let face_arc = dedup_face_arc(polyline.clone());
            if face_arc.points.len() < 2 {
                continue;
            }
            let ids = if face_arc.ids.len() == face_arc.points.len() {
                face_arc.ids.clone()
            } else {
                Vec::new()
            };
            let record = if face_arc.ids.len() == face_arc.points.len()
                && face_arc.canonical.len() == face_arc.points.len()
            {
                Some((face_arc.ids, face_arc.canonical))
            } else {
                None
            };
            arcs.push(ArcDraft {
                run,
                preimages: Vec::new(),
                vertices: face_arc.points,
                tube_radius: POINT_TOL,
            });
            arc_keys.push(ids);
            arc_records.push(record);
            run = run.saturating_add(1);
        }
        if arcs.is_empty() {
            continue;
        }
        let Ok(certificate) = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], arcs, arc_keys) else {
            continue;
        };
        let authored = authored_vertex_map(leaf_solid, leaf, &identity_table);
        let canonical =
            canonical_vertices(leaf_solid, reference, &certificate, &arc_records, &authored);
        let patch = face_local_patch(leaf_solid, reference).ok();
        let bits_to_vertex = patch
            .as_ref()
            .map(|patch| {
                let mut map: BTreeMap<[u64; 3], usize> = BTreeMap::new();
                for (index, uv) in certificate.dcel.vertices.iter().enumerate() {
                    if let Ok(point) = patch.eval(uv[0], uv[1]) {
                        // @allow(R2-if-let-drop): read-only slit census; a failed surface eval is not an observation
                        map.entry(bits3(point)).or_insert(index);
                    }
                }
                map
            })
            .unwrap_or_default();

        let mut vertex_of_id: BTreeMap<u64, SlitVertex> = BTreeMap::new();
        let mut segments: BTreeSet<(u64, u64)> = BTreeSet::new();
        for dcel_face in &certificate.dcel.faces {
            if !dcel_face.bounded || dcel_face.cycle.len() < 3 {
                continue;
            }
            let count = dcel_face.cycle.len();
            let mut ids = Vec::with_capacity(count);
            let mut local = Vec::with_capacity(count);
            let mut valid = true;
            for (position, &vertex_index) in dcel_face.cycle.iter().enumerate() {
                let Some(uv) = certificate.dcel.vertices.get(vertex_index).copied() else {
                    valid = false;
                    break;
                };
                let Some(model) = patch
                    .as_ref()
                    .and_then(|patch| patch.eval(uv[0], uv[1]).ok())
                else {
                    valid = false;
                    break;
                };
                let (identity, canonical_model) = canonical_cell_identity(
                    model,
                    position,
                    &authored,
                    &bits_to_vertex,
                    &canonical,
                    leaf,
                    face,
                    uv_on_square_boundary(uv),
                );
                ids.push(identity);
                local.push(SlitVertex {
                    id: identity,
                    uv,
                    model: canonical_model,
                });
                vertex_of_id.entry(identity).or_insert(SlitVertex {
                    id: identity,
                    uv,
                    model: canonical_model,
                });
            }
            if !valid {
                continue;
            }
            let mut edges: Vec<(usize, usize)> =
                (0..count).map(|step| (step, (step + 1) % count)).collect();
            loop {
                let n = edges.len();
                if n < 2 {
                    break;
                }
                let mut hit = None;
                for index in 0..n {
                    let (Some(&(from, to)), Some(&(next_from, next_to))) =
                        (edges.get(index), edges.get((index + 1) % n))
                    else {
                        continue;
                    };
                    let backtrack = ids.get(from) == ids.get(next_to)
                        && ids.get(to) == ids.get(next_from)
                        && ids.get(from) != ids.get(to);
                    if backtrack {
                        hit = Some(index);
                        break;
                    }
                }
                let Some(index) = hit else { break };
                let next = (index + 1) % n;
                let (Some(&(from, to)), Some(&(_, _))) = (edges.get(index), edges.get(next)) else {
                    break;
                };
                if let (Some(a), Some(b)) = (ids.get(from), ids.get(to)) {
                    let key = if a < b { (*a, *b) } else { (*b, *a) };
                    segments.insert(key);
                }
                let (high, low) = if index > next {
                    (index, next)
                } else {
                    (next, index)
                };
                edges.remove(high);
                edges.remove(low);
            }
        }

        if segments.is_empty() {
            continue;
        }
        let mut adjacency: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        for &(a, b) in &segments {
            adjacency.entry(a).or_default().insert(b);
            adjacency.entry(b).or_default().insert(a);
        }
        let mut visited: BTreeSet<u64> = BTreeSet::new();
        let ids: Vec<u64> = adjacency.keys().copied().collect();
        for start in ids {
            if visited.contains(&start) {
                continue;
            }
            let mut component: Vec<u64> = Vec::new();
            let mut stack = vec![start];
            visited.insert(start);
            while let Some(node) = stack.pop() {
                component.push(node);
                if let Some(neighbors) = adjacency.get(&node) {
                    for &neighbor in neighbors {
                        if visited.insert(neighbor) {
                            stack.push(neighbor);
                        }
                    }
                }
            }
            component.sort_unstable();
            let endpoints: Vec<u64> = component
                .iter()
                .copied()
                .filter(|node| adjacency.get(node).map_or(0, BTreeSet::len) == 1)
                .collect();
            let mut ordered: Vec<u64> = Vec::new();
            let mut previous: Option<u64> = None;
            let mut current = endpoints.first().copied().unwrap_or(component[0]);
            loop {
                if ordered.contains(&current) {
                    break;
                }
                ordered.push(current);
                let next = adjacency.get(&current).and_then(|neighbors| {
                    let mut candidates = neighbors
                        .iter()
                        .copied()
                        .filter(|node| Some(*node) != previous);
                    let first = candidates.next();
                    candidates.fold(first, |best, node| match best {
                        Some(current_best) if current_best <= node => Some(current_best),
                        _ => Some(node),
                    })
                });
                previous = Some(current);
                match next {
                    Some(node) => current = node,
                    None => break,
                }
                if ordered.len() > component.len() {
                    break;
                }
            }
            if ordered.len() != component.len() {
                ordered = component.clone();
            }
            let vertices: Vec<SlitVertex> = ordered
                .iter()
                .filter_map(|id| vertex_of_id.get(id).cloned())
                .collect();
            if vertices.len() < 2 {
                continue;
            }
            let mut partners: BTreeMap<(usize, u32), usize> = BTreeMap::new();
            for vertex in &vertices {
                if let Some(keys) = partner_of_id.get(&vertex.id) {
                    // @allow(R2-if-let-drop): read-only slit census; an id with no partner has no partner observation
                    for key in keys {
                        *partners.entry(*key).or_insert(0) += 1;
                    }
                }
            }
            partners.remove(&key);
            let partner = partners
                .into_iter()
                .max_by(|left, right| left.1.cmp(&right.1).then_with(|| right.0.cmp(&left.0)))
                .map(|(key, _)| key)
                .unwrap_or(key);
            let endpoint_seeds = [vertices.first(), vertices.last()]
                .into_iter()
                .flatten()
                .map(|vertex| seed_key_of_id.get(&vertex.id).copied())
                .collect();
            let component_ids: BTreeSet<u64> = component.iter().copied().collect();
            let component_segments = segments
                .iter()
                .filter(|(a, b)| component_ids.contains(a) && component_ids.contains(b))
                .count();
            let (arc_records, records_with_shared_ends) =
                record_stats.get(&key).copied().unwrap_or((0, 0));
            chains.push(SlitChainObservation {
                leaf,
                face,
                partner_leaf: partner.0,
                partner_face: partner.1,
                segments: component_segments,
                vertices,
                duplicate_arc: duplicate_faces.contains(&key),
                arc_records,
                records_with_shared_ends,
                endpoint_seeds,
            });
        }
    }
    chains.sort_by(|left, right| {
        (left.leaf, left.face, left.vertices.first().map(|v| v.id)).cmp(&(
            right.leaf,
            right.face,
            right.vertices.first().map(|v| v.id),
        ))
    });
    chains
}

/// One DCEL edge incident to a [`SlitDcelVertex`].
#[derive(Clone, Debug, PartialEq)]
pub struct SlitDcelEdge {
    /// The tail vertex index.
    pub from: usize,
    /// The head vertex index.
    pub to: usize,
    /// The owning arc, when the edge is a projected trace piece.
    pub arc: Option<usize>,
    /// The segment index inside the arc (`usize::MAX` for a boundary bridge).
    pub segment: usize,
}

/// One DCEL vertex of one crossed face, as the GM-3B whole-cut census sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct SlitDcelVertex {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning authored face.
    pub face: u32,
    /// The DCEL vertex index.
    pub index: usize,
    /// The canonical cross-operand identity.
    pub id: u64,
    /// The face parameter.
    pub uv: [f64; 2],
    /// The canonical model point.
    pub model: [f64; 3],
    /// The number of DCEL edge endpoints incident to the vertex.
    pub degree: usize,
    /// Whether an arrangement edge incident to the vertex carries a trace arc.
    pub arc_incident: bool,
    /// Whether the vertex is an endpoint of a traced arc polyline.
    pub arc_end: bool,
    /// The incident DCEL edges, in assembly order.
    pub incident: Vec<SlitDcelEdge>,
}

/// Read-only: every DCEL vertex of every crossed face, with its arrangement
/// degree. This runs the same trace/arrangement/identity chain as
/// [`slit_chains`] and drops nothing; it adds no production value.
pub fn slit_dcel_vertices(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    trace_state: &[Vec<u8>],
) -> Vec<SlitDcelVertex> {
    let tau_in = Policy::default_construction().tau_in;
    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();

    let trace = super::float_trace::trace_operands(leaves, pairs, trace_state);
    let mut surfaces: BTreeMap<(usize, u32), SharedSurface> = BTreeMap::new();
    for &(leaf, face) in &crossed {
        if let Some(leaf_solid) = leaves.get(leaf) {
            // @allow(R2-if-let-drop): read-only DCEL census; an absent leaf yields no vertices observed
            if let Ok(face_surface) = face_surface(leaf_solid, FaceRef::new(leaf, face)) {
                // @allow(R2-if-let-drop): read-only DCEL census; a non-rational face yields no vertices observed
                surfaces.insert((leaf, face), face_surface.surface);
            }
        }
    }
    let mut conformity = SeedConformity::default();
    let mut identity_table =
        super::identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
    let face_arcs = trace_face_arcs(
        leaves,
        &mut surfaces,
        &trace,
        tau_in,
        &mut conformity,
        &mut EdgeTraceCells::new(),
        &mut identity_table,
    );

    let mut out: Vec<SlitDcelVertex> = Vec::new();
    for &(leaf, face) in &crossed {
        let key = (leaf, face);
        let Some(polylines) = face_arcs.get(&key) else {
            // @allow(R2-silent-loss): read-only census; a face with no arcs has no DCEL vertices to observe
            continue;
        };
        let Some(leaf_solid) = leaves.get(leaf) else {
            // @allow(R2-silent-loss): read-only census; an absent leaf yields no vertices observed
            continue;
        };
        let reference = FaceRef::new(leaf, face);
        let mut arcs = Vec::new();
        let mut arc_keys: Vec<Vec<u64>> = Vec::new();
        let mut arc_records: Vec<Option<(Vec<u64>, Vec<[f64; 3]>)>> = Vec::new();
        let mut run = 0usize;
        for polyline in polylines {
            let face_arc = dedup_face_arc(polyline.clone());
            if face_arc.points.len() < 2 {
                continue;
            }
            let ids = if face_arc.ids.len() == face_arc.points.len() {
                face_arc.ids.clone()
            } else {
                Vec::new()
            };
            let record = if face_arc.ids.len() == face_arc.points.len()
                && face_arc.canonical.len() == face_arc.points.len()
            {
                Some((face_arc.ids, face_arc.canonical))
            } else {
                None
            };
            arcs.push(ArcDraft {
                run,
                preimages: Vec::new(),
                vertices: face_arc.points,
                tube_radius: POINT_TOL,
            });
            arc_keys.push(ids);
            arc_records.push(record);
            run = run.saturating_add(1);
        }
        if arcs.is_empty() {
            continue;
        }
        let Ok(certificate) = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], arcs, arc_keys) else {
            // @allow(R2-silent-loss): read-only census; unassemblable arcs yield no certificate and so no vertices
            continue;
        };
        let authored = authored_vertex_map(leaf_solid, leaf, &identity_table);
        let canonical =
            canonical_vertices(leaf_solid, reference, &certificate, &arc_records, &authored);
        let Ok(patch) = face_local_patch(leaf_solid, reference) else {
            // @allow(R2-silent-loss): read-only census; no local patch means no eval
            continue;
        };
        let mut bits_to_vertex: BTreeMap<[u64; 3], usize> = BTreeMap::new();
        for (index, uv) in certificate.dcel.vertices.iter().enumerate() {
            if let Ok(point) = patch.eval(uv[0], uv[1]) {
                // @allow(R2-if-let-drop): read-only census; a failed eval yields no point
                bits_to_vertex.entry(bits3(point)).or_insert(index);
            }
        }

        let mut degree = vec![0usize; certificate.dcel.vertices.len()];
        let mut arc_incident = vec![false; certificate.dcel.vertices.len()];
        let mut incident: Vec<Vec<SlitDcelEdge>> =
            vec![Vec::new(); certificate.dcel.vertices.len()];
        for edge in &certificate.dcel.edges {
            let record = SlitDcelEdge {
                from: edge.from,
                to: edge.to,
                arc: edge.arc,
                segment: edge.segment,
            };
            if let Some(slot) = degree.get_mut(edge.from) {
                *slot += 1;
            }
            if let Some(slot) = degree.get_mut(edge.to) {
                *slot += 1;
            }
            if let Some(slot) = incident.get_mut(edge.from) {
                // @allow(R2-if-let-drop): read-only census; an incident row is absent only for a vertex not introduced by an edge
                slot.push(record.clone());
            }
            if let Some(slot) = incident.get_mut(edge.to) {
                // @allow(R2-if-let-drop): read-only census; an incident row is absent only for a vertex not introduced by an edge
                slot.push(record);
            }
            if edge.arc.is_some() {
                if let Some(slot) = arc_incident.get_mut(edge.from) {
                    *slot = true;
                }
                if let Some(slot) = arc_incident.get_mut(edge.to) {
                    *slot = true;
                }
            }
        }
        let mut arc_ends: BTreeSet<usize> = BTreeSet::new();
        for arc in &certificate.arcs {
            for uv in [arc.vertices.first(), arc.vertices.last()]
                .into_iter()
                .flatten()
            {
                if let Some(vertex) = find_dcel_vertex(&certificate.dcel.vertices, *uv) {
                    // @allow(R2-if-let-drop): read-only census; a find_dcel_vertex miss is an unobserved vertex
                    arc_ends.insert(vertex);
                }
            }
        }

        for (index, uv) in certificate.dcel.vertices.iter().enumerate() {
            let Ok(point) = patch.eval(uv[0], uv[1]) else {
                // @allow(R2-silent-loss): read-only census; a failed eval yields no point
                continue;
            };
            let model = point;
            if !model.iter().all(|value| value.is_finite()) {
                continue;
            }
            let (id, canonical_model) = canonical_cell_identity(
                model,
                index,
                &authored,
                &bits_to_vertex,
                &canonical,
                leaf,
                face,
                uv_on_square_boundary(*uv),
            );
            out.push(SlitDcelVertex {
                leaf,
                face,
                index,
                id,
                uv: *uv,
                model: canonical_model,
                degree: degree.get(index).copied().unwrap_or(0),
                arc_incident: arc_incident.get(index).copied().unwrap_or(false),
                arc_end: arc_ends.contains(&index),
                incident: incident.get(index).cloned().unwrap_or_default(),
            });
        }
    }
    out.sort_by(|left, right| {
        (
            left.leaf,
            left.face,
            left.id,
            left.uv[0].to_bits(),
            left.uv[1].to_bits(),
        )
            .cmp(&(
                right.leaf,
                right.face,
                right.id,
                right.uv[0].to_bits(),
                right.uv[1].to_bits(),
            ))
    });
    out
}

// ---------------------------------------------------------------------------
// GM-4: the identity-path audit (read-only).
//
// The float cover passes one identity through four equality notions:
// incidence, model distance <= tau_in, uv distance <= POINT_TOL, and exact
// bits. These accessors rerun the same trace/arrangement/identity chain as
// `slit_dcel_vertices` and `float_cover` without changing any production
// value, and report where one notion silently replaced another.
// ---------------------------------------------------------------------------

/// One seed member of a `seed_identities` union-find group.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4SeedMember {
    /// The seed index in `trace.seeds`.
    pub seed: usize,
    /// The shared identity the group carries.
    pub identity: u64,
    /// The seed's own model point.
    pub model: [f64; 3],
    /// Distance from the seed's model point to the group root's model point.
    pub to_root: f64,
}

/// One union-find group of `seed_identities`, in model units.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4SeedGroup {
    /// The root seed index.
    pub root: usize,
    /// Every member, arranged by seed index.
    pub members: Vec<Gm4SeedMember>,
    /// The largest member-to-root distance.
    pub max_member_to_root: f64,
    /// The largest pairwise member distance.
    pub diameter: f64,
}

/// One seed identity and its canonical model point.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4SeedIdentity {
    /// The seed index in `trace.seeds`.
    pub seed: usize,
    /// The shared cross-operand identity.
    pub identity: u64,
    /// The canonical model point `seed_models`.
    pub model: [f64; 3],
    /// The union-find root seed index.
    pub root: usize,
}

/// One arc vertex whose `find_dcel_vertex` found no DCEL vertex.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4IdentityDrop {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// The arc index in the face's arc record list.
    pub arc: usize,
    /// The vertex index within that arc.
    pub vertex: usize,
    /// The arc parameter.
    pub uv: [f64; 2],
    /// The identity the arc record carried.
    pub id: u64,
}

/// One DCEL vertex that two different identities matched.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4IdentityConflict {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// The DCEL vertex index.
    pub dcel_vertex: usize,
    /// The identity `or_insert` kept.
    pub kept_id: u64,
    /// The identity the later arc carried.
    pub dropped_id: u64,
    /// The kept canonical model point.
    pub kept_model: [f64; 3],
    /// The dropped canonical model point.
    pub dropped_model: [f64; 3],
}

/// The four `canonical_cell_identity` branches, counted over cell vertices.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gm4FallbackHits {
    /// The authored bits map matched.
    pub authored: usize,
    /// The DCEL bits map plus the canonical table matched.
    pub canonical: usize,
    /// The DCEL bits map matched but the canonical table did not (`local_vertex`).
    pub local_vertex: usize,
    /// The DCEL bits map missed (`local_position`).
    pub local_position: usize,
}

/// One slot where two distant coordinates received the same local identity.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4LocalIdCollision {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// The colliding local identity.
    pub local_id: u64,
    /// The first coordinate's parameter.
    pub a_uv: [f64; 2],
    /// The second coordinate's parameter.
    pub b_uv: [f64; 2],
    /// The first model coordinate.
    pub a_model: [f64; 3],
    /// The second model coordinate.
    pub b_model: [f64; 3],
    /// The model distance between the two coordinates.
    pub distance: f64,
}

/// One face-boundary segment `remap_float_cell` relabelled as `Trace`.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4Relabel {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// The cell's undirected id pair.
    pub cell: (u64, u64),
    /// The directed tail position in the cell loop.
    pub from: usize,
    /// The directed head position in the cell loop.
    pub to: usize,
    /// The tail identity.
    pub from_id: u64,
    /// The head identity.
    pub to_id: u64,
    /// `bits_miss` when an endpoint's exact-bits lookup missed, else
    /// `off_boundary` when the endpoint is a DCEL vertex outside the domain.
    pub case: &'static str,
    /// The number of endpoints whose bits lookup missed.
    pub bits_miss_endpoints: usize,
    /// The number of endpoints that are DCEL vertices off the boundary.
    pub off_boundary_endpoints: usize,
    /// The source before the relabel.
    pub source_before: &'static str,
    /// The source after the relabel.
    pub source_after: &'static str,
}

/// One immediate backtrack `remap_float_cell` dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4SlitDrop {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// One identity of the retraced segment.
    pub id_a: u64,
    /// The other identity of the retraced segment.
    pub id_b: u64,
    /// Whether either identity came from a local fallback branch.
    pub fallback: bool,
}

/// One cell whose rebuild was rejected and replaced by the unrepaired original.
#[derive(Clone, Debug, PartialEq)]
pub struct Gm4RebuildFallback {
    /// The owning leaf.
    pub leaf: usize,
    /// The owning face.
    pub face: u32,
    /// Every identity of the rejected cell.
    pub ids: Vec<u64>,
}

/// The whole identity-path audit of one float-cover run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gm4IdentityAudit {
    /// The seed union-find groups.
    pub seed_groups: Vec<Gm4SeedGroup>,
    /// The seed identity table.
    pub seed_ids: Vec<Gm4SeedIdentity>,
    /// Arc vertices whose DCEL lookup missed.
    pub identity_drops: Vec<Gm4IdentityDrop>,
    /// DCEL vertices two identities matched.
    pub identity_conflicts: Vec<Gm4IdentityConflict>,
    /// The branch counts over cell vertices.
    pub fallback_hits: Gm4FallbackHits,
    /// The local-identity slot collisions.
    pub local_id_collisions: Vec<Gm4LocalIdCollision>,
    /// The FaceBoundary -> Trace relabels.
    pub relabels: Vec<Gm4Relabel>,
    /// The dropped immediate backtracks.
    pub slit_drops: Vec<Gm4SlitDrop>,
    /// The rejected rebuilds.
    pub rebuild_fallbacks: Vec<Gm4RebuildFallback>,
    /// The local identities the fallback branches minted.
    pub local_fallback_ids: BTreeSet<u64>,
    /// The undirected cells of every rejected rebuild, as `(leaf, lo, hi)`.
    pub rebuild_cells: BTreeSet<(usize, u64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gm4Branch {
    Authored,
    Canonical,
    LocalVertex,
    LocalPosition,
}

fn gm4_canonical_branch(
    coordinate: [f64; 3],
    position: usize,
    authored: &BTreeMap<[u64; 3], (u64, [f64; 3])>,
    bits_to_vertex: &BTreeMap<[u64; 3], usize>,
    canonical: &BTreeMap<usize, (u64, [f64; 3])>,
    leaf: usize,
    face: u32,
) -> (u64, [f64; 3], Gm4Branch) {
    let bits = bits3(coordinate);
    if let Some(&(identity, point)) = authored.get(&bits) {
        return (identity, point, Gm4Branch::Authored);
    }
    match bits_to_vertex.get(&bits).copied() {
        Some(vertex) => match canonical.get(&vertex) {
            Some((identity, canonical_coordinate)) => {
                (*identity, *canonical_coordinate, Gm4Branch::Canonical)
            }
            None => (
                local_vertex_identity(leaf, face, vertex),
                coordinate,
                Gm4Branch::LocalVertex,
            ),
        },
        None => (
            local_vertex_identity(leaf, face, 0x0f_ffff & position),
            coordinate,
            Gm4Branch::LocalPosition,
        ),
    }
}

/// Read-only: the identity-path audit of the same trace/arrangement chain
/// [`slit_dcel_vertices`] and [`float_cover`] consume. It changes no
/// production value.
pub fn gm4_identity_audit(
    leaves: &[LeafSolid],
    pairs: &[FacePairContact],
    trace_state: &[Vec<u8>],
) -> Gm4IdentityAudit {
    let tau_in = Policy::default_construction().tau_in;
    let mut audit = Gm4IdentityAudit::default();
    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();

    let trace = super::float_trace::trace_operands(leaves, pairs, trace_state);
    let mut surfaces: BTreeMap<(usize, u32), SharedSurface> = BTreeMap::new();
    for &(leaf, face) in &crossed {
        if let Some(leaf_solid) = leaves.get(leaf) {
            if let Ok(face_surface) = face_surface(leaf_solid, FaceRef::new(leaf, face)) {
                surfaces.insert((leaf, face), face_surface.surface);
            }
        }
    }
    let mut conformity = SeedConformity::default();
    let mut identity_table =
        super::identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
    let face_arcs = trace_face_arcs(
        leaves,
        &mut surfaces,
        &trace,
        tau_in,
        &mut conformity,
        &mut EdgeTraceCells::new(),
        &mut identity_table,
    );

    // The same table trace_face_arcs used (one authority per evaluation).
    let (seed_ids, seed_models, rep_of, members) = (
        identity_table.ids.clone(),
        identity_table.models.clone(),
        identity_table.rep_of.clone(),
        identity_table.members.clone(),
    );
    for (index, seed) in trace.seeds.iter().enumerate() {
        if let Some(&identity) = seed_ids.get(&seed.id) {
            audit.seed_ids.push(Gm4SeedIdentity {
                seed: index,
                identity,
                model: seed_models.get(&seed.id).copied().unwrap_or(seed.model),
                root: rep_of.get(&seed.id).copied().unwrap_or(index),
            });
        }
    }
    for (root, group) in &members {
        let mut items = Vec::with_capacity(group.len());
        let mut max_to_root = 0.0f64;
        let mut diameter = 0.0f64;
        let root_model = trace
            .seeds
            .get(*root)
            .map(|seed| seed.model)
            .unwrap_or([0.0, 0.0, 0.0]);
        for &index in group {
            let Some(seed) = trace.seeds.get(index) else {
                continue;
            };
            let to_root = model_gap(seed.model, root_model);
            max_to_root = max_to_root.max(to_root);
            items.push(Gm4SeedMember {
                seed: index,
                identity: seed_ids.get(&seed.id).copied().unwrap_or(0),
                model: seed.model,
                to_root,
            });
        }
        for (left, right) in items.iter().zip(items.iter().skip(1)) {
            diameter = diameter.max(model_gap(left.model, right.model));
        }
        audit.seed_groups.push(Gm4SeedGroup {
            root: *root,
            members: items,
            max_member_to_root: max_to_root,
            diameter,
        });
    }
    audit
        .seed_groups
        .sort_by_key(|group| (group.root, group.members.first().map(|m| m.seed)));

    for &(leaf, face) in &crossed {
        let key = (leaf, face);
        let Some(polylines) = face_arcs.get(&key) else {
            continue;
        };
        let Some(leaf_solid) = leaves.get(leaf) else {
            continue;
        };
        let reference = FaceRef::new(leaf, face);
        let mut arcs = Vec::new();
        let mut arc_keys: Vec<Vec<u64>> = Vec::new();
        let mut arc_records: Vec<Option<(Vec<u64>, Vec<[f64; 3]>)>> = Vec::new();
        let mut run = 0usize;
        for polyline in polylines {
            let face_arc = dedup_face_arc(polyline.clone());
            if face_arc.points.len() < 2 {
                continue;
            }
            let ids = if face_arc.ids.len() == face_arc.points.len() {
                face_arc.ids.clone()
            } else {
                Vec::new()
            };
            let record = if face_arc.ids.len() == face_arc.points.len()
                && face_arc.canonical.len() == face_arc.points.len()
            {
                Some((face_arc.ids, face_arc.canonical))
            } else {
                None
            };
            arcs.push(ArcDraft {
                run,
                preimages: Vec::new(),
                vertices: face_arc.points,
                tube_radius: POINT_TOL,
            });
            arc_keys.push(ids);
            arc_records.push(record);
            run = run.saturating_add(1);
        }
        if arcs.is_empty() {
            continue;
        }
        let Ok(certificate) = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], arcs, arc_keys) else {
            continue;
        };

        // Rebuild `canonical_vertices` with the same `or_insert` semantics and
        // record every silent drop and every conflicting insert.
        let mut canonical: BTreeMap<usize, (u64, [f64; 3])> = BTreeMap::new();
        for (arc_index, record) in arc_records.iter().enumerate() {
            let Some((ids, coordinates)) = record else {
                continue;
            };
            let Some(arc) = certificate.arcs.get(arc_index) else {
                continue;
            };
            for (index, uv) in arc.vertices.iter().enumerate() {
                let (Some(&identity), Some(&coordinate)) = (ids.get(index), coordinates.get(index))
                else {
                    continue;
                };
                match find_dcel_vertex(&certificate.dcel.vertices, *uv) {
                    Some(vertex) => match canonical.get(&vertex) {
                        Some((kept_id, kept_model)) if *kept_id != identity => {
                            audit.identity_conflicts.push(Gm4IdentityConflict {
                                leaf,
                                face,
                                dcel_vertex: vertex,
                                kept_id: *kept_id,
                                dropped_id: identity,
                                kept_model: *kept_model,
                                dropped_model: coordinate,
                            });
                        }
                        Some(_) => {}
                        None => {
                            canonical.insert(vertex, (identity, coordinate));
                        }
                    },
                    None => audit.identity_drops.push(Gm4IdentityDrop {
                        leaf,
                        face,
                        arc: arc_index,
                        vertex: index,
                        uv: *uv,
                        id: identity,
                    }),
                }
            }
        }
        if let Some(face_def) = leaf_solid.boundary().faces().get(face as usize) {
            if let Some(parameters) = authored_loop_uv(leaf_solid, reference) {
                for (&vertex, uv) in face_def.loop_().iter().zip(parameters.iter()) {
                    let Some(coordinate) = leaf_solid.boundary().vertices().get(vertex) else {
                        continue;
                    };
                    if let Some(dcel) = find_dcel_vertex(&certificate.dcel.vertices, *uv) {
                        canonical.insert(dcel, (vertex as u64, *coordinate));
                    }
                }
            }
        }

        let Ok(patch) = face_local_patch(leaf_solid, reference) else {
            continue;
        };
        let mut bits_to_vertex: BTreeMap<[u64; 3], usize> = BTreeMap::new();
        for (index, uv) in certificate.dcel.vertices.iter().enumerate() {
            if let Ok(point) = patch.eval(uv[0], uv[1]) {
                bits_to_vertex.entry(bits3(point)).or_insert(index);
            }
        }
        let authored = authored_vertex_map(leaf_solid, leaf, &identity_table);
        let on_boundary: Vec<bool> = certificate
            .dcel
            .vertices
            .iter()
            .map(|uv| {
                uv[0].abs() <= POINT_TOL
                    || (1.0 - uv[0]).abs() <= POINT_TOL
                    || uv[1].abs() <= POINT_TOL
                    || (1.0 - uv[1]).abs() <= POINT_TOL
            })
            .collect();
        let authored_directed: BTreeSet<(u64, u64)> = leaf_solid
            .boundary()
            .faces()
            .get(face as usize)
            .map(|face_def| {
                let loop_ = face_def.loop_();
                let count = loop_.len();
                (0..count)
                    .filter_map(|step| {
                        let from = *loop_.get(step)?;
                        let to = *loop_.get((step + 1) % count)?;
                        Some((from as u64, to as u64))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let raw_cells = lift_float_leaves(&certificate, leaf_solid, reference, &[], &[]);
        let reverse_orientation = raw_cells.iter().any(|cell| {
            let ids: Vec<u64> = cell
                .vertices()
                .iter()
                .enumerate()
                .map(|(position, coordinate)| {
                    canonical_cell_identity(
                        *coordinate,
                        position,
                        &authored,
                        &bits_to_vertex,
                        &canonical,
                        leaf,
                        face,
                        false,
                    )
                    .0
                })
                .collect();
            cell.loops().iter().any(|loop_| {
                let count = loop_.len();
                (0..count).any(|step| {
                    let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count))
                    else {
                        return false;
                    };
                    let (Some(&ia), Some(&ib)) = (ids.get(from), ids.get(to)) else {
                        return false;
                    };
                    authored_directed.contains(&(ib, ia))
                })
            })
        });

        let mut local_slots: BTreeMap<u64, Vec<([f64; 2], [f64; 3])>> = BTreeMap::new();
        for cell in &raw_cells {
            let mut cell_ids: Vec<u64> = Vec::with_capacity(cell.vertices().len());
            let mut cell_local: Vec<bool> = Vec::with_capacity(cell.vertices().len());
            for (position, coordinate) in cell.vertices().iter().enumerate() {
                let (identity, _point, branch) = gm4_canonical_branch(
                    *coordinate,
                    position,
                    &authored,
                    &bits_to_vertex,
                    &canonical,
                    leaf,
                    face,
                );
                match branch {
                    Gm4Branch::Authored => audit.fallback_hits.authored += 1,
                    Gm4Branch::Canonical => audit.fallback_hits.canonical += 1,
                    Gm4Branch::LocalVertex => {
                        audit.fallback_hits.local_vertex += 1;
                        audit.local_fallback_ids.insert(identity);
                    }
                    Gm4Branch::LocalPosition => {
                        audit.fallback_hits.local_position += 1;
                        audit.local_fallback_ids.insert(identity);
                    }
                }
                let local = matches!(branch, Gm4Branch::LocalVertex | Gm4Branch::LocalPosition);
                cell_local.push(local);
                if local {
                    let uv = certificate
                        .dcel
                        .vertices
                        .get(
                            *bits_to_vertex
                                .get(&bits3(*coordinate))
                                .unwrap_or(&usize::MAX),
                        )
                        .copied()
                        .unwrap_or([0.0, 0.0]);
                    local_slots
                        .entry(identity)
                        .or_default()
                        .push((uv, *coordinate));
                }
                cell_ids.push(identity);
            }
            gm4_audit_remap(
                cell,
                &cell_ids,
                &cell_local,
                &bits_to_vertex,
                &authored,
                &canonical,
                &on_boundary,
                reverse_orientation,
                leaf,
                face,
                &mut audit,
            );
        }

        for (local_id, slots) in local_slots {
            for index in 0..slots.len() {
                for other in (index + 1)..slots.len() {
                    let (Some(a), Some(b)) = (slots.get(index), slots.get(other)) else {
                        continue;
                    };
                    let gap = model_gap(a.1, b.1);
                    if gap > tau_in {
                        audit.local_id_collisions.push(Gm4LocalIdCollision {
                            leaf,
                            face,
                            local_id,
                            a_uv: a.0,
                            b_uv: b.0,
                            a_model: a.1,
                            b_model: b.1,
                            distance: gap,
                        });
                    }
                }
            }
        }
    }

    audit
        .identity_drops
        .sort_by_key(|drop| (drop.leaf, drop.face, drop.arc, drop.vertex));
    audit.identity_conflicts.sort_by_key(|conflict| {
        (
            conflict.leaf,
            conflict.face,
            conflict.dcel_vertex,
            conflict.dropped_id,
        )
    });
    audit.relabels.sort_by_key(|relabel| {
        (
            relabel.leaf,
            relabel.face,
            relabel.cell.0,
            relabel.cell.1,
            relabel.from,
        )
    });
    audit.slit_drops.sort_by_key(|drop| {
        (
            drop.leaf,
            drop.face,
            drop.id_a.min(drop.id_b),
            drop.id_a.max(drop.id_b),
        )
    });
    audit
        .local_id_collisions
        .sort_by_key(|item| (item.leaf, item.face, item.local_id));
    audit.rebuild_fallbacks.sort_by_key(|item| {
        (
            item.leaf,
            item.face,
            item.ids.first().copied().unwrap_or(u64::MAX),
        )
    });
    audit
}

fn model_gap(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn cell_label(source: CellSegmentSource) -> &'static str {
    match source {
        CellSegmentSource::Trace => "trace",
        CellSegmentSource::FaceBoundary => "face_boundary",
        CellSegmentSource::Cut => "cut",
    }
}

/// Read-only replica of [`remap_float_cell`]'s audit decisions.
#[allow(clippy::too_many_arguments)]
fn gm4_audit_remap(
    cell: &RegularLeaf,
    cell_ids: &[u64],
    cell_local: &[bool],
    bits_to_vertex: &BTreeMap<[u64; 3], usize>,
    _authored: &BTreeMap<[u64; 3], (u64, [f64; 3])>,
    _canonical: &BTreeMap<usize, (u64, [f64; 3])>,
    on_boundary: &[bool],
    reverse: bool,
    leaf: usize,
    face: u32,
    audit: &mut Gm4IdentityAudit,
) {
    let loops = cell.loops().to_vec();
    let sources: Vec<CellSegmentSource> = cell
        .segments()
        .iter()
        .map(|segment| segment.source())
        .collect();
    let mut dcel_vertices: Vec<Option<usize>> = Vec::with_capacity(cell.vertices().len());
    for coordinate in cell.vertices() {
        dcel_vertices.push(bits_to_vertex.get(&bits3(*coordinate)).copied());
    }
    let mut cursor = 0usize;
    let mut loop_edges: Vec<Vec<(usize, usize, CellSegmentSource)>> = Vec::new();
    for loop_ in &loops {
        let count = loop_.len();
        let mut edges = Vec::with_capacity(count);
        for step in 0..count {
            let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count)) else {
                continue;
            };
            let source = sources
                .get(cursor)
                .copied()
                .unwrap_or(CellSegmentSource::FaceBoundary);
            cursor += 1;
            let from_vertex = dcel_vertices.get(from).copied().flatten();
            let to_vertex = dcel_vertices.get(to).copied().flatten();
            let endpoints_on_boundary = from_vertex
                .and_then(|vertex| on_boundary.get(vertex).copied())
                .unwrap_or(false)
                && to_vertex
                    .and_then(|vertex| on_boundary.get(vertex).copied())
                    .unwrap_or(false);
            if source == CellSegmentSource::FaceBoundary && !endpoints_on_boundary {
                let bits_miss =
                    usize::from(from_vertex.is_none()) + usize::from(to_vertex.is_none());
                let off_boundary =
                    usize::from(from_vertex.is_some() && !endpoints_on_boundary).min(usize::from(
                        from_vertex
                            .and_then(|vertex| on_boundary.get(vertex).copied())
                            .is_some_and(|value| !value),
                    )) + usize::from(
                        to_vertex
                            .and_then(|vertex| on_boundary.get(vertex).copied())
                            .is_some_and(|value| !value),
                    );
                let (Some(&from_id), Some(&to_id)) = (cell_ids.get(from), cell_ids.get(to)) else {
                    edges.push((from, to, CellSegmentSource::Trace));
                    continue;
                };
                audit.relabels.push(Gm4Relabel {
                    leaf,
                    face,
                    cell: if from_id <= to_id {
                        (from_id, to_id)
                    } else {
                        (to_id, from_id)
                    },
                    from,
                    to,
                    from_id,
                    to_id,
                    case: if bits_miss > 0 {
                        "bits_miss"
                    } else {
                        "off_boundary"
                    },
                    bits_miss_endpoints: bits_miss,
                    off_boundary_endpoints: off_boundary,
                    source_before: cell_label(CellSegmentSource::FaceBoundary),
                    source_after: cell_label(CellSegmentSource::Trace),
                });
                edges.push((from, to, CellSegmentSource::Trace));
            } else {
                edges.push((from, to, source));
            }
        }
        loop_edges.push(edges);
    }
    if reverse {
        for edges in &mut loop_edges {
            edges.reverse();
            for edge in edges.iter_mut() {
                std::mem::swap(&mut edge.0, &mut edge.1);
            }
        }
    }
    // Immediate backtracks are dropped exactly as production does.
    for edges in &mut loop_edges {
        loop {
            let n = edges.len();
            if n < 2 {
                break;
            }
            let mut hit = None;
            for index in 0..n {
                let (Some(&(from, to, _)), Some(&(next_from, next_to, _))) =
                    (edges.get(index), edges.get((index + 1) % n))
                else {
                    continue;
                };
                let backtrack = cell_ids.get(from) == cell_ids.get(next_to)
                    && cell_ids.get(to) == cell_ids.get(next_from)
                    && cell_ids.get(from) != cell_ids.get(to);
                if backtrack {
                    hit = Some(index);
                    break;
                }
            }
            let Some(index) = hit else { break };
            let next = (index + 1) % n;
            let (Some(&(from, to, _)), Some(&(_, _, _))) = (edges.get(index), edges.get(next))
            else {
                break;
            };
            let (Some(&a), Some(&b)) = (cell_ids.get(from), cell_ids.get(to)) else {
                break;
            };
            let fallback = cell_local.get(from).copied().unwrap_or(false)
                || cell_local.get(to).copied().unwrap_or(false);
            audit.slit_drops.push(Gm4SlitDrop {
                leaf,
                face,
                id_a: a,
                id_b: b,
                fallback,
            });
            let (high, low) = if index > next {
                (index, next)
            } else {
                (next, index)
            };
            edges.remove(high);
            edges.remove(low);
        }
    }
    let mut position_of: BTreeMap<u64, usize> = BTreeMap::new();
    let mut rebuilt_ids: Vec<u64> = Vec::new();
    let mut rebuilt_vertices: Vec<[f64; 3]> = Vec::new();
    let mut rebuilt_loops: Vec<Vec<usize>> = Vec::new();
    let mut segments = Vec::new();
    for edges in &loop_edges {
        let mut loop_ = Vec::with_capacity(edges.len());
        for &(from, to, source) in edges {
            let (Some(&id), Some(&to_id)) = (cell_ids.get(from), cell_ids.get(to)) else {
                continue;
            };
            let position = *position_of.entry(id).or_insert_with(|| {
                let index = rebuilt_ids.len();
                rebuilt_ids.push(id);
                rebuilt_vertices.push(*cell.vertices().get(from).unwrap_or(&[0.0, 0.0, 0.0]));
                index
            });
            loop_.push(position);
            segments.push(CellSegment::new(id, to_id, source));
        }
        rebuilt_loops.push(loop_);
    }
    let rejected = match cell.grade() {
        P2Grade::Certified => RegularLeaf::certified_with_cell(
            leaf,
            face,
            cell.param(),
            rebuilt_vertices,
            rebuilt_loops,
            rebuilt_ids.clone(),
            cell.chart().clone(),
            cell.side(),
            segments,
        )
        .is_none(),
        P2Grade::Snapped { .. } | P2Grade::FloatDecided => RegularLeaf::graded_with_cell(
            leaf,
            face,
            cell.param(),
            rebuilt_vertices,
            rebuilt_loops,
            rebuilt_ids.clone(),
            cell.chart().clone(),
            cell.side(),
            segments,
            cell.grade().clone(),
            cell.measure(),
        )
        .is_none(),
    };
    if rejected {
        audit.rebuild_fallbacks.push(Gm4RebuildFallback {
            leaf,
            face,
            ids: rebuilt_ids.clone(),
        });
        for edges in &loop_edges {
            for &(from, to, _) in edges {
                let (Some(&a), Some(&b)) = (cell_ids.get(from), cell_ids.get(to)) else {
                    continue;
                };
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                audit.rebuild_cells.insert((leaf, lo, hi));
            }
        }
    }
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

    #[test]
    fn chunked_chord_ratio_equals_the_scan() {
        let mut state = 0x51ed_270b_27a4_f1c3u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for case in 0..200 {
            let m = 65 + (next() * 600.0) as usize;
            let scale = [1.0, 300.0, 1.0e-3][case % 3];
            let anchored: Vec<[f64; 2]> = (0..m)
                .map(|k| {
                    let t = k as f64 / m as f64;
                    let wobble = if case % 5 == 0 {
                        0.0
                    } else {
                        (t * 9.0).sin() * 0.2
                    };
                    let zig = if case % 7 == 0 && k % 2 == 1 {
                        0.3
                    } else {
                        0.0
                    };
                    if case % 11 == 0 && k % 3 == 0 && k > 0 {
                        // repeated point: a zero-length segment
                        [scale * (t - 1.0 / m as f64), scale * wobble]
                    } else {
                        [scale * t, scale * (wobble + zig)]
                    }
                })
                .collect();
            let candidate: Vec<[f64; 2]> = match case % 4 {
                0 => anchored.clone(), // exact duplicate: ties at zero
                1 => anchored
                    .iter()
                    .map(|p| {
                        [
                            p[0] + scale * 1.0e-4 * (next() - 0.5),
                            p[1] + scale * 1.0e-4 * (next() - 0.5),
                        ]
                    })
                    .collect(),
                2 => (0..40)
                    .map(|_| [scale * next(), scale * (next() - 0.5)])
                    .collect(),
                _ => anchored
                    .iter()
                    .rev()
                    .map(|p| [p[0], p[1] + scale * 0.01])
                    .collect(),
            };
            for bound in [INTERIOR_RETRACE_RATIO, f64::INFINITY, 0.0] {
                assert_eq!(
                    chunked_chord_ratio_up_to(&candidate, &anchored, bound).map(f64::to_bits),
                    scan_chord_ratio_up_to(&candidate, &anchored, bound)
                        .expect("a positive segment")
                        .map(f64::to_bits),
                    "case {case} bound {bound}"
                );
            }
        }
    }

    #[test]
    fn bounded_chord_ratio_decides_and_reports_as_the_full_ratio() {
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let bound = INTERIOR_RETRACE_RATIO;
        for case in 0..3000 {
            let n = 1 + (next() * 12.0) as usize;
            let m = 1 + (next() * 12.0) as usize;
            let noise = [0.0, 1.0e-4, 1.0e-2, 0.3][case % 4];
            let base: Vec<[f64; 2]> = (0..m)
                .map(|k| [k as f64 / m as f64, (k as f64 * 0.7).sin() * 0.1])
                .collect();
            let mut anchored = base.clone();
            if case % 9 == 0 {
                // degenerate: every segment zero length
                anchored = vec![[0.5, 0.5]; m.max(2)];
            }
            let candidate: Vec<[f64; 2]> = (0..n)
                .map(|_| {
                    let k = (next() * m as f64) as usize % m;
                    [
                        base[k][0] + noise * (next() - 0.5),
                        base[k][1] + noise * (next() - 0.5),
                    ]
                })
                .collect();
            let full = chord_ratio(&candidate, &anchored);
            let bounded = chord_ratio_up_to(&candidate, &anchored, bound);
            match (full, bounded) {
                (None, None) => {}
                (Some(full), Some(Ok(ratio))) => {
                    assert!(full <= bound);
                    assert_eq!(full.to_bits(), ratio.to_bits());
                }
                (Some(full), Some(Err(()))) => assert!(full > bound),
                other => panic!("case {case}: {other:?}"),
            }
        }
    }
    use crate::boolean::float_march::MarchPoint;
    use crate::boolean::nary::carrier_bspline::RationalPatch;
    use crate::boolean::nary::{
        CarrierClass, CellSide, GraphCell, LeafBoundary, ParameterizedRootWitness, RegularChart,
        UniformKrawczykData, UniquenessWitness,
    };
    use crate::face_arrangement::assemble_float;
    use crate::transversal::intersection_curve::intersection_curves;
    use truck_geometry::prelude::{BoundedSurface, Point3};
    use truck_meshalgo::prelude::StructuredMesh;

    use super::super::float_trace::{EdgeFaceSeed, SeedId};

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

    /// The vertical plane `x = 0.5`, parameterized `(s, t) -> (0.5, s, t)`.
    fn vertical_surface() -> NurbsSurface<Vector4> {
        let homogeneous = |point: Point3| Vector4::new(point.x, point.y, point.z, 1.0);
        let control = vec![
            vec![
                homogeneous(Point3::new(0.5, 0.0, 0.0)),
                homogeneous(Point3::new(0.5, 0.0, 1.0)),
            ],
            vec![
                homogeneous(Point3::new(0.5, 1.0, 0.0)),
                homogeneous(Point3::new(0.5, 1.0, 1.0)),
            ],
        ];
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            control,
        ))
    }

    /// A certified fallback arc with no identity lists survives deduplication.
    #[test]
    fn a_fallback_arc_with_no_ids_survives_dedup() {
        let arc = FaceArc {
            points: vec![[0.0, 0.0], [0.5, 0.0], [1.0, 0.0]], // H-3: unit square chord
            ids: Vec::new(),
            canonical: Vec::new(),
            partner: Some(0),
            origin: None,
            also: Vec::new(),
        };
        let deduped = dedup_face_arc(arc);
        assert_eq!(
            deduped.points.len(),
            3,
            "the fallback arc keeps its points when ids/canonical are absent"
        );
        assert!(deduped.ids.is_empty());
        assert!(deduped.canonical.is_empty());
    }

    /// A fallback arc end on an authored edge with no seed names that edge.
    #[test]
    fn a_fallback_end_without_a_seed_names_its_authored_edge() {
        let leaf = LeafSolid::from_boundary(0, cube_boundary());
        let tau_in = Policy::default_construction().tau_in;
        let edge = fallback_end_edge_without_seed(
            &leaf,
            (0, 0),
            [0.5, 0.0],
            [0.5, 0.0, 0.0], // H-3: the uv end's model point
            1,
            &[],
            tau_in,
        );
        assert_eq!(
            edge,
            Some((0, 3)),
            "the boundary end names the authored edge it lies on"
        );

        let seed = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 0,
                edge_lo: 0,
                edge_hi: 3,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            tau: 0.0,               // H-3: measured fixture parameter
            model: [0.5, 0.0, 0.0], // H-3: the uv end's model point
            uv_incident: vec![((0, 0), [0.5, 0.0])],
            uv_other: [0.5, 0.5], // H-3: fixture partner parameter
            edge_side_gap: 0.0,   // H-3: measured fixture gap
            broadphase_miss: false,
            other_crossed: true,
        };
        assert_eq!(
            fallback_end_edge_without_seed(
                &leaf,
                (0, 0),
                [0.5, 0.0],
                [0.5, 0.0, 0.0], // H-3: the uv end's model point
                1,
                std::slice::from_ref(&seed),
                tau_in
            ),
            None,
            "a seed on the authored edge supplies the shared identity"
        );
    }

    /// A chart-seeded march lies on both surfaces within `tau_in`.
    #[test]
    fn a_chart_seeded_arc_lies_on_both_surfaces() {
        let left = unit_surface();
        let right = vertical_surface();
        let tau_in = Policy::default_construction().tau_in;
        let unit_trim = FaceTrim {
            polygon: vec![
                [0.0, 0.0], // H-3: unit parameter square
                [1.0, 0.0], // H-3: unit parameter square
                [1.0, 1.0], // H-3: unit parameter square
                [0.0, 1.0], // H-3: unit parameter square
            ],
            holes: Vec::new(),
        };
        let arc = march_certified_seed(
            &left,
            &right,
            [0.5, 0.5], // H-3: (0.5, 0.5, 0) on z=0
            [0.5, 0.0], // H-3: (0.5, 0.5, 0) on x=0.5
            Some(&unit_trim),
            Some(&unit_trim),
            tau_in,
        )
        .expect("the seed lies on the transversal intersection");
        assert!(arc.left.len() >= 2 && arc.right.len() >= 2);
        for (uv_left, uv_right) in arc.left.iter().zip(arc.right.iter()) {
            let a = left.subs(uv_left[0], uv_left[1]);
            let b = right.subs(uv_right[0], uv_right[1]);
            let gap = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2) + (a.z - b.z).powi(2)).sqrt();
            assert!(
                gap <= tau_in,
                "the marched point is off the intersection: {gap:e}"
            );
        }
    }

    /// A non-converging seed is a typed residual, not a dropped arc.
    #[test]
    fn a_non_converging_seed_is_a_typed_residual() {
        let left = unit_surface();
        let right = vertical_surface();
        let tau_in = Policy::default_construction().tau_in;
        let residual = march_certified_seed(
            &left,
            &right,
            [0.0, 0.5], // H-3: (0, 0.5, 0), 0.5 from x=0.5
            [0.5, 0.0], // H-3: (0.5, 0.5, 0)
            None,
            None,
            tau_in,
        );
        assert!(
            residual.is_err(),
            "a seed farther than tau_in from the intersection is a residual"
        );
        let parallel =
            march_certified_seed(&left, &left, [0.5, 0.5], [0.5, 0.5], None, None, tau_in);
        assert!(
            parallel.is_err(),
            "coincident surfaces have no transverse tangent"
        );
    }

    /// Two charts of one chain that lie on separate arcs each seed a march; a
    /// chart already covered by an emitted arc does not march again.
    #[test]
    fn a_two_chart_chain_emits_two_separate_arcs() {
        let left = unit_surface();
        let right = vertical_surface();
        let tau_in = Policy::default_construction().tau_in;
        // A C-shaped trim keeps two y windows on the intersection x = 0.5.
        let trim = FaceTrim {
            polygon: vec![
                [0.4, 0.1],   // H-3: trim window corner
                [0.6, 0.1],   // H-3: trim window corner
                [0.6, 0.35],  // H-3: trim window corner
                [0.45, 0.35], // H-3: trim notch
                [0.45, 0.65], // H-3: trim notch
                [0.6, 0.65],  // H-3: trim window corner
                [0.6, 0.9],   // H-3: trim window corner
                [0.4, 0.9],   // H-3: trim window corner
            ],
            holes: Vec::new(),
        };
        let chain = certified_chain(vec![
            graph_cell(0, 0, [0.4, 0.6], [[0.2, 0.3], [0.2, 0.3], [0.0, 0.1]]),
            graph_cell(1, 0, [0.4, 0.6], [[0.7, 0.8], [0.7, 0.8], [0.0, 0.1]]),
        ]);
        let mut residuals = Vec::new();
        let arcs = certified_arcs(
            &chain,
            &left,
            &right,
            Some(&trim),
            None,
            tau_in,
            &mut residuals,
        );
        assert_eq!(
            arcs.len(),
            2,
            "two charts on separate arcs emit two arcs: {residuals:?}"
        );
        assert!(residuals.is_empty(), "no arc was truncated: {residuals:?}");
    }

    /// A half that stops at `StepFloor` is a typed residual and emits no arc.
    #[test]
    fn a_step_floor_stop_emits_no_arc_and_records_the_residual() {
        let point = MarchPoint {
            uv0: [0.5, 0.25], // H-3: synthetic marched point
            uv1: [0.25, 0.0], // H-3: synthetic marched point
            residual: 0.0,    // H-3: exact synthetic point
        };
        let forward = MarchOutcome {
            points: vec![point],
            stop: MarchStop::StepFloor,
            eta: 0.0,    // H-3: exact synthetic point
            length: 0.1, // H-3: synthetic marched length
            steps: 1,
        };
        let backward = MarchOutcome {
            points: vec![point],
            stop: MarchStop::LeftDomain,
            eta: 0.0,    // H-3: exact synthetic point
            length: 0.0, // H-3: synthetic marched length
            steps: 0,
        };
        match combine_certified_halves(&forward, &backward) {
            Err(CertifiedMarchError::Truncated { stop, length }) => {
                assert_eq!(stop, "step_floor");
                assert!((length - 0.1).abs() <= f64::EPSILON);
            }
            _ => panic!("a StepFloor half must be a typed residual, not an arc"),
        }

        let left = unit_surface();
        let right = vertical_surface();
        let tau_in = Policy::default_construction().tau_in;
        let chain = certified_chain(vec![graph_cell(
            0,
            0,
            [0.4, 0.6],
            [[0.1, 0.2], [0.1, 0.2], [0.3, 0.4]],
        )]);
        let mut residuals = Vec::new();
        let arcs = certified_arcs(&chain, &left, &right, None, None, tau_in, &mut residuals);
        assert!(arcs.is_empty(), "a non-converging chain emits no arc");
        assert_eq!(
            residuals.len(),
            1,
            "the empty chain records one March residual: {residuals:?}"
        );
        assert!(residuals[0].contains("no marchable chart"));
    }

    /// A failed chart whose centre no emitted arc covers is a March residual;
    /// a failed chart that a later arc covers is only a witness count.
    #[test]
    fn a_failed_chart_far_from_every_emitted_arc_is_a_residual() {
        let left = unit_surface();
        let right = vertical_surface();
        let tau_in = Policy::default_construction().tau_in;
        let trim = FaceTrim {
            polygon: vec![
                [0.4, 0.1],   // H-3: trim window corner
                [0.6, 0.1],   // H-3: trim window corner
                [0.6, 0.35],  // H-3: trim window corner
                [0.45, 0.35], // H-3: trim notch
                [0.45, 0.65], // H-3: trim notch
                [0.6, 0.65],  // H-3: trim window corner
                [0.6, 0.9],   // H-3: trim window corner
                [0.4, 0.9],   // H-3: trim window corner
            ],
            holes: Vec::new(),
        };
        let chain = certified_chain(vec![
            graph_cell(0, 0, [0.4, 0.6], [[0.2, 0.3], [0.2, 0.3], [0.0, 0.1]]),
            // The second chart's partner seed is 0.5 off the intersection.
            graph_cell(1, 0, [0.4, 0.6], [[0.7, 0.8], [0.7, 0.8], [0.45, 0.55]]),
        ]);
        let mut residuals = Vec::new();
        let arcs = certified_arcs(
            &chain,
            &left,
            &right,
            Some(&trim),
            None,
            tau_in,
            &mut residuals,
        );
        assert_eq!(arcs.len(), 1, "the good chart emits one arc");
        assert_eq!(
            residuals.len(),
            1,
            "the failed chart far from the arc records one residual: {residuals:?}"
        );
        assert!(
            residuals[0].contains("chart 1"),
            "the residual carries the failed chart's detail: {residuals:?}"
        );
    }

    /// Coverage is measured to the marched curve, not only to its vertices, so
    /// a chart midway along a long segment emits no second arc.
    #[test]
    fn a_chart_midway_along_a_marched_segment_is_covered() {
        let left = unit_surface();
        let right = vertical_surface();
        let tau_in = 1.0e-3; // H-3: below the marched point spacing
        let trim = FaceTrim {
            polygon: vec![
                [0.0, 0.0], // H-3: unit parameter square
                [1.0, 0.0], // H-3: unit parameter square
                [1.0, 1.0], // H-3: unit parameter square
                [0.0, 1.0], // H-3: unit parameter square
            ],
            holes: Vec::new(),
        };
        let chain = certified_chain(vec![
            graph_cell(0, 0, [0.4, 0.6], [[0.2, 0.3], [0.2, 0.3], [0.0, 0.001]]),
            // Midway between two marched vertices (0.50 and 0.55), on the arc.
            graph_cell(
                1,
                0,
                [0.4, 0.6],
                [[0.525, 0.535], [0.525, 0.535], [0.0, 0.001]],
            ),
        ]);
        let mut residuals = Vec::new();
        let arcs = certified_arcs(
            &chain,
            &left,
            &right,
            Some(&trim),
            Some(&trim),
            tau_in,
            &mut residuals,
        );
        assert_eq!(
            arcs.len(),
            1,
            "the second chart is covered by the long segment: {residuals:?}"
        );
        assert!(
            residuals.is_empty(),
            "no residual is recorded: {residuals:?}"
        );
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
        assert!(joined.joined);
        assert!(joined.joined_distance > 0.0);
        assert_eq!(joined.polyline.last().copied(), Some([0.5, 1.0]));
    }

    fn corner_seed(
        edge_leaf: usize,
        other_leaf: usize,
        other_face: u32,
        incident: (usize, u32),
        model: [f64; 3],
    ) -> EdgeFaceSeed {
        EdgeFaceSeed {
            id: SeedId {
                edge_leaf,
                edge_lo: 0,
                edge_hi: 1,
                other_leaf,
                other_face,
                root: 0,
            },
            tau: 0.5, // H-3: midpoint along the authored edge
            model,
            uv_incident: vec![(incident, [0.0, 0.0])], // H-3: exact chart corner of the incident face
            uv_other: [0.0, 0.0],                      // H-3: projection onto the other face
            edge_side_gap: 0.0,                        // H-3: synthetic seeds have no side gap
            broadphase_miss: false,
            other_crossed: true,
        }
    }

    #[test]
    fn edge_seed_endpoint_lands_exactly_on_its_chart_side() {
        let mut stats = SeedConformity::default();
        let mut uv = [0.3, 4.0e-12]; // H-3: measured off-side endpoint on the bottom chart side
        let c_lo = [0.0, 0.0]; // H-3: authored chart corner
        let c_hi = [1.0, 0.0]; // H-3: authored chart corner
        snap_endpoint_to_side(&mut uv, c_lo, c_hi, &mut stats);
        assert_eq!(uv, [0.3, 0.0]); // H-3: bit-exact side, retained along-edge coordinate
        assert_eq!(stats.snapped, 1);
        assert_eq!(stats.non_axis, 0);
        assert_eq!(stats.snap_refused, 0);
        assert!(stats.duv_max > 0.0); // H-3: the off-side distance was recorded
    }

    #[test]
    fn edge_seed_on_a_non_axis_side_is_counted_not_snapped() {
        let mut stats = SeedConformity::default();
        let mut uv = [0.3, 0.6]; // H-3: interior point of a diagonal chart side
        let c_lo = [0.0, 0.0]; // H-3: authored chart corner
        let c_hi = [1.0, 1.0]; // H-3: authored chart corner
        snap_endpoint_to_side(&mut uv, c_lo, c_hi, &mut stats);
        assert_eq!(uv, [0.3, 0.6]); // H-3: a non-axis side leaves the point unchanged
        assert_eq!(stats.non_axis, 1);
        assert_eq!(stats.snapped, 0);
        assert_eq!(stats.snap_refused, 0);
    }

    #[test]
    fn edge_edge_corner_seeds_share_one_identity() {
        let a = corner_seed(0, 1, 5, (0, 7), [0.0, 0.0, 0.0]); // H-3: corner model
        let b = corner_seed(1, 0, 7, (1, 5), [1.0e-12, 0.0, 0.0]); // H-3: 1e-12 from the corner
        let mut stats = SeedConformity::default();
        let (ids, models, rep_of, _members) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut stats,
        );
        assert_eq!(ids.get(&a.id), ids.get(&b.id));
        assert_eq!(models.get(&a.id), Some(&a.model));
        assert_eq!(models.get(&b.id), Some(&a.model));
        assert_eq!(rep_of.get(&a.id), rep_of.get(&b.id));
        assert_eq!(stats.corners, 1);
        assert!((stats.corner_eta_max - 1.0e-12).abs() <= 1.0e-15); // H-3: recorded corner eta
    }

    #[test]
    fn same_edge_seeds_against_two_leaves_at_one_point_share_an_identity() {
        // corner_fl m015: leaf 1 edge 3-23 crosses coplanar faces 0:254 and
        // 19:22 at one point (3e-13 apart).
        let a = corner_seed(1, 0, 254, (1, 56), [-19.6, 731.4, 410.2]);
        let b = corner_seed(1, 19, 22, (1, 56), [-19.6 + 3.0e-13, 731.4, 410.2]);
        let (ids, ..) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut SeedConformity::default(),
        );
        assert_eq!(ids.get(&a.id), ids.get(&b.id));
    }

    #[test]
    fn same_edge_seeds_against_two_leaves_apart_keep_two_identities() {
        // Within tau_in but not rounding: two crossings, not one point.
        let a = corner_seed(1, 0, 254, (1, 56), [-19.6, 731.4, 410.2]);
        let b = corner_seed(1, 19, 22, (1, 56), [-19.6 + 1.0e-3, 731.4, 410.2]);
        let (ids, ..) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut SeedConformity::default(),
        );
        assert_ne!(ids.get(&a.id), ids.get(&b.id));
    }

    #[test]
    fn seeds_at_one_point_to_rounding_share_an_identity() {
        // Different leaves' edges, different faces. Coincident to rounding
        // (1e-12 apart at |x| ~ 30): one point. 4e-7 apart: within the band
        // but not exact (the exact band here is 3.1e-8), two points; the
        // legacy band rule merges them.
        let a = corner_seed(0, 1, 5, (0, 7), [10.0, 20.0, 30.0]);
        let pair = |dz: f64| {
            let mut b = corner_seed(2, 3, 9, (2, 4), [10.0, 20.0, 30.0 + dz]);
            b.id.edge_lo = 7;
            b.id.edge_hi = 8;
            let (ids, ..) = seed_identities(
                &[a.clone(), b.clone()],
                Policy::default_construction().tau_in,
                &mut SeedConformity::default(),
            );
            ids.get(&a.id) == ids.get(&b.id)
        };
        assert!(pair(1.0e-12), "coincident to rounding: one point");
        assert_eq!(pair(4.0e-7), crate::boolean::incidence::legacy());
    }

    #[test]
    fn seeds_of_one_vertex_on_one_face_are_left_to_the_corner_rule() {
        // One leaf, edges 0-1 and 1-2 through vertex 1, against one face,
        // at a non-corner chart point: not unioned by the rounding pass.
        let a = corner_seed(1, 0, 123, (1, 7), [10.0, 20.0, 30.0]);
        let mut b = corner_seed(1, 0, 123, (1, 8), [10.0, 20.0, 30.0]);
        b.id.edge_lo = 1;
        b.id.edge_hi = 2;
        let mut a = a;
        a.uv_incident = vec![((1, 7), [0.3, 0.4])];
        b.uv_incident = vec![((1, 8), [0.3, 0.4])];
        let (ids, ..) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut SeedConformity::default(),
        );
        assert_ne!(ids.get(&a.id), ids.get(&b.id));
    }

    #[test]
    fn an_arc_point_rounded_just_past_the_square_lands_on_it() {
        // corner_fl m009 arc 0 on face 2:6 ends at v = 1 + 1e-9.
        let mut out = BTreeMap::new();
        out.insert(
            (2usize, 6u32),
            vec![run_arc(
                vec![[0.39, 0.5], [0.3905, 1.0000000009999954], [-2.0e-7, 0.5]],
                vec![1, 2, 3],
                0,
            )],
        );
        clamp_arc_points_onto_square(&mut out);
        let points = &out[&(2, 6)][0].points;
        assert_eq!(points[1], [0.3905, 1.0]);
        // A real overshoot (2e-7 > 1e-8) is not rounding and stays outside.
        assert_eq!(points[2], [-2.0e-7, 0.5]);
    }

    fn run_arc(points: Vec<[f64; 2]>, ids: Vec<u64>, origin: usize) -> FaceArc {
        let canonical = points.iter().map(|p| [p[0], p[1], 0.0]).collect();
        FaceArc {
            points,
            ids,
            canonical,
            partner: Some(origin),
            origin: Some((origin, (origin, 0))),
            also: Vec::new(),
        }
    }

    #[test]
    fn a_run_two_arcs_share_on_one_face_is_cut_from_the_later() {
        // Arc 0 runs P..Q; arc 1 runs from R through P and Q on to S along
        // the same line with its own interior points (corner_fl m015 face
        // 1:56, arcs 633 and 835).
        let (p, q, r, s) = (1u64, 2u64, 3u64, 4u64);
        let first = run_arc(vec![[0.2, 0.2], [0.25, 0.2], [0.3, 0.2]], vec![p, 10, q], 0);
        let second = run_arc(
            vec![[0.1, 0.2], [0.2, 0.2], [0.27, 0.2], [0.3, 0.2], [0.4, 0.2]],
            vec![r, p, 20, q, s],
            1,
        );
        let mut out = BTreeMap::new();
        out.insert((1usize, 56u32), vec![first.clone(), second]);
        drop_coincident_runs(&mut out);
        let arcs = &out[&(1, 56)];
        assert_eq!(arcs.len(), 3);
        assert_eq!(arcs[0].ids, first.ids);
        assert_eq!(arcs[1].ids, vec![r, p]);
        assert_eq!(arcs[2].ids, vec![q, s]);
    }

    fn test_box_leaf(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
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
        let boundary = LeafBoundary::from_parts(
            corners.to_vec(),
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .expect("the synthetic box is closed and oriented");
        LeafSolid::from_boundary(leaf as u64, boundary)
    }

    #[test]
    fn faces_of_two_leaves_on_one_plane_are_tagged_coplanar() {
        // Box 1 sits on box 0's top: its bottom face (0) lies in box 0's top
        // plane (face 1), back to back. Box 2 floats 1e-3 above with its own
        // extents (no shared side planes): no tag.
        let leaves = vec![
            test_box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            test_box_leaf(1, [0.2, 0.2, 1.0], [0.8, 0.8, 2.0]),
            test_box_leaf(2, [0.3, 0.3, 1.001], [0.7, 0.7, 2.5]),
        ];
        let tags = coplanar_face_pairs(&leaves);
        assert!(tags.contains(&((0, 1), (1, 0))));
        assert!(!tags.iter().any(|(a, b)| a.0 == 2 || b.0 == 2));
    }

    #[test]
    fn an_arc_end_on_a_coplanar_partners_arc_joins_it_and_the_runs_merge() {
        // corner_rl m015 face 1:66: arc 737 (against 0:255) ends at seed 0x0a
        // a chord sag off arc 1209 (against 25:23, coplanar with 0:255). The
        // end is inserted into 1209 at the uv where 737 ends, the two then
        // share both ends of their common run, and the run merges.
        let make = || {
            let mut short = run_arc(vec![[0.2, 0.2], [0.5, 0.2]], vec![1, 2], 0);
            short.origin = Some((0, (0, 5)));
            let mut long = run_arc(vec![[0.2, 0.2], [0.8, 0.200_000_8]], vec![1, 3], 1);
            long.origin = Some((1, (1, 7)));
            let mut out = BTreeMap::new();
            out.insert((2usize, 9u32), vec![short, long]);
            out
        };
        let mut coplanar = BTreeSet::new();
        coplanar.insert(((0usize, 5u32), (1usize, 7u32)));
        let mut tagged = make();
        insert_arc_t_junctions_with(&mut tagged, &coplanar);
        let long = &tagged[&(2, 9)][1];
        assert_eq!(long.ids, vec![1, 2, 3]);
        assert_eq!(
            long.points[1],
            [0.5, 0.2],
            "the end's own uv, not the interpolated one"
        );
        drop_coincident_runs_with(&mut tagged, &coplanar);
        let arcs = &tagged[&(2, 9)];
        assert!(
            arcs.iter()
                .filter(|arc| arc.ids.contains(&1) && arc.ids.contains(&2))
                .count()
                == 1,
            "one curve from 1 to 2: {arcs:?}"
        );
        // Untagged (or 4e-7 uv off without the tag) nothing is inserted.
        let mut untagged = make();
        insert_arc_t_junctions_with(&mut untagged, &BTreeSet::new());
        assert_eq!(untagged[&(2, 9)][1].ids, vec![1, 3]);
    }

    #[test]
    fn a_coplanar_guest_edge_is_imprinted_on_the_host_from_its_seeds() {
        // Leaf 1's bottom face lies in leaf 0's bottom plane z = 0; its edge
        // x = 0.5 crosses leaf 0's bottom from y = 0 to y = 1. With seeds at
        // both ends, the edge is imprinted exactly as one chord on leaf 0's
        // bottom; without them, nothing (all or nothing per footprint).
        let leaves = [
            test_box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            test_box_leaf(1, [0.5, 0.0, 0.0], [1.5, 1.0, 1.0]),
        ];
        let host = (0usize, 0u32);
        let seed = |lo: usize, hi: usize, model: [f64; 3], uv: [f64; 2]| EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 1,
                edge_lo: lo,
                edge_hi: hi,
                other_leaf: 0,
                other_face: 0,
                root: 0,
            },
            tau: 0.0,
            model,
            uv_incident: vec![],
            uv_other: uv,
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        };
        // Leaf 1's vertices 0 = (0.5, 0, 0) and 3 = (0.5, 1, 0).
        let seeds = vec![
            seed(0, 4, [0.5, 0.0, 0.0], [0.5, 0.0]),
            seed(3, 7, [0.5, 1.0, 0.0], [0.5, 1.0 - 1.0e-12]),
        ];
        let mut ids = BTreeMap::new();
        let mut models = BTreeMap::new();
        for (index, seed) in seeds.iter().enumerate() {
            ids.insert(seed.id, 0x4000_0000_0000_0100 + index as u64);
            models.insert(seed.id, seed.model);
        }
        let mut out: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        let plan = coplanar_imprint(
            &leaves,
            Some(&mut out),
            &mut ImprintBow::default(),
            None,
            None,
            &BTreeSet::new(),
            &seeds,
            &ids,
            &models,
            None,
        );
        assert!(
            plan.contains(&(host, (1, 0))),
            "the footprint resolves: {plan:?}"
        );
        let chords = out.get(&host).expect("a chord on the host");
        assert_eq!(chords.len(), 1);
        let mut ends = chords[0].ids.clone();
        ends.sort_unstable();
        assert_eq!(ends, vec![0x4000_0000_0000_0100, 0x4000_0000_0000_0101]);
        assert_eq!(chords[0].partner, Some(1));
        // The end 1e-12 inside the border is placed on it.
        assert!(chords[0].points.iter().any(|uv| uv[1] == 1.0));
        // No seeds: no chord, and the footprint is not planned.
        let mut empty: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
        let plan = coplanar_imprint(
            &leaves,
            Some(&mut empty),
            &mut ImprintBow::default(),
            None,
            None,
            &BTreeSet::new(),
            &[],
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
        );
        assert!(plan.is_empty() && empty.is_empty());
    }

    #[test]
    fn runs_against_coplanar_partners_merge_at_chord_sag() {
        // Two arcs on one face against tagged coplanar partner faces differ
        // by 1e-3 of the chord: one curve. Untagged, the same gap is two.
        let make = || {
            let mut first = run_arc(vec![[0.2, 0.2], [0.5, 0.2], [0.8, 0.2]], vec![1, 10, 2], 0);
            first.origin = Some((0, (0, 5)));
            let mut second = run_arc(
                vec![[0.2, 0.2], [0.5, 0.2006], [0.8, 0.2]],
                vec![1, 20, 2],
                1,
            );
            second.origin = Some((1, (1, 7)));
            let mut out = BTreeMap::new();
            out.insert((2usize, 9u32), vec![first, second]);
            out
        };
        let mut tagged = make();
        let mut coplanar = BTreeSet::new();
        coplanar.insert(((0usize, 5u32), (1usize, 7u32)));
        drop_coincident_runs_with(&mut tagged, &coplanar);
        assert_eq!(tagged[&(2, 9)].len(), 1);
        let mut untagged = make();
        drop_coincident_runs_with(&mut untagged, &BTreeSet::new());
        assert_eq!(untagged[&(2, 9)].len(), 2);
    }

    #[test]
    fn a_merged_coincident_run_keeps_the_dropped_arcs_leaf() {
        // suspension_rear m000: on face 0:8 the walls of twin cutters 3 and 6
        // cross along one curve; the leaf-6 copy is merged into the leaf-3
        // arc, which must also cross leaf 6.
        let (p, q, r, s_) = (1u64, 2u64, 3u64, 4u64);
        let first = run_arc(vec![[0.2, 0.2], [0.25, 0.2], [0.3, 0.2]], vec![p, 10, q], 3);
        let second = run_arc(
            vec![[0.1, 0.2], [0.2, 0.2], [0.27, 0.2], [0.3, 0.2], [0.4, 0.2]],
            vec![r, p, 20, q, s_],
            6,
        );
        let mut out = BTreeMap::new();
        out.insert((0usize, 8u32), vec![first, second]);
        drop_coincident_runs(&mut out);
        let kept = &out[&(0, 8)][0];
        assert!(kept.also.contains(&((1, 10), 6)));
        assert!(kept.also.contains(&((2, 10), 6)));
    }

    #[test]
    fn a_dropped_duplicate_arc_against_another_leaf_is_a_partner_too() {
        let first = run_arc(vec![[0.2, 0.2], [0.3, 0.2]], vec![1, 2], 3);
        let second = run_arc(vec![[0.3, 0.2], [0.2, 0.2]], vec![2, 1], 6);
        let mut out = BTreeMap::new();
        out.insert((0usize, 8u32), vec![first, second]);
        drop_duplicate_arcs(&mut out);
        let arcs = &out[&(0, 8)];
        assert_eq!(arcs.len(), 1);
        assert_eq!(arcs[0].also, vec![((1, 2), 6)]);
    }

    #[test]
    fn a_thin_lens_between_two_points_is_two_cuts() {
        // corner_rl m011: two curves between the same seeds, 0.015 over 1.4
        // (ratio 5e-3), bound a sliver; both stay.
        let first = run_arc(vec![[0.2, 0.2], [0.5, 0.2], [0.8, 0.2]], vec![1, 10, 2], 0);
        let second = run_arc(
            vec![[0.2, 0.2], [0.5, 0.203], [0.8, 0.2]],
            vec![1, 20, 2],
            1,
        );
        let mut out = BTreeMap::new();
        out.insert((1usize, 56u32), vec![first, second]);
        drop_coincident_runs(&mut out);
        assert_eq!(out[&(1, 56)].len(), 2);
    }

    fn u1_duplicate_identities(
        certificate: &crate::face_arrangement::FaceArrangementCertificate,
    ) -> usize {
        let mut by_id: BTreeMap<u64, BTreeSet<usize>> = BTreeMap::new();
        for arc in &certificate.arcs {
            if arc.ids.len() != arc.vertices.len() {
                continue;
            }
            for (&identity, &uv) in arc.ids.iter().zip(arc.vertices.iter()) {
                let mut nearest: Option<(usize, f64)> = None;
                for (index, vertex) in certificate.dcel.vertices.iter().enumerate() {
                    let dx = vertex[0] - uv[0];
                    let dy = vertex[1] - uv[1];
                    let distance = dx * dx + dy * dy;
                    if distance <= POINT_TOL * POINT_TOL
                        && nearest.is_none_or(|(_, best)| distance < best)
                    {
                        nearest = Some((index, distance));
                    }
                }
                if let Some((index, _)) = nearest {
                    by_id.entry(identity).or_default().insert(index);
                }
            }
        }
        by_id.values().filter(|vertices| vertices.len() > 1).count()
    }

    #[test]
    fn u1_the_trace_owns_a_partner_seed_across_two_arcs() {
        // 2026-11-24: seeds a and b are placed consistently: face 0 is the
        // quad [0, 3, 2, 1] (uv (0,0), (1,0), (1,1), (0,1)), so uv (0.5, 0)
        // is the model point (0, 0.5, 0) on edge 0-3 and uv (0.5, 1) is
        // (1, 0.5, 0) on edge 1-2. They named edges 2-3 / 4-5 and model points
        // on the y = 0 / y = 1 lines, three different places each; the edge
        // table now places a seed by its model point and exposed it. The
        // assertion (one vertex for s across its two copies) is unchanged.
        use crate::boolean::float_trace::{TraceArc, TraceOutcome};
        let leaves = vec![
            LeafSolid::from_boundary(0, cube_boundary()),
            LeafSolid::from_boundary(1, cube_boundary()),
        ];
        let a = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 0,
                edge_lo: 0,
                edge_hi: 3,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            tau: 0.0,                                // H-3: fixture edge parameter
            model: [0.0, 0.5, 0.0],                  // H-3: fixture model point
            uv_incident: vec![((0, 0), [0.5, 0.0])], // H-3: fixture incident uv
            uv_other: [0.5, 0.0],                    // H-3: fixture partner uv
            edge_side_gap: 0.0,                      // H-3: fixture gap
            broadphase_miss: false,
            other_crossed: true,
        };
        let b = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 0,
                edge_lo: 1,
                edge_hi: 2,
                other_leaf: 1,
                other_face: 0,
                root: 0,
            },
            tau: 1.0,                                // H-3: fixture edge parameter
            model: [1.0, 0.5, 0.0],                  // H-3: fixture model point
            uv_incident: vec![((0, 0), [0.5, 1.0])], // H-3: fixture incident uv
            uv_other: [0.5, 1.0],                    // H-3: fixture partner uv
            edge_side_gap: 0.0,                      // H-3: fixture gap
            broadphase_miss: false,
            other_crossed: true,
        };
        let s = EdgeFaceSeed {
            id: SeedId {
                edge_leaf: 1,
                edge_lo: 0,
                edge_hi: 1,
                other_leaf: 0,
                other_face: 0,
                root: 0,
            },
            tau: 0.5,                                // H-3: fixture edge parameter
            model: [0.5, 0.5, 0.0],                  // H-3: fixture model point
            uv_incident: vec![((1, 0), [0.5, 0.5])], // H-3: fixture incident uv
            uv_other: [0.5, 0.5],                    // H-3: the stored partner-face image
            edge_side_gap: 0.0,                      // H-3: fixture gap
            broadphase_miss: false,
            other_crossed: true,
        };
        let base_left = [0.5 + 1.1e-12, 0.5]; // H-3: marcher-corrected start
        let stored = [0.5, 0.5]; // H-3: stored partner-face image
        let trace = TraceOutcome {
            seeds: vec![a.clone(), b.clone(), s.clone()],
            arcs: vec![
                TraceArc {
                    pair: ((0, 0), (1, 0)),
                    left_points: vec![[0.5, 0.0], stored], // H-3: fixture boundary and seed
                    right_points: vec![[0.5, 0.0], stored], // H-3: fixture boundary and seed
                    start: Some(a.id),
                    end: Some(s.id),
                    closed: false,
                    unmatched: false,
                    stop: "seed",
                    eta: 0.0, // H-3: fixture residual
                },
                TraceArc {
                    pair: ((0, 0), (1, 0)),
                    left_points: vec![base_left, [0.5, 1.0]], // H-3: corrected start and boundary
                    right_points: vec![base_left, [0.5, 1.0]], // H-3: corrected start and boundary
                    start: Some(s.id),
                    end: Some(b.id),
                    closed: false,
                    unmatched: false,
                    stop: "seed",
                    eta: 0.0, // H-3: fixture residual
                },
            ],
            ..Default::default()
        };
        let mut surfaces = BTreeMap::new();
        let mut stats = SeedConformity::default();
        let mut identity_table =
            super::super::identity_table::IdentityTable::build(&trace, &leaves, 1.0e-6, &mut stats);
        let mut face_arcs = trace_face_arcs(
            &leaves,
            &mut surfaces,
            &trace,
            1.0e-6,
            &mut stats,
            &mut EdgeTraceCells::new(),
            &mut identity_table,
        ); // H-3: no corner union
        let arcs = face_arcs
            .remove(&(0, 0))
            .expect("the face carries both arcs");
        let drafts: Vec<ArcDraft> = arcs
            .iter()
            .enumerate()
            .map(|(run, arc)| ArcDraft {
                run,
                preimages: Vec::new(),
                vertices: arc.points.clone(),
                tube_radius: POINT_TOL,
            })
            .collect();
        let ids: Vec<Vec<u64>> = arcs.iter().map(|arc| arc.ids.clone()).collect();
        let fixed = assemble_float_owned([[0.0, 0.0], [1.0, 1.0]], drafts, ids) // H-3: unit-square domain
            .expect("the fixed DCEL assembles");
        assert_eq!(
            u1_duplicate_identities(&fixed),
            0,
            "one vertex per identity"
        );
        assert_eq!(
            fixed.dcel.faces.iter().filter(|face| face.bounded).count(),
            2,
            "the owned value joins the chain and splits the face"
        );

        let base = assemble_float_owned(
            [[0.0, 0.0], [1.0, 1.0]], // H-3: unit-square domain
            vec![
                ArcDraft {
                    run: 0,
                    preimages: Vec::new(),
                    vertices: vec![[0.5, 0.0], stored], // H-3: base stored end
                    tube_radius: POINT_TOL,
                },
                ArcDraft {
                    run: 1,
                    preimages: Vec::new(),
                    vertices: vec![base_left, [0.5, 1.0]], // H-3: base corrected start
                    tube_radius: POINT_TOL,
                },
            ],
            vec![vec![0xaaa, 0xfeed], vec![0xfeed, 0xbbb]],
        )
        .expect("the base DCEL assembles");
        assert_eq!(
            u1_duplicate_identities(&base),
            1,
            "base splits the identity"
        );
        assert_eq!(
            base.dcel.faces.iter().filter(|face| face.bounded).count(),
            1,
            "base leaves the slit unsplit"
        );
    }

    #[test]
    fn groups_sharing_a_face_merge_only_within_the_realization_bound() {
        // Proposition Â§9 R1: a snapped class must be realizable at one place
        // on every face it appears on. Seed a (leaf 0 edge) crosses face 1:7,
        // and seed b lies on an edge of face 1:7: both groups touch 1:7, so
        // their model points there must be within PARTNER_REALIZATION_BOUND
        // (corner_fl m009's wrong merges were 15-94 um apart; drivetrain
        // m001's required one 1.3 um).
        let seed =
            |edge_leaf: usize, other: (usize, u32), incident: (usize, u32), model: [f64; 3]| {
                EdgeFaceSeed {
                    id: SeedId {
                        edge_leaf,
                        edge_lo: 1,
                        edge_hi: 2,
                        other_leaf: other.0,
                        other_face: other.1,
                        root: 0,
                    },
                    tau: 0.5,
                    model,
                    uv_incident: vec![(incident, [0.5, 0.0])],
                    uv_other: [0.25, 0.25],
                    edge_side_gap: 0.0,
                    broadphase_miss: false,
                    other_crossed: true,
                }
            };
        let a = seed(0, (1, 7), (0, 3), [0.0, 0.0, 0.0]);
        let near = seed(1, (0, 3), (1, 7), [1.0e-3, 0.0, 0.0]);
        let far = seed(1, (0, 3), (1, 7), [1.5e-2, 0.0, 0.0]);
        let mut parent = vec![0usize, 1];
        assert!(
            seed_groups_agree(&mut parent, &[a.clone(), near], 0, 1),
            "1 um: one place"
        );
        let mut parent = vec![0usize, 1];
        assert!(
            !seed_groups_agree(&mut parent, &[a, far], 0, 1),
            "15 um: two places"
        );
    }

    #[test]
    fn a_planar_corner_merges_only_to_rounding() {
        // Two seeds of straight edges against exactly planar facets are
        // line-plane intersections: one point only if equal. Box faces are
        // exactly planar, so the corner merges at rounding (1e-12) and not
        // at 5e-7 (within the band, not exact) or 1e-3.
        let leaves = [
            test_box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            test_box_leaf(1, [1.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
        ];
        let seed = |edge_leaf: usize, lo: usize, hi: usize, other_leaf: usize, model: [f64; 3]| {
            EdgeFaceSeed {
                id: SeedId {
                    edge_leaf,
                    edge_lo: lo,
                    edge_hi: hi,
                    other_leaf,
                    other_face: 2,
                    root: 0,
                },
                tau: 0.5,
                model,
                uv_incident: vec![((edge_leaf, 2), [1.0, 0.5]), ((edge_leaf, 3), [0.0, 0.5])],
                uv_other: [0.5, 0.5],
                edge_side_gap: 0.0,
                broadphase_miss: false,
                other_crossed: true,
            }
        };
        let tau_in = Policy::default_construction().tau_in;
        let a = seed(0, 1, 5, 1, [1.0, 0.0, 0.5]);
        let merged = |other: &EdgeFaceSeed| {
            let (ids, ..) = seed_identities_with(
                &[a.clone(), other.clone()],
                tau_in,
                &mut SeedConformity::default(),
                Some(&leaves),
                &[],
            );
            ids.get(&a.id) == ids.get(&other.id)
        };
        let rounding = seed(1, 0, 4, 0, [1.0, 0.0, 0.5 + 1.0e-12]);
        assert!(merged(&rounding), "coincident to rounding: one point");
        let near = seed(1, 0, 4, 0, [1.0, 0.0, 0.5 + 5.0e-7]);
        assert_eq!(
            merged(&near),
            crate::boolean::incidence::legacy(),
            "within the band but not exact: two points (one under the legacy band rule)"
        );
        let far = seed(1, 0, 4, 0, [1.0, 0.0, 0.5 + 1.0e-3]);
        let (ids, ..) = seed_identities_with(
            &[a.clone(), far.clone()],
            tau_in,
            &mut SeedConformity::default(),
            Some(&leaves),
            &[],
        );
        assert_ne!(
            ids.get(&a.id),
            ids.get(&far.id),
            "1e-3 mm apart on planar facets: two points"
        );
        let (ids, ..) = seed_identities(
            &[a.clone(), far.clone()],
            tau_in,
            &mut SeedConformity::default(),
        );
        // The union diameter rule (an identity is one point: a class wider
        // than the band is refused) keeps these apart: 1e-3 is 500x the band
        // at |x| ~ 1.
        assert_ne!(
            ids.get(&a.id),
            ids.get(&far.id),
            "beyond the band: two points on every path"
        );
    }

    #[test]
    fn corner_rule_rejects_seeds_whose_faces_are_not_incident() {
        // S9a as amended 2026-11-15: the corner rule (an incidence reason)
        // does not fire for faces that are not incident, so no corner is
        // recorded; seeds 1e-12 apart are still one point to rounding.
        let a = corner_seed(0, 1, 5, (0, 7), [0.0, 0.0, 0.0]); // H-3: corner model
        let b = corner_seed(1, 0, 7, (1, 6), [1.0e-12, 0.0, 0.0]); // H-3: face 6 is not incident
        let mut stats = SeedConformity::default();
        let (ids, _models, _rep_of, _members) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut stats,
        );
        assert_eq!(ids.get(&a.id), ids.get(&b.id));
        assert_eq!(stats.corners, 0);
        assert_eq!(stats.corner_eta_max, 0.0); // H-3: no corner was recorded
    }

    #[test]
    fn seeds_without_incidence_beyond_rounding_stay_apart() {
        // S9a: no identity by proximity beyond rounding. 1e-3 apart, faces
        // not incident: two points, though within tau_in.
        let a = corner_seed(0, 1, 5, (0, 7), [0.0, 0.0, 0.0]);
        let b = corner_seed(1, 0, 7, (1, 6), [1.0e-3, 0.0, 0.0]);
        let (ids, ..) = seed_identities(
            &[a.clone(), b.clone()],
            Policy::default_construction().tau_in,
            &mut SeedConformity::default(),
        );
        assert_ne!(ids.get(&a.id), ids.get(&b.id));
    }

    fn witness_count(
        snapshot: &crate::boolean::witness::WitnessSnapshot,
        site: &'static str,
        what: &'static str,
    ) -> u64 {
        snapshot.events.get(&(site, what)).copied().unwrap_or(0)
    }

    fn triangle_chart() -> RegularChart {
        let witness = UniquenessWitness::certified(
            [0.5, 0.5, 0.5], // H-3: fixture centre
            [0.1, 0.1, 0.1], // H-3: fixture radius
            0.5,             // H-3: fixture contraction
        )
        .expect("the fixture witness is well formed");
        RegularChart::from_parts(
            0,
            (1.0, 2.0), // H-3: non-singular Jacobian interval
            witness,
            Vec::new(),
        )
        .expect("the fixture chart is well formed")
    }

    fn graph_witness(
        axis: u8,
        interval: [f64; 2],
        variables: [[f64; 2]; 3],
    ) -> ParameterizedRootWitness {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let mut jacobian = [[[0.0, 0.0]; 3]; 3];
        for row in 0..3 {
            for column in 0..3 {
                jacobian[row][column] = if row == column {
                    [1.0, 1.0]
                } else {
                    [0.0, 0.0]
                };
            }
        }
        let center = [
            0.5 * (variables[0][0] + variables[0][1]),
            0.5 * (variables[1][0] + variables[1][1]),
            0.5 * (variables[2][0] + variables[2][1]),
        ];
        ParameterizedRootWitness::certified(UniformKrawczykData {
            axis,
            interval,
            variables,
            center,
            inverse: identity,
            jacobian,
            residual: [[0.0, 0.0]; 3],
            defect: [[[0.0, 0.0]; 3]; 3],
            image: [
                [center[0], center[0]],
                [center[1], center[1]],
                [center[2], center[2]],
            ],
            contraction: 0.0,
            determinant: (1.0, 1.0),
        })
        .expect("the fixture uniform witness is well formed")
    }

    fn graph_cell(
        index: usize,
        axis: u8,
        interval: [f64; 2],
        variables: [[f64; 2]; 3],
    ) -> GraphCell {
        GraphCell::from_parts(index, graph_witness(axis, interval, variables))
    }

    fn certified_chain(cells: Vec<GraphCell>) -> CertifiedTraceChain {
        let count = cells
            .iter()
            .map(|cell| cell.chart_index() + 1)
            .max()
            .unwrap_or(0);
        let charts: Vec<RegularChart> = (0..count)
            .map(|_index| {
                let existence = UniquenessWitness::certified([0.5; 3], [0.5; 3], 0.0)
                    .expect("the uniqueness witness admits");
                RegularChart::from_parts(0, (1.0, 2.0), existence, Vec::new())
                    .expect("the chart admits")
            })
            .collect();
        let enclosures = vec![[[0.0, 1.0]; 4]; count];
        CertifiedTraceChain::from_accepted_upgraded(charts, enclosures, cells)
    }

    fn triangle_cell(ids: [u64; 3], grade: P2Grade) -> RegularLeaf {
        let vertices = vec![
            [0.0, 0.0, 0.0], // H-3: triangle fixture
            [1.0, 0.0, 0.0], // H-3: triangle fixture
            [0.0, 1.0, 0.0], // H-3: triangle fixture
        ];
        let loops = vec![vec![0, 1, 2]];
        let ids = ids.to_vec();
        let segments = vec![
            CellSegment::new(ids[0], ids[1], CellSegmentSource::FaceBoundary),
            CellSegment::new(ids[1], ids[2], CellSegmentSource::FaceBoundary),
            CellSegment::new(ids[2], ids[0], CellSegmentSource::FaceBoundary),
        ];
        let chart = triangle_chart();
        if matches!(&grade, P2Grade::Certified) {
            RegularLeaf::certified_with_cell(
                0,
                0,
                0,
                vertices,
                loops,
                ids,
                chart,
                CellSide::Minus,
                segments,
            )
            .expect("the synthetic triangle is well formed")
        } else {
            RegularLeaf::graded_with_cell(
                0,
                0,
                0,
                vertices,
                loops,
                ids,
                chart,
                CellSide::Minus,
                segments,
                grade,
                1.0, // H-3: unit triangle measure
            )
            .expect("the synthetic triangle is well formed")
        }
    }

    #[test]
    fn wit1_cover_witnesses_fire_and_stay_controlled() {
        let _guard = crate::boolean::witness::test_lock();
        let before = crate::boolean::witness::snapshot();

        // canonical_vertices: two arcs give one DCEL vertex two identities.
        let leaf = LeafSolid::from_boundary(0, cube_boundary());
        let certificate = assemble_float(
            [[0.0, 0.0], [1.0, 1.0]], // H-3: unit-square domain
            vec![
                ArcDraft {
                    run: 0,
                    preimages: Vec::new(),
                    vertices: vec![[0.5, 0.0], [0.5, 0.5]], // H-3: shared start
                    tube_radius: POINT_TOL,
                },
                ArcDraft {
                    run: 1,
                    preimages: Vec::new(),
                    vertices: vec![[0.5, 0.0], [0.5, 0.7]], // H-3: shared start
                    tube_radius: POINT_TOL,
                },
            ],
        )
        .expect("the two arcs assemble");
        let arc_records = vec![
            Some((
                vec![10, 20],
                vec![[0.5, 0.0, 0.0], [0.5, 0.5, 0.0]], // H-3: arc image
            )),
            Some((
                vec![11, 21],
                vec![[0.5, 0.0, 0.0], [0.5, 0.7, 0.0]], // H-3: arc image
            )),
        ];
        let _ = canonical_vertices(
            &leaf,
            FaceRef::new(0, 0),
            &certificate,
            &arc_records,
            &BTreeMap::new(),
        );

        // cell_vertex_key: an empty coordinate map loses every seed vertex.
        let cell = triangle_cell([10, 20, 30], P2Grade::FloatDecided);
        assert!(cell_vertex_key(&cell, &BTreeMap::new()).is_none());

        // remap_float_cell: a certified cell fires the certified arm.
        let certified = triangle_cell([10, 20, 30], P2Grade::Certified);
        let _ = remap_float_cell(
            &certified,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            &[],
            false,
            0,
            0,
            &mut SeedConformity::default(),
            None,
            &BTreeMap::new(),
            None,
        );

        // remap_float_cell: collapsing two loop vertices fires the slit drop
        // and the raw-cell fallback.
        let slit = triangle_cell([10, 20, 30], P2Grade::FloatDecided);
        let mut authored: BTreeMap<[u64; 3], (u64, [f64; 3])> = BTreeMap::new();
        authored.insert(bits3([0.0, 0.0, 0.0]), (1, [0.0, 0.0, 0.0])); // H-3: collapse head
        authored.insert(bits3([1.0, 0.0, 0.0]), (2, [1.0, 0.0, 0.0])); // H-3: middle identity
        authored.insert(bits3([0.0, 1.0, 0.0]), (1, [0.0, 0.0, 0.0])); // H-3: collapse tail onto head
        let _ = remap_float_cell(
            &slit,
            &authored,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            &[],
            false,
            0,
            0,
            &mut SeedConformity::default(),
            None,
            &BTreeMap::new(),
            None,
        );

        // certified_fallback: an empty chain still records the fallback call.
        let chain = CertifiedTraceChain::from_accepted(Vec::new(), Vec::new());
        let mut next_run = 0usize;
        let mut raw_arcs = BTreeMap::new();
        let mut record = FloatPairRecord {
            pair: (FaceRef::new(0, 0), FaceRef::new(0, 1)),
            certified: true,
            certified_override: false,
            curves: 0,
            arcs_kept: 0,
            ends_joined: 0,
            max_joined_distance: 0.0, // H-3: no joins in the fixture
            residual_ends: 0,
            failure: None,
        };
        let mut report = FloatCoverReport::default();
        let mut cover_residuals: BTreeMap<(usize, u32), Vec<FloatResidual>> = BTreeMap::new();
        append_certified_fallback(
            &chain,
            [(0, 0), (0, 1)],
            [false, false],
            &BTreeSet::new(),
            &mut next_run,
            &mut raw_arcs,
            &[],
            &BTreeMap::new(),
            &mut cover_residuals,
            &[],
            (FaceRef::new(0, 0), FaceRef::new(0, 1)),
            &mut record,
            &mut report,
            Policy::default_construction().tau_in,
            &mut FallbackIds::default(),
        );

        let after = crate::boolean::witness::snapshot();
        for what in [
            "vertex_second_identity",
            "cell_key_miss",
            "rebuild_certified",
            "slit_dropped",
            "rebuild_fallback",
            "certified_fallback",
        ] {
            assert!(
                witness_count(&after, "cover", what) > witness_count(&before, "cover", what),
                "the planted input fires cover.{what}: {after:?}"
            );
        }

        // Control: a clean cell with a complete coordinate map loses no seed and
        // does not fire the miss witness.
        let misses = witness_count(&after, "cover", "cell_key_miss");
        let clean = triangle_cell([10, 20, 30], P2Grade::FloatDecided);
        let mut complete = BTreeMap::new();
        for (index, coordinate) in clean.vertices().iter().enumerate() {
            complete.insert(bits3(*coordinate), index);
        }
        assert!(cell_vertex_key(&clean, &complete).is_some());
        let control = crate::boolean::witness::snapshot();
        assert_eq!(
            witness_count(&control, "cover", "cell_key_miss"),
            misses,
            "the control fires no cell key miss"
        );
    }

    /// A DCEL vertex with no canonical record fires the no-record witness and,
    /// when it lies on the authored boundary, the separate on-edge count. The
    /// chosen identity and coordinate are unchanged by the witness.
    #[test]
    fn a_canonical_fallback_on_the_boundary_is_named_not_silent() {
        let _guard = crate::boolean::witness::test_lock();
        crate::boolean::witness::reset();
        let coordinate = [0.25, 0.5, 0.75]; // H-3: unit-square fixture coordinate
        let mut bits_to_vertex = BTreeMap::new();
        bits_to_vertex.insert(bits3(coordinate), 3usize);
        let authored = BTreeMap::new();
        let canonical = BTreeMap::new();
        let (identity, point) = canonical_cell_identity(
            coordinate,
            0,
            &authored,
            &bits_to_vertex,
            &canonical,
            1,
            2,
            true,
        );
        assert_eq!(point, coordinate, "the witness changes no coordinate");
        assert_eq!(
            identity,
            local_vertex_identity(1, 2, 3),
            "the witness changes no id"
        );
        let snapshot = crate::boolean::witness::snapshot();
        assert_eq!(
            witness_count(&snapshot, "cover", "identity_fallback_no_record"),
            1
        );
        assert_eq!(
            witness_count(&snapshot, "cover", "local_on_authored_edge"),
            1
        );
        crate::boolean::witness::reset();
    }

    /// A coordinate with no DCEL vertex at all is the second fallback arm; it
    /// is named, but is not counted as a LOCAL id on an authored edge unless it
    /// really lies there.
    #[test]
    fn a_canonical_fallback_with_no_dcel_vertex_is_named() {
        let _guard = crate::boolean::witness::test_lock();
        crate::boolean::witness::reset();
        let coordinate = [0.25, 0.5, 0.75]; // H-3: unit-square fixture coordinate
        let bits_to_vertex = BTreeMap::new();
        let authored = BTreeMap::new();
        let canonical = BTreeMap::new();
        let (identity, _) = canonical_cell_identity(
            coordinate,
            0,
            &authored,
            &bits_to_vertex,
            &canonical,
            1,
            2,
            false,
        );
        assert!(identity >= LOCAL_ID_BASE && identity < SHARED_ID_BASE);
        let snapshot = crate::boolean::witness::snapshot();
        assert_eq!(
            witness_count(&snapshot, "cover", "identity_fallback_no_vertex"),
            1
        );
        assert_eq!(
            witness_count(&snapshot, "cover", "local_on_authored_edge"),
            0
        );
        crate::boolean::witness::reset();
    }

    /// A `find_dcel_vertex` miss returns `None` and records its margin instead
    /// of dropping the arc vertex silently.
    #[test]
    fn a_find_dcel_vertex_miss_records_a_margin() {
        let _guard = crate::boolean::witness::test_lock();
        crate::boolean::witness::reset();
        let vertices = vec![[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square fixture
        let miss = find_dcel_vertex(&vertices, [0.5, 0.5]); // H-3: midpoint
        assert!(miss.is_none(), "the midpoint is farther than POINT_TOL");
        let snapshot = crate::boolean::witness::snapshot();
        let record = snapshot
            .margins
            .get("cover.find_dcel_vertex")
            .expect("the miss records its tolerance margin");
        assert_eq!(record.decisions, 2, "both candidates are measured");
        crate::boolean::witness::reset();
    }

    /// Arc 143 and arc 144 of ladder/02 (leaf 3 face 314 against leaf 0 face
    /// 1526), face-314 polylines as traced. The partner-face polylines are not
    /// recorded, so the face-314 points stand in for both sides.
    fn ladder02_face314_arcs() -> Vec<super::super::float_trace::TraceArc> {
        let seed = |root| SeedId {
            edge_leaf: 3,
            edge_lo: 314,
            edge_hi: 315,
            other_leaf: 0,
            other_face: 1526,
            root,
        };
        let anchored: Vec<[f64; 2]> = vec![
            [9.823151165e-2, 0.0],
            [1.033315435e-1, 4.068768748e-4],
            [1.112838450e-1, 9.611148286e-4],
            [1.239061490e-1, 1.641929302e-3],
            [1.442898182e-1, 2.232919165e-3],
            [1.765164879e-1, 1.911213601e-3],
            [2.098248581e-1, 0.0],
        ];
        let retrace: Vec<[f64; 2]> = vec![
            [1.788148702e-1, 1.830406280e-3],
            [1.727000861e-1, 2.028507987e-3],
            [1.633808476e-1, 2.225990216e-3],
            [1.492705207e-1, 2.282980366e-3],
            [1.285624606e-1, 1.831970865e-3],
            [1.003664632e-1, 1.752340680e-4],
            [9.823151165e-2, 0.0],
        ];
        let arc = |points: Vec<[f64; 2]>, start, end| super::super::float_trace::TraceArc {
            pair: ((0, 1526), (3, 314)),
            left_points: points.clone(),
            right_points: points,
            start,
            end,
            closed: false,
            unmatched: false,
            stop: "partner_domain",
            eta: 0.0,
        };
        vec![
            arc(anchored, Some(seed(0)), Some(seed(1))),
            arc(retrace, None, Some(seed(0))),
        ]
    }

    #[test]
    fn an_interior_march_of_a_traced_open_curve_is_dropped() {
        let arcs = ladder02_face314_arcs();
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        let ratio = interior_retrace(1, &arcs[1], &arcs, &anchors)
            .expect("the interior re-trace of arc 143 is dropped");
        assert!(
            ratio < 1.0e-2,
            "chord sag ratio {ratio} is the measured ~9e-3"
        );
        assert!(
            interior_retrace(0, &arcs[0], &arcs, &anchors).is_none(),
            "the boundary-seeded arc is never dropped"
        );
    }

    #[test]
    fn an_interior_curve_off_the_anchored_arc_is_kept() {
        let mut arcs = ladder02_face314_arcs();
        // Same seeds, but the curve bulges 0.02 into the face: a distinct
        // branch through the shared seed, not a re-trace.
        let interior = &mut arcs[1];
        for point in interior
            .left_points
            .iter_mut()
            .chain(interior.right_points.iter_mut())
        {
            if point[1] > 0.0 {
                point[1] += 2.0e-2;
            }
        }
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        assert!(interior_retrace(1, &arcs[1], &arcs, &anchors).is_none());
    }

    #[test]
    fn an_interior_curve_ending_at_an_unused_seed_is_kept() {
        let mut arcs = ladder02_face314_arcs();
        arcs[1].end = Some(SeedId {
            edge_leaf: 3,
            edge_lo: 314,
            edge_hi: 315,
            other_leaf: 0,
            other_face: 1526,
            root: 7,
        });
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        assert!(interior_retrace(1, &arcs[1], &arcs, &anchors).is_none());
    }

    /// Three faces A, B, C of three operands meeting at one point. Each pair
    /// meets along one trace arc; each face sees the point as the crossing of
    /// its two arcs, offset per face as chord sag would offset it.
    fn three_face_arcs() -> BTreeMap<(usize, u32), Vec<FaceArc>> {
        let (a, b, c) = ((0usize, 0u32), (1usize, 0u32), (2usize, 0u32));
        let arc = |ordinal: usize, other: (usize, u32), points: Vec<[f64; 2]>| {
            let ids = (0..points.len())
                .map(|index| shared_arc_identity(ordinal as u64, index as u64))
                .collect();
            let canonical = points
                .iter()
                .map(|p| [p[0], p[1], ordinal as f64])
                .collect();
            FaceArc {
                points,
                ids,
                canonical,
                partner: Some(other.0),
                origin: Some((ordinal, other)),
                also: Vec::new(),
            }
        };
        let horizontal = |y: f64| vec![[0.0, y], [0.3, y], [0.6, y], [1.0, y]];
        let vertical = |x: f64| vec![[x, 0.0], [x, 0.3], [x, 0.7], [x, 1.0]];
        let mut out = BTreeMap::new();
        // k1 = Aâˆ©B (ordinal 1), k2 = Aâˆ©C (2), k3 = Bâˆ©C (3).
        out.insert(
            a,
            vec![arc(1, b, horizontal(0.5)), arc(2, c, vertical(0.45))],
        );
        out.insert(
            b,
            vec![arc(1, a, horizontal(0.5)), arc(3, c, vertical(0.47))],
        );
        out.insert(
            c,
            vec![arc(2, a, horizontal(0.5)), arc(3, b, vertical(0.55))],
        );
        out
    }

    #[test]
    fn a_triple_point_gets_one_shared_id_on_all_six_arc_copies() {
        let mut out = three_face_arcs();
        weld_triple_points(&mut out);
        let mut triple_ids = BTreeSet::new();
        let mut sequences: BTreeMap<usize, Vec<Vec<u64>>> = BTreeMap::new();
        for arcs in out.values() {
            for arc in arcs {
                let inserted: Vec<u64> = arc
                    .ids
                    .iter()
                    .copied()
                    .filter(|id| *id >= TRIPLE_POINT_BASE && *id < 0x7000_0000_0000_0000)
                    .collect();
                assert_eq!(inserted.len(), 1, "each arc copy carries the point once");
                triple_ids.extend(inserted);
                assert_eq!(arc.ids.len(), arc.points.len());
                assert_eq!(arc.canonical.len(), arc.points.len());
                let ordinal = arc.origin.expect("traced").0;
                sequences.entry(ordinal).or_default().push(arc.ids.clone());
            }
        }
        assert_eq!(triple_ids.len(), 1, "one point, one identity");
        assert!(crate::boolean::nassemble::is_shared_identity(
            *triple_ids.iter().next().expect("one id")
        ));
        for (ordinal, copies) in sequences {
            assert_eq!(copies.len(), 2);
            assert_eq!(copies[0], copies[1], "both copies of arc {ordinal} agree");
        }
    }

    #[test]
    fn a_two_point_chord_crossed_twice_gets_both_triple_points_in_order() {
        // An exact planar chord has one segment. Two other arcs cross it there,
        // at two different triple points (faces A, B with C and with D). Both
        // must be inserted, in order along the chord, on both copies. Before,
        // the second edit in one segment was skipped as a conflict, leaving a
        // slit (suspension_rear m025: 22 conflicts).
        let (a, b, c, d) = (
            (0usize, 0u32),
            (1usize, 0u32),
            (2usize, 0u32),
            (3usize, 0u32),
        );
        let arc = |ordinal: usize, other: (usize, u32), points: Vec<[f64; 2]>| {
            let ids = (0..points.len())
                .map(|index| shared_arc_identity(ordinal as u64, index as u64))
                .collect();
            let canonical = points
                .iter()
                .map(|p| [p[0], p[1], ordinal as f64])
                .collect();
            FaceArc {
                points,
                ids,
                canonical,
                partner: Some(other.0),
                origin: Some((ordinal, other)),
                also: Vec::new(),
            }
        };
        let chord = || vec![[0.0, 0.5], [1.0, 0.5]];
        let horizontal = || vec![[0.0, 0.5], [0.3, 0.5], [0.6, 0.5], [1.0, 0.5]];
        let vertical = |x: f64| vec![[x, 0.0], [x, 0.3], [x, 0.7], [x, 1.0]];
        let mut out = BTreeMap::new();
        // 1 = Aâˆ©B (the chord), 2 = Aâˆ©C, 3 = Bâˆ©C, 4 = Aâˆ©D, 5 = Bâˆ©D.
        out.insert(
            a,
            vec![
                arc(1, b, chord()),
                arc(2, c, vertical(0.3)),
                arc(4, d, vertical(0.7)),
            ],
        );
        out.insert(
            b,
            vec![
                arc(1, a, chord()),
                arc(3, c, vertical(0.3)),
                arc(5, d, vertical(0.7)),
            ],
        );
        out.insert(c, vec![arc(2, a, horizontal()), arc(3, b, vertical(0.5))]);
        out.insert(d, vec![arc(4, a, horizontal()), arc(5, b, vertical(0.5))]);
        weld_triple_points(&mut out);
        let chord_copies: Vec<&FaceArc> = out
            .values()
            .flatten()
            .filter(|arc| arc.origin.is_some_and(|origin| origin.0 == 1))
            .collect();
        assert_eq!(chord_copies.len(), 2);
        for copy in &chord_copies {
            assert_eq!(
                copy.points.len(),
                4,
                "both crossings inserted: {:?}",
                copy.points
            );
            assert_eq!(copy.ids.len(), 4);
            assert_eq!(copy.canonical.len(), 4);
            assert!(
                copy.points[1][0] < copy.points[2][0],
                "in order along the chord"
            );
            assert!(
                (copy.points[1][0] - 0.3).abs() < 1.0e-12
                    && (copy.points[2][0] - 0.7).abs() < 1.0e-12
            );
            assert!(copy.ids[1] >= TRIPLE_POINT_BASE && copy.ids[2] >= TRIPLE_POINT_BASE);
            assert_ne!(copy.ids[1], copy.ids[2]);
        }
        assert_eq!(
            chord_copies[0].ids, chord_copies[1].ids,
            "both copies agree"
        );
    }

    #[test]
    fn two_faces_crossing_at_different_triples_are_not_welded() {
        let mut out = three_face_arcs();
        // Face C's arcs now meet faces of a fourth operand: no shared triple.
        for arc in out.get_mut(&(2, 0)).expect("face C") {
            arc.origin = arc.origin.map(|(ordinal, _)| (ordinal + 10, (3, 0)));
        }
        weld_triple_points(&mut out);
        for arcs in out.values() {
            for arc in arcs {
                assert!(
                    arc.ids.iter().all(|id| *id < TRIPLE_POINT_BASE),
                    "no point is welded without a matching copy on another face"
                );
            }
        }
    }

    /// ladder/07 arcs 213 and 214 on L0f1108 x L8f37, as traced. Arc 214 runs
    /// seed (8, 38-87) -> seed (8, 37-86); arc 213 leaves seed (8, 37-86) back
    /// along it, misses the far seed by chord sag and overshoots leaf 8 face 37
    /// to u = 1.0096 unmatched.
    fn ladder07_retrace_arcs() -> Vec<super::super::float_trace::TraceArc> {
        let seed = |edge_lo, edge_hi| SeedId {
            edge_leaf: 8,
            edge_lo,
            edge_hi,
            other_leaf: 0,
            other_face: 1108,
            root: 0,
        };
        let arc = |left: Vec<[f64; 2]>, right: Vec<[f64; 2]>, start, end, unmatched| {
            super::super::float_trace::TraceArc {
                pair: ((0, 1108), (8, 37)),
                left_points: left,
                right_points: right,
                start,
                end,
                closed: false,
                unmatched,
                stop: if unmatched {
                    "left_domain"
                } else {
                    "partner_domain"
                },
                eta: 0.0,
            }
        };
        vec![
            arc(
                vec![
                    [0.8167911030567532, 0.0008238129579272151],
                    [0.8169158356800581, 0.0015791866663640245],
                    [0.8171043668488784, 0.0027121553909975477],
                    [0.8173903766830154, 0.00441140128308208],
                    [0.8178265889812745, 0.0069598020857480165],
                    [0.8184969942396482, 0.010781344182445998],
                    [0.8195384338080792, 0.016511255031366804],
                    [0.8209745280219397, 0.024052366390447725],
                    [0.8224828064947979, 0.03158834132048046],
                    [0.8240618476895175, 0.03911911926524394],
                    [0.8257102295822506, 0.04664464885877257],
                    [0.8274265301983585, 0.054164887727552645],
                    [0.8292093281095735, 0.06167980229026917],
                    [0.8310572028927884, 0.06918936755569954],
                    [0.8329687355512868, 0.07669356691933471],
                    [0.8349425088987604, 0.08419239195928821],
                    [0.8355207021621994, 0.08634513624474352],
                ],
                vec![
                    [1.0, 0.9239076362841177],
                    [0.9912120409613019, 0.9239291267493567],
                    [0.9780296782077601, 0.9239612829499202],
                    [0.9582551876917957, 0.9240093389057842],
                    [0.9285913492017989, 0.9240810233288063],
                    [0.8840909475474048, 0.9241876570428725],
                    [0.8173301766113269, 0.9243456188090818],
                    [0.729396892783768, 0.924550046156829],
                    [0.6414443811901646, 0.924750467669673],
                    [0.5534735251677518, 0.9249469638177193],
                    [0.4654850840516067, 0.9251396156742471],
                    [0.37747969495607886, 0.9253285048453779],
                    [0.28945787461037337, 0.9255137134025977],
                    [0.20142002124095662, 0.9256953238181727],
                    [0.11336641649194762, 0.9258734189034495],
                    [0.025297227376803646, 0.9260480817500831],
                    [0.0, 0.9260976239640183],
                ],
                Some(seed(38, 87)),
                Some(seed(37, 86)),
                false,
            ),
            arc(
                vec![
                    [0.8355207021615385, 0.08634513624471554],
                    [0.8353188216835264, 0.08559565192745175],
                    [0.8350171369123742, 0.08447132465671506],
                    [0.834567175065755, 0.08278460689310782],
                    [0.8338980360875025, 0.08025401961713688],
                    [0.8329074936804042, 0.07645698926876397],
                    [0.8314516668818813, 0.07075885661240389],
                    [0.8295903647219323, 0.06325041242778942],
                    [0.8277938426033922, 0.055736614792619044],
                    [0.8260635206844142, 0.048217486927653805],
                    [0.824400820219506, 0.04069306060130032],
                    [0.8228071631086057, 0.0331633763320251],
                    [0.8212839714079921, 0.02562848358904617],
                    [0.8198326668025199, 0.018088440990705577],
                    [0.8184546700387207, 0.010543316499831978],
                    [0.8171514003183563, 0.002993187615435762],
                    [0.8166559511060024, 2.8800718981334154e-16],
                ],
                vec![
                    [-1.8922497113608257e-12, 0.9260976239649412],
                    [0.008808041353712881, 0.926080405762062],
                    [0.022019812568922874, 0.9260545159318185],
                    [0.04183681560859113, 0.9260155399448656],
                    [0.07156085057199328, 0.9259567562873993],
                    [0.11614359883537559, 0.9258678551746828],
                    [0.18301028287669857, 0.9257328494292024],
                    [0.2710514464584537, 0.9255519808932742],
                    [0.3590766454238999, 0.9253675315049414],
                    [0.44708550608326425, 0.9251794187160519],
                    [0.5350775366427996, 0.9249875603660855],
                    [0.6230521253137508, 0.9247918747461507],
                    [0.7110085384663486, 0.9245922806658502],
                    [0.7989459188362855, 0.9243886975230191],
                    [0.8868632837931165, 0.9241810453762646],
                    [0.974759523678768, 0.9239692450202939],
                    [1.0095832681938692, 0.9238841518647971],
                ],
                Some(seed(37, 86)),
                None,
                true,
            ),
        ]
    }

    #[test]
    fn an_unmatched_march_back_along_a_traced_arc_is_dropped() {
        let arcs = ladder07_retrace_arcs();
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        let ratio =
            unmatched_retrace(1, &arcs[1], &arcs, &anchors).expect("arc 213 retraces arc 214");
        assert!(ratio < 1.0e-2, "measured chord ratio {ratio} (~1e-3)");
        assert!(unmatched_retrace(0, &arcs[0], &arcs, &anchors).is_none());
        // The existing absolute-bound rule misses it (the reason for this one).
        assert!(super::super::sliver_cell::retrace_drop(&arcs[1], &arcs, &anchors).is_none());
    }

    #[test]
    fn an_unmatched_arc_off_the_traced_curve_is_kept() {
        let mut arcs = ladder07_retrace_arcs();
        let shifted = &mut arcs[1];
        for point in shifted.left_points.iter_mut().skip(1) {
            point[0] -= 2.0e-2;
        }
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        assert!(unmatched_retrace(1, &arcs[1], &arcs, &anchors).is_none());
    }

    /// The track_rod shape: one curve on face (0,5) x (1,18) between seed A
    /// (leaf 1 edge 18-44) and seed B (leaf 1 edge 19-45), marched from each
    /// end; each march passes the other seed and overshoots unmatched.
    fn track_rod_like() -> (Vec<super::super::float_trace::TraceArc>, Vec<EdgeFaceSeed>) {
        let seed_id = |edge_lo, edge_hi| SeedId {
            edge_leaf: 1,
            edge_lo,
            edge_hi,
            other_leaf: 0,
            other_face: 5,
            root: 0,
        };
        let (a, b) = (seed_id(18, 44), seed_id(19, 45));
        let seed = |id: SeedId, left: [f64; 2], right: [f64; 2]| EdgeFaceSeed {
            id,
            tau: 0.0,
            model: [left[0], left[1], 0.0],
            uv_incident: vec![((1, 18), right)],
            uv_other: left,
            edge_side_gap: 0.0,
            broadphase_miss: false,
            other_crossed: true,
        };
        let line = |from: f64, to: f64, n: usize| -> Vec<[f64; 2]> {
            (0..n)
                .map(|i| {
                    let x = from + (to - from) * i as f64 / (n - 1) as f64;
                    [x, 0.44 - 0.14 * x]
                })
                .collect()
        };
        let arc = |left: Vec<[f64; 2]>, start| super::super::float_trace::TraceArc {
            pair: ((0, 5), (1, 18)),
            right_points: left.iter().map(|p| [p[0], 0.6 + 0.01 * p[0]]).collect(),
            left_points: left,
            start: Some(start),
            end: None,
            closed: false,
            unmatched: true,
            stop: "left_domain",
            eta: 0.0,
        };
        let on_line = |x: f64| [x, 0.44 - 0.14 * x];
        let right_of = |p: [f64; 2]| [p[0], 0.6 + 0.01 * p[0]];
        let seeds = vec![
            seed(a, on_line(0.035), right_of(on_line(0.035))),
            seed(b, on_line(0.9415), right_of(on_line(0.9415))),
        ];
        // Arc 4: A -> past B to u=1.0; arc 5: B -> past A to u=0.
        let arcs = vec![arc(line(0.035, 1.0, 9), a), arc(line(0.9415, 0.0, 9), b)];
        (arcs, seeds)
    }

    #[test]
    fn a_one_step_march_is_truncated_by_identity_not_by_segment_position() {
        // corner_fl m003 arc 369: a single march step from seed A overshoots a
        // triangle's diagonal and passes seed B at 64% of its only segment.
        // The old rule skipped the first segment (and arcs under 3 points) as
        // "the start or a coincident twin of it"; with the identity table that
        // is decided by identity, so B truncates the step, and a twin of A
        // (same class) does not.
        let (mut arcs, seeds) = track_rod_like();
        let (a, b) = (seeds[0].id, seeds[1].id);
        let step = |p: [f64; 2]| [p[0], 0.6 + 0.01 * p[0]];
        let left = vec![[0.035, 0.44 - 0.14 * 0.035], [1.0, 0.44 - 0.14 * 1.0]];
        arcs[0].right_points = left.iter().map(|p| step(*p)).collect();
        arcs[0].left_points = left;
        arcs.truncate(1);
        let old = truncate_unmatched_at_seeds(&arcs, &seeds, None);
        assert!(
            old[0].unmatched,
            "the segment rule cannot see a one-step overshoot"
        );
        let mut ids = BTreeMap::new();
        ids.insert(a, 1u64);
        ids.insert(b, 2u64);
        let new = truncate_unmatched_at_seeds(&arcs, &seeds, Some(&ids));
        assert_eq!(new[0].end, Some(b), "truncated at the seed it passes");
        assert!(!new[0].unmatched);
        assert_eq!(new[0].left_points.len(), 2);
        // B in A's class (a twin of the start): not a truncation point.
        ids.insert(b, 1u64);
        let twin = truncate_unmatched_at_seeds(&arcs, &seeds, Some(&ids));
        assert!(
            twin[0].unmatched,
            "a twin of the start is not where the arc ends"
        );
    }

    #[test]
    fn an_unmatched_march_is_truncated_at_the_seed_it_passes() {
        let (arcs, seeds) = track_rod_like();
        let out = truncate_unmatched_at_seeds(&arcs, &seeds, None);
        let (a, b) = (seeds[0].id, seeds[1].id);
        assert_eq!(out[0].end, Some(b), "arc A ends at seed B");
        assert_eq!(out[1].end, Some(a), "arc B ends at seed A");
        for arc in &out {
            assert!(!arc.unmatched);
            assert_eq!(arc.left_points.len(), arc.right_points.len());
        }
        assert_eq!(out[0].left_points.last().copied(), Some(seeds[1].uv_other));
        assert!(
            out[0].left_points.iter().all(|p| p[0] <= 0.9415 + 1.0e-12),
            "overshoot removed"
        );
    }

    /// steering_rack m005, leaf 0 face 56 x leaf 2 face 6 (dumped with
    /// LOOK_ARC_DUMP=167,168): arc 167 runs seed to seed; arc 168 starts on
    /// it with no seed and overshoots face 6 to v=1.013.
    fn steering_rack_arcs() -> Vec<super::super::float_trace::TraceArc> {
        use super::super::float_trace::{SeedId, TraceArc};
        let seed = |edge_leaf, edge_lo, edge_hi, other_leaf, other_face| SeedId {
            edge_leaf,
            edge_lo,
            edge_hi,
            other_leaf,
            other_face,
            root: 0,
        };
        let seeded = TraceArc {
            pair: ((0, 56), (2, 6)),
            left_points: vec![
                [0.5370851330336752, 0.0],
                [0.5403669403258765, 0.0195875278305032],
                [0.5452896619176731, 0.048968764420504185],
                [0.5526737682879203, 0.09304049513952793],
                [0.5637499818439327, 0.15914781162892144],
                [0.5803644238150485, 0.25830815655544376],
                [0.6052863609133183, 0.40704725440518436],
                [0.6299903381368152, 0.5544818976255197],
            ],
            right_points: vec![
                [0.16870164957295472, 0.9205123205228344],
                [0.1687186047625953, 0.9233202266778372],
                [0.16874404426803757, 0.9275320864007547],
                [0.16878221865819829, 0.9338498770889425],
                [0.16883951431642694, 0.9433265656059895],
                [0.1689255345601275, 0.9575416039763438],
                [0.1690547379355042, 0.9788641741339116],
                [0.169183015008235, 1.0],
            ],
            start: Some(seed(0, 40, 47, 2, 6)),
            end: Some(seed(2, 32, 33, 0, 56)),
            closed: false,
            unmatched: false,
            stop: "partner_domain",
            eta: 0.0,
        };
        let unseeded = TraceArc {
            pair: ((0, 56), (2, 6)),
            left_points: vec![
                [0.5833333333333334, 0.27602739400719034],
                [0.5866152208556594, 0.2956145064288106],
                [0.5915380628397445, 0.32499511965072225],
                [0.5989223499043976, 0.3690659147441058],
                [0.6099988347405779, 0.43517182650437264],
                [0.6266136841696657, 0.5343300614276875],
                [0.6451894995918159, 0.6451894995910042],
            ],
            right_points: vec![
                [0.1689409155352553, 0.9600817407937241],
                [0.16895792135078566, 0.9628896506392208],
                [0.1689834368271775, 0.9671015158992469],
                [0.16902172524582448, 0.9734193148961815],
                [0.16907919210800582, 0.9828960158832768],
                [0.1691654695218042, 0.997111072974352],
                [0.16926203866208678, 1.0130037200480475],
            ],
            start: None,
            end: None,
            closed: false,
            unmatched: true,
            stop: "left_domain",
            eta: 0.0,
        };
        vec![seeded, unseeded]
    }

    #[test]
    fn an_unseeded_march_along_a_seeded_arc_is_a_retrace() {
        let arcs = steering_rack_arcs();
        let ratio = unseeded_retrace(1, &arcs[1], &arcs).expect("arc 168 repeats arc 167");
        assert!(ratio <= INTERIOR_RETRACE_RATIO);
        assert_eq!(
            unseeded_retrace(0, &arcs[0], &arcs),
            None,
            "a seeded arc is never one"
        );
    }

    #[test]
    fn an_unseeded_march_off_the_seeded_arc_is_kept() {
        let mut arcs = steering_rack_arcs();
        for point in &mut arcs[1].right_points {
            point[1] -= 5.0e-2;
        }
        assert_eq!(unseeded_retrace(1, &arcs[1], &arcs), None);
    }

    /// drivetrain m000 arcs 10309 (out from seed 49:74-82 and back) and
    /// 10310 (from seed 50:0-5 to 49:74-82), pair 49:135 x 50:33.
    fn folded_arcs() -> Vec<super::super::float_trace::TraceArc> {
        use super::super::float_trace::{SeedId, TraceArc};
        let seed = |edge_leaf, edge_lo, edge_hi, other_leaf, other_face| SeedId {
            edge_leaf,
            edge_lo,
            edge_hi,
            other_leaf,
            other_face,
            root: 0,
        };
        let shared = seed(49, 74, 82, 50, 33);
        let folded = TraceArc {
            pair: ((49, 135), (50, 33)),
            left_points: vec![
                [0.18588235295256764, 0.18588235294318875],
                [0.6943813994501604, 0.28244623136908303],
                [0.18588235294142164, 0.18588235294142164],
            ],
            right_points: vec![
                [0.050776854988404695, 0.01974581425181477],
                [0.051406991687423416, 0.003507637597715708],
                [0.05077685498840955, 0.01974581425181013],
            ],
            start: Some(shared),
            end: Some(shared),
            closed: false,
            unmatched: false,
            stop: "left_domain",
            eta: 0.0,
        };
        let through = TraceArc {
            pair: ((49, 135), (50, 33)),
            left_points: vec![
                [0.7923245451688042, 0.3010734526930373],
                [0.30492871726526344, 0.20846742091541548],
                [0.18588235294142164, 0.18588235294142164],
            ],
            right_points: vec![
                [0.051543108643424936, 2.214030441185931e-14],
                [0.05091297194440837, 0.016238176654123557],
                [0.05077685498840955, 0.01974581425181013],
            ],
            start: Some(seed(50, 0, 5, 49, 135)),
            end: Some(shared),
            closed: false,
            unmatched: false,
            stop: "left_domain",
            eta: 0.0,
        };
        vec![folded, through]
    }

    #[test]
    fn a_march_folding_back_to_its_seed_is_a_retrace() {
        let arcs = folded_arcs();
        assert!(folded_retrace(0, &arcs[0], &arcs));
        assert!(!folded_retrace(1, &arcs[1], &arcs));
    }

    #[test]
    fn a_fold_alone_at_its_seed_or_a_point_contact_is_kept() {
        let arcs = folded_arcs();
        assert!(!folded_retrace(0, &arcs[0], &arcs[..1]));
        let mut point = arcs.clone();
        point[0].left_points.truncate(2);
        point[0].right_points.truncate(2);
        assert!(!folded_retrace(0, &point[0], &point));
    }

    /// A seeded arc on two faces, and an interior-start march ending at its
    /// end seed whose left polyline is shifted off it by `left` and right by
    /// `right` (in v, against segments 0.1 long).
    fn interior_retrace_pair(left: f64, right: f64) -> Vec<super::super::float_trace::TraceArc> {
        use super::super::float_trace::{SeedId, TraceArc};
        let seed = |edge_lo| SeedId {
            edge_leaf: 0,
            edge_lo,
            edge_hi: edge_lo + 1,
            other_leaf: 1,
            other_face: 2,
            root: 0,
        };
        let line = |from: usize, shift: f64| -> Vec<[f64; 2]> {
            (from..=10).map(|i| [0.1 * i as f64, 0.5 + shift]).collect()
        };
        let arc = |left_points, right_points, start, end| TraceArc {
            pair: ((0, 1), (1, 2)),
            left_points,
            right_points,
            start,
            end,
            closed: false,
            unmatched: false,
            stop: "left_domain",
            eta: 0.0,
        };
        vec![
            arc(line(0, 0.0), line(0, 0.0), Some(seed(1)), Some(seed(3))),
            arc(line(4, left), line(4, right), None, Some(seed(3))),
        ]
    }

    #[test]
    fn an_interior_retrace_on_one_face_is_one_curve() {
        let arcs = interior_retrace_pair(2.0e-2, 0.0);
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        assert!(
            interior_retrace(1, &arcs[1], &arcs, &anchors).is_some(),
            "coincident on the right face: the same curve, dropped"
        );
        let arcs = interior_retrace_pair(2.0e-2, 2.0e-2);
        let anchors = super::super::sliver_cell::seeded_anchors(&arcs);
        assert_eq!(
            interior_retrace(1, &arcs[1], &arcs, &anchors),
            None,
            "off on both faces: a different curve, kept"
        );
    }

    #[test]
    fn a_rounding_sized_march_from_a_seed_is_a_point_contact() {
        use super::super::float_trace::{SeedId, TraceArc};
        // corner_fl m007 arc 4429 (LOOK_ARC_DUMP): one 1e-9 step from the
        // seed, then off the partner face at that seed's corner.
        let start = SeedId {
            edge_leaf: 0,
            edge_lo: 4,
            edge_hi: 5,
            other_leaf: 2,
            other_face: 32,
            root: 0,
        };
        let stub = TraceArc {
            pair: ((0, 159), (2, 32)),
            left_points: vec![
                [1.0, 0.3151515151515116],
                [0.9999999989999999, 0.3151515150692993],
            ],
            right_points: vec![[1.1710687125407416e-13, 5.551115123125783e-17], [0.0, 0.0]],
            start: Some(start),
            end: None,
            closed: false,
            unmatched: true,
            stop: "partner_domain",
            eta: 0.0,
        };
        let mut long = stub.clone();
        long.left_points[1][0] -= 1.0e-3;
        let mut arcs = vec![stub, long];
        collapse_stub_marches(&mut arcs);
        assert_eq!(arcs[0].end, Some(start));
        assert!(!arcs[0].unmatched);
        assert_eq!(arcs[0].left_points[0], arcs[0].left_points[1]);
        assert_eq!(arcs[1].end, None, "a real step is a march, not a point");
    }

    #[test]
    fn a_seed_off_the_march_does_not_truncate_it() {
        let (arcs, mut seeds) = track_rod_like();
        seeds[1].uv_other[1] += 5.0e-2;
        let out = truncate_unmatched_at_seeds(&arcs, &seeds, None);
        assert!(
            out[0].unmatched && out[0].end.is_none(),
            "arc A keeps its unmatched end"
        );
    }
}
