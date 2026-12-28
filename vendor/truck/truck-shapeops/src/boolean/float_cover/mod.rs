#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! G-2: the float cover for crossed faces.
//!
//! R2's certified curve finder is a fixed seed grid; it cannot trace a real
//! transversal intersection that the grid misses. This module supplies the
//! upstream truck Boolean SSI as the float curve source: it converts each
//! authored rational patch to an exact truck NURBS surface (no fitting), meshes
//! both patches, runs the upstream `intersection_curves`,
//! and turns each refined polyline into face-parameter arcs. The certified
//! chain pieces override the float pieces where the pair carries Graph cells.
//!
//! Ends within `tau_in` of the face boundary are joined as `FloatDecided`
//! vertices with the distance recorded; an end farther away is an itemized
//! typed residual. The arcs then go through the TT-6 DCEL in float mode and
//! every bounded DCEL face lifts to a graded `RegularLeaf`.

use std::collections::{BTreeMap, BTreeSet};

use super::float_march::{march_intersection, MarchOutcome, MarchStop};
use super::geomap::{dist3, point_segment_distance};
use super::nary::{
    face_local_patch, face_patch_eval, CellSegment, CellSegmentSource, CertifiedTraceChain,
    ChainCell, FacePairContact, FaceRef, IntersectionCover, LeafSolid, PairOutcome, RegularLeaf,
    TraceFailure, CARRIER_LINK,
};
use super::nassemble::{
    local_vertex_identity, shared_arc_identity, shared_seed_identity, LOCAL_ID_BASE,
    SHARED_ARC_BASE, SHARED_ID_BASE,
};
use crate::face_arrangement::{
    assemble_float_owned, dcel_dup_id_total, lift_float_leaves, ArcDraft, FaceArrangementRefusal,
    POINT_TOL,
};
use truck_base::cgmath64::{InnerSpace, Point3, Vector4};
use truck_epistemics::P2Grade;
#[cfg(test)]
use truck_epistemics::Policy;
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
#[derive(Clone, Debug)]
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
    /// Shared-edge crossing stretches per face for retagging untouched base cells.
    pub(super) shared_edges: BTreeMap<(usize, u32), Vec<identity_table::SharedEdgeStretch>>,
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

// Sibling boolean modules brought into scope so submodules under `float_cover/`
// can continue referring to `super::<sibling>` cleanly.
use super::fast_surface::{SharedSurface, UvDomain};
use super::incidence::{same_point, same_point_cell};
use super::{
    coincidence, contact, diag, dlog, enclosure, float_trace, identity_census, identity_table,
    incidence, interact, membership, nary, nassemble, plane_consume, plane_overlay, provenance,
    realization, seed_uv, sliver_cell, support_audit, witness,
};

mod arc_postpass;
mod arrangement_snap;
mod diagnostics;
mod subdivision;
mod surface;
#[cfg(test)]
mod tests;
mod trace_reconcile;
mod trim_domain;

// Public API preserved identically from the original monolithic module.
pub use arrangement_snap::{float_cover, merge_float_cover, retag_restored_cell_shared_edges};
pub use diagnostics::{
    gm4_identity_audit, slit_chains, slit_dcel_vertices, Gm4FallbackHits, Gm4IdentityAudit,
    Gm4IdentityConflict, Gm4IdentityDrop, Gm4LocalIdCollision, Gm4RebuildFallback, Gm4Relabel,
    Gm4SeedGroup, Gm4SeedIdentity, Gm4SeedMember, Gm4SlitDrop, SlitChainObservation, SlitDcelEdge,
    SlitDcelVertex, SlitVertex, SLIT_ROWS,
};

// Crate-internal (`boolean`-level) API preserved identically.
pub(super) use arc_postpass::{affine_chart_uv, coplanar_face_pairs, side_param};
#[cfg(test)]
pub(super) use surface::quad_surface_from_corners;
pub(super) use surface::{authored_loop_uv, face_surface, net_surface};
pub(super) use trace_reconcile::{
    chart_edge_corners, distinct_arc_ends, seed_identities_with, snap_endpoint_to_side,
    SeedConformity,
};
pub(super) use trim_domain::{
    face_trim, in_trim_polygon, point_segment_gap_uv, trim_side, FaceArc, FaceTrim, TrimSide,
    NO_INTERIOR_SPLIT,
};

// Internal cross-submodule re-exports (private to `float_cover` and its submodules).
use arc_postpass::*;
use arrangement_snap::*;
use surface::*;
use trace_reconcile::*;
use trim_domain::*;
