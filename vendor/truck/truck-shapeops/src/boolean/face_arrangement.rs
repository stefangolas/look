#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! TT-6: the certified planar face arrangement.
//!
//! The A3.3 transfer turns the landed four-parameter cover of one face pair
//! into a certified planar arrangement over the left face's parameter square:
//! the certified Graph cells project to arcs, their pairwise projected
//! meetings are decided by the A3.1 producer, each arc segment carries the
//! A3.2 injectivity-or-fold certificate, the typed-unresolved leaves become
//! excised holes with their landed [`ResidueCause`] labels, and the whole
//! picture is closed into a half-edge DCEL.
//!
//! This module is the producer side. The independent five-stage accept/refuse
//! decision lives in [`crate::boolean::cert_check`]; nothing here may be
//! consumed without that verdict.

use std::cmp::Ordering;

use truck_base::evidence::Budget;
use truck_certified::formal::exact::CertifiedSign;
use truck_certified::indirect_geom::{
    compare_coord_2d, dot_sign_2d, orient2d_direct, point_in_polygon_explicit,
    point_on_segment_explicit, IndirectPoint2, PointInPolygon,
};
use truck_epistemics::P2Grade;

use crate::boolean::arrangement::exclusion::{
    census_pair, CensusRefusal, PairCensus, ResidueCause,
};
use crate::boolean::arrangement::Point2;
use crate::boolean::nary::carrier_bspline::PairExclusionSystem;
use crate::boolean::nary::{
    CellSegment, CellSegmentSource, CellSide, CertifiedTraceChain, ChainCell, ExcludedLeaf,
    ExhaustivenessTier, FaceIncidencePair, FaceRef, IntersectionCover, LeafKind, LeafSolid,
    RegularChart, RegularLeaf, TraceFailure, UniquenessWitness,
};

/// The TT-5 budget at which the recorded smallest pair's partition is read.
pub const REAL_PAIR_SUBDIVISIONS: u32 = 8_192;

/// The TT-5 depth cap of the recorded smallest pair's exclusion drive.
pub const REAL_PAIR_DEPTH: u32 = 64;

/// The canonical point-merge tolerance of the arrangement's vertex set.
pub const POINT_TOL: f64 = 1.0e-12;

/// The x window outside which a point is certainly farther than ten
/// POINT_TOL from another (twenty, so rounding of the window bound cannot
/// misbin a margin).
const FAR_WINDOW: f64 = 20.0 * POINT_TOL;

/// The process-wide count of split values that bridge two vertex clusters (H3).
static DCEL_CHAINED_TOTAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Per-step wall time of `assemble_rows` (ns): crossings, dcel, preimages and
/// signatures, rest. Read by the face_arrangements timing line.
pub(crate) static ASSEMBLE_STEP_NS: [std::sync::atomic::AtomicU64; 4] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

/// Per-section wall time of `build_dcel_with` (ns): segments and splits,
/// canonical points, edges and cycles, faces and seeds, holes.
pub(crate) static DCEL_STEP_NS: [std::sync::atomic::AtomicU64; 5] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

/// Sub-sections of the DCEL's segments-and-splits step (ns): ring and
/// segments, ring-end inserts, candidate pairs, intersections, merge; and the
/// number of candidate pairs tested (diagnostic, LOOK_TABLE_TIMING).
pub(crate) static DCEL_SPLIT_NS: [std::sync::atomic::AtomicU64; 7] = [
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
    std::sync::atomic::AtomicU64::new(0),
];

fn split_lap(index: usize, clock: &mut std::time::Instant) {
    let now = std::time::Instant::now();
    DCEL_SPLIT_NS[index].fetch_add(
        now.duration_since(*clock).as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    *clock = now;
}

fn add_step(step: usize, started: std::time::Instant) {
    ASSEMBLE_STEP_NS[step].fetch_add(
        started.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
}

/// The process-wide count of identities that occur as more than one DCEL vertex.
static DCEL_DUP_ID_TOTAL: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The process-wide chained-value total recorded by [`build_dcel`]'s clustering.
pub(super) fn dcel_chained_total() -> usize {
    DCEL_CHAINED_TOTAL.load(std::sync::atomic::Ordering::Relaxed)
}

/// The process-wide duplicate-identity total recorded by [`build_dcel`].
pub(super) fn dcel_dup_id_total() -> usize {
    DCEL_DUP_ID_TOTAL.load(std::sync::atomic::Ordering::Relaxed)
}

/// Why the TT-6 producer could not assemble its input.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceArrangementRefusal {
    /// The pair's authored seam patches do not build the exclusion oracle.
    MissingCarrier,
    /// The landed census / partition driver refused.
    Census(CensusRefusal),
    /// The declared domain is not a finite ordered square.
    EmptyDomain,
    /// A Graph run projects to a single point in both face parameters.
    DegenerateArc {
        /// The maximal-chain run index.
        run: usize,
    },
    /// A regular arc segment carries a vanishing projected chart. This is the
    /// pre-registered THEORY-LEVEL sounding row: it contradicts A3.2.1.
    VanishingChart {
        /// The arc index.
        arc: usize,
        /// The segment index inside the arc.
        segment: usize,
    },
    /// A Graph preimage of the landed partition could not be matched to a
    /// chain cell.
    MissingGraphPreimage {
        /// The chart index the partition Graph cell names.
        chart: usize,
    },
    /// A per-pair certificate disagrees with the incidence row the merge was
    /// given (the merged cover would name a different pair).
    MergedInconsistent,
}

impl FaceArrangementRefusal {
    /// The stable machine slug.
    pub const fn code(&self) -> &'static str {
        match self {
            FaceArrangementRefusal::MissingCarrier => "missing_carrier",
            FaceArrangementRefusal::Census(_) => "census_refused",
            FaceArrangementRefusal::EmptyDomain => "empty_domain",
            FaceArrangementRefusal::DegenerateArc { .. } => "degenerate_arc",
            FaceArrangementRefusal::VanishingChart { .. } => "vanishing_chart",
            FaceArrangementRefusal::MissingGraphPreimage { .. } => "missing_graph_preimage",
            FaceArrangementRefusal::MergedInconsistent => "merged_inconsistent",
        }
    }
}

/// Runs the landed Stage-A1 drive + A2 partition over one certified pair at
/// the TT-6 budget. This is the L1 input to the planar arrangement; the
/// returned cover is the exact 4D picture the transfer consumes.
pub fn census_real_pair(
    leaves: &[LeafSolid],
    chain: &CertifiedTraceChain,
    pair: FaceIncidencePair,
    subdivisions: u32,
) -> Result<PairCensus, FaceArrangementRefusal> {
    let system = PairExclusionSystem::from_leaves(leaves, pair)
        .map_err(|_| FaceArrangementRefusal::MissingCarrier)?;
    let mut budget = Budget::new(subdivisions, 0, REAL_PAIR_DEPTH);
    census_pair([[0.0, 1.0]; 4], chain, &system, &mut budget)
        .map_err(FaceArrangementRefusal::Census)
}

/// One projected row of the landed 4D cover.
#[derive(Clone, Debug, PartialEq)]
pub struct FacePreimage {
    /// The cover leaf index in the landed partition record.
    pub leaf: usize,
    /// The leaf kind.
    pub kind: LeafKind,
    /// The exact 4D cover cell `(u, v, s, t)`.
    pub cell: [[f64; 2]; 4],
    /// The projected face-domain box `(u, v)`.
    pub projected: [[f64; 2]; 2],
}

/// The A3.2 verdict of one projected arc segment.
#[derive(Clone, Debug, PartialEq)]
pub enum InjectivityCertificate {
    /// The projected tangent is certified away from zero: a positive projected
    /// minor over the segment.
    Immersion {
        /// The certified positive minor.
        minor: f64,
    },
    /// A certified scalar fold: the projection turns a ray back on itself.
    Fold {
        /// The turn axis (`0` or `1`).
        axis: u8,
        /// The incident germ count at the fold.
        valence: u8,
        /// Whether the two rays are antipodal.
        antipodal: bool,
        /// The F2 continuation permutation parity.
        continuation_parity: bool,
    },
    /// The producer could not certify the segment.
    Unresolved {
        /// The typed reason.
        detail: String,
    },
}

/// One projected arc segment with its A3.2 certificate.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcSegmentCertificate {
    /// The segment's start point.
    pub from: Point2,
    /// The segment's end point.
    pub to: Point2,
    /// The A3.2 verdict.
    pub injectivity: InjectivityCertificate,
}

/// One projected Graph-cell run (one maximal chain).
#[derive(Clone, Debug, PartialEq)]
pub struct ArcCertificate {
    /// The arc's index in the arrangement.
    pub index: usize,
    /// The source maximal-chain run index.
    pub run: usize,
    /// The Graph preimage rows this arc aggregates.
    pub preimages: Vec<usize>,
    /// The projected polyline.
    pub vertices: Vec<Point2>,
    /// @rep(entity=Arc, form=vertex_identities, role=authoritative)
    /// The cross-operand identity of each polyline vertex, when the producer
    /// carries one. Empty when the arc has no identity record.
    pub ids: Vec<u64>,
    /// The per-segment A3.2 certificates.
    pub segments: Vec<ArcSegmentCertificate>,
    /// The union projected footprint `[lo, hi]`.
    pub footprint: [[f64; 2]; 2],
    /// The certified projected tube radius.
    pub tube_radius: f64,
    /// Whether crossing the arc flips the material-side signature.
    pub flip: bool,
    /// The certified scalar fold, when the arc is a fold.
    pub fold: Option<(u8, u8, bool, bool)>,
}

/// The A3.1 verdict at one projected meeting of two arcs.
#[derive(Clone, Debug, PartialEq)]
pub enum CrossingVerdict {
    /// One 4D branch projects to the point: no planar crossing exists.
    GenuineIncidence {
        /// The unique Graph preimage.
        preimage: usize,
    },
    /// Two separated 4D preimages project to the point: a true DoublePoint.
    DoublePoint {
        /// The two separated Graph preimages.
        preimages: [usize; 2],
    },
    /// The producer could not classify the meeting.
    Unresolved {
        /// The typed reason.
        detail: String,
    },
}

/// One A3.1 projected crossing certificate.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossingCertificate {
    /// The projected crossing point.
    pub point: Point2,
    /// The two arcs that meet.
    pub arcs: [usize; 2],
    /// The A3.1 verdict.
    pub verdict: CrossingVerdict,
    /// The certified incident real germs at the junction.
    pub branch_count: usize,
    /// The certified cyclic order (ray angles, ascending).
    pub cyclic_order: Vec<f64>,
}

/// One excised planar region: a TypedU leaf's projected rectangle.
#[derive(Clone, Debug, PartialEq)]
pub struct ExcisedHole {
    /// The TypedU preimage row.
    pub preimage: usize,
    /// The projected rectangle `[lo, hi]`.
    pub projected: [[f64; 2]; 2],
    /// The landed TT-5 residue cause.
    pub cause: ResidueCause,
}

/// An arc wholly inside the unresolved region, carried with its cause.
#[derive(Clone, Debug, PartialEq)]
pub struct ExcisedArc {
    /// The arc index.
    pub arc: usize,
    /// The cause inherited from the covering hole.
    pub cause: ResidueCause,
}

/// One DCEL edge: an undirected planar piece with its two incident faces.
#[derive(Clone, Debug, PartialEq)]
pub struct DcelEdge {
    /// The tail vertex.
    pub from: usize,
    /// The head vertex.
    pub to: usize,
    /// The owning arc, when the edge is a projected trace piece.
    pub arc: Option<usize>,
    /// Every other arc that landed on this edge. Each is the same curve
    /// produced against another leaf, so crossing the edge crosses those
    /// leaves too.
    pub also_arcs: Vec<usize>,
    /// Exact `(arc, segment)` pairs for every additional arc segment that
    /// landed on this edge (including distinct segments of the same or other
    /// arcs), so per-segment crossing sets never bleed across unrelated segments.
    pub(crate) also_segments: Vec<(usize, usize)>,
    /// The segment index inside the arc (`usize::MAX` for a boundary bridge).
    pub segment: usize,
    /// The face to the left of the forward dart.
    pub left_face: usize,
    /// The face to the left of the reverse dart.
    pub right_face: usize,
}

/// One DCEL face cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct DcelFace {
    /// The closed vertex-index cycle.
    pub cycle: Vec<usize>,
    /// A certified interior seed (the unbounded face uses an exterior seed).
    pub seed: Point2,
    /// Whether the cycle is a bounded face.
    pub bounded: bool,
    /// The material-side signature.
    pub signature: u8,
    /// The 4D preimage rows naming this 2D cell.
    pub preimages: Vec<usize>,
    /// Inner boundary cycles: closed arc rings lying inside this face that
    /// touch neither its outer cycle nor the domain boundary (a hole).
    pub holes: Vec<Vec<usize>>,
}

/// The planar half-edge DCEL.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanarDcel {
    /// The canonical vertex set.
    pub vertices: Vec<Point2>,
    /// The undirected edges with their incident faces.
    pub edges: Vec<DcelEdge>,
    /// The face cycles (bounded first in traversal order, then the unbounded).
    pub faces: Vec<DcelFace>,
}

/// The accepted-artifact candidate: the complete planar picture plus the
/// excised accounting. It is only authoritative after
/// [`check_face_arrangement`](crate::boolean::cert_check::check_face_arrangement).
#[derive(Clone, Debug, PartialEq)]
pub struct FaceArrangementCertificate {
    /// The face-domain square `[lo, hi]`.
    pub domain: [Point2; 2],
    /// The closed outer boundary ring the DCEL was built on: the face's trim
    /// polygon, or the four corners of `domain` ([`boundary_ring`]).
    pub boundary: Vec<Point2>,
    /// The other leaf of each arc's producing pair, by arc index (empty when
    /// the producer does not record it). A trace 1-cell takes its partner
    /// from the arc that made it, never from its end vertices' identities.
    pub arc_partners: Vec<Option<usize>>,
    /// Additional crossed leaves per `(arc_index, segment_index)`, inherited
    /// structurally by every split DCEL edge derived from that arc segment.
    pub arc_also: Vec<Vec<crate::boolean::nary::LeafSet>>,
    /// The projected rows of the landed 4D cover.
    pub preimages: Vec<FacePreimage>,
    /// The projected intersection arcs.
    pub arcs: Vec<ArcCertificate>,
    /// The A3.1 projected crossings.
    pub crossings: Vec<CrossingCertificate>,
    /// The closed planar DCEL.
    pub dcel: PlanarDcel,
    /// The excised unresolved regions.
    pub holes: Vec<ExcisedHole>,
    /// The arcs wholly inside the unresolved region.
    pub excised_arcs: Vec<ExcisedArc>,
    /// The face-incidence pair the seam names.
    pub incidence: Option<FaceIncidencePair>,
    /// The R3-split IntersectionCover seam values, when emitted.
    pub cover: Option<IntersectionCover>,
    /// Whether the hole projections cover the whole face domain.
    pub domain_covered_by_holes: bool,
    /// The measured area of the hole union.
    pub hole_area: f64,
    /// Bounded DCEL faces whose seed is outside every hole.
    pub certified_face_count: usize,
    /// Bounded DCEL faces whose seed is inside a hole.
    pub hole_face_count: usize,
    /// Dual-graph signature conflicts seen by the producer.
    pub sign_conflicts: usize,
}

impl FaceArrangementCertificate {
    /// Authority A1: unified crossing set $\delta(e)$ for one DCEL edge on
    /// `owner_leaf`'s face. Non-trace edges (`edge.arc.is_none()`) never carry
    /// crossings.
    pub fn edge_crossing_set(
        &self,
        edge: &DcelEdge,
        owner_leaf: usize,
    ) -> crate::boolean::nary::LeafSet {
        let Some(arc_idx) = edge.arc else {
            return crate::boolean::nary::LeafSet::new();
        };
        let mut set = crate::boolean::nary::LeafSet::new();
        if let Some(pair) = self.incidence {
            let partner = if pair.left().leaf() == owner_leaf {
                pair.right().leaf()
            } else {
                pair.left().leaf()
            };
            set.insert(partner);
        }
        let add_arc_seg =
            |target: &mut crate::boolean::nary::LeafSet, a_idx: usize, s_idx: usize| {
                if let Some(Some(partner)) = self.arc_partners.get(a_idx) {
                    target.insert(*partner);
                }
                if let Some(seg_also) = self.arc_also.get(a_idx).and_then(|segs| segs.get(s_idx)) {
                    target.union_with(seg_also);
                }
            };
        add_arc_seg(&mut set, arc_idx, edge.segment);
        if !edge.also_segments.is_empty() {
            for &(other_arc, other_seg) in &edge.also_segments {
                add_arc_seg(&mut set, other_arc, other_seg);
            }
        } else {
            for &other_arc in &edge.also_arcs {
                if let Some(Some(partner)) = self.arc_partners.get(other_arc) {
                    set.insert(*partner);
                }
                if let Some(segs) = self.arc_also.get(other_arc) {
                    for seg_also in segs {
                        set.union_with(seg_also);
                    }
                }
            }
        }
        set.remove(owner_leaf);
        set
    }

    /// The deterministic structural record. Two independent builds of the same
    /// input render this string bit-for-bit identically (L5).
    pub fn record(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "domain={:?} preimages={} arcs={} crossings={} vertices={} edges={} faces={} holes={} excised_arcs={} covered={} hole_area={:.17e} certified_faces={} hole_faces={} sign_conflicts={}\n",
            self.domain,
            self.preimages.len(),
            self.arcs.len(),
            self.crossings.len(),
            self.dcel.vertices.len(),
            self.dcel.edges.len(),
            self.dcel.faces.len(),
            self.holes.len(),
            self.excised_arcs.len(),
            self.domain_covered_by_holes,
            self.hole_area,
            self.certified_face_count,
            self.hole_face_count,
            self.sign_conflicts
        ));
        for preimage in &self.preimages {
            out.push_str(&format!(
                "preimage leaf={} kind={} cell={:?} projected={:?}\n",
                preimage.leaf,
                preimage.kind.label(),
                preimage.cell,
                preimage.projected
            ));
        }
        for arc in &self.arcs {
            out.push_str(&format!(
                "arc={} run={} preimages={:?} vertices={:?} footprint={:?} tube={:.17e} flip={} fold={:?}\n",
                arc.index,
                arc.run,
                arc.preimages,
                arc.vertices,
                arc.footprint,
                arc.tube_radius,
                arc.flip,
                arc.fold
            ));
            for segment in &arc.segments {
                out.push_str(&format!(
                    "segment {:?}->{:?} {:?}\n",
                    segment.from, segment.to, segment.injectivity
                ));
            }
        }
        for crossing in &self.crossings {
            out.push_str(&format!(
                "crossing point={:?} arcs={:?} verdict={:?} branches={} order={:?}\n",
                crossing.point,
                crossing.arcs,
                crossing.verdict,
                crossing.branch_count,
                crossing.cyclic_order
            ));
        }
        for hole in &self.holes {
            out.push_str(&format!(
                "hole preimage={} projected={:?} cause={}\n",
                hole.preimage,
                hole.projected,
                hole.cause.label()
            ));
        }
        for excised in &self.excised_arcs {
            out.push_str(&format!(
                "excised_arc={} cause={}\n",
                excised.arc,
                excised.cause.label()
            ));
        }
        for (index, face) in self.dcel.faces.iter().enumerate() {
            out.push_str(&format!(
                "face={} bounded={} cycle={:?} seed={:?} signature={} preimages={:?}\n",
                index, face.bounded, face.cycle, face.seed, face.signature, face.preimages
            ));
        }
        out
    }

    /// The stable content fingerprint of [`Self::record`].
    pub fn fingerprint(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in self.record().bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
        hash
    }

    /// The point classification of the accepted picture: explicitly unresolved
    /// inside a carried hole, a certified material-side signature elsewhere in
    /// the face domain.
    pub fn classify_point(&self, point: Point2) -> PointClassification {
        if let Some(hole) = self
            .holes
            .iter()
            .find(|hole| point_in_box(point, hole.projected))
        {
            return PointClassification::Unresolved { cause: hole.cause };
        }
        for face in self.dcel.faces.iter().filter(|face| face.bounded) {
            let polygon = cycle_points(&face.cycle, &self.dcel.vertices);
            let in_hole = face
                .holes
                .iter()
                .any(|hole| point_in_polygon(point, &cycle_points(hole, &self.dcel.vertices)));
            if point_in_polygon(point, &polygon) && !in_hole {
                return PointClassification::Certified {
                    signature: face.signature,
                };
            }
        }
        PointClassification::Unresolved {
            cause: ResidueCause::Boundary,
        }
    }

    /// Emits the R3-split seam values from the accepted arrangement: every
    /// excised hole and excised arc becomes an excluded leaf with its witness,
    /// the face-incidence pair is carried, and the tier is `Complete` only when
    /// nothing is excised and no certified face needs clipped geometry.
    /// Regular leaves require the clipped R3 geometry and are never fabricated
    /// here, so a certified face keeps the producer seam `Incomplete` rather
    /// than silently emitting an empty complete cover.
    pub fn emit_intersection_cover(&self) -> IntersectionCover {
        let Some(pair) = self.incidence else {
            return IntersectionCover::default();
        };
        let left = pair.left();
        let mut excluded = Vec::new();
        for (index, hole) in self.holes.iter().enumerate() {
            excluded.push(ExcludedLeaf::new(
                left.leaf(),
                left.face(),
                TraceFailure::new(
                    "TT-6",
                    format!(
                        "excised hole {index}: cause={} projected={:?}",
                        hole.cause.label(),
                        hole.projected
                    ),
                ),
            ));
        }
        for excised in &self.excised_arcs {
            excluded.push(ExcludedLeaf::new(
                left.leaf(),
                left.face(),
                TraceFailure::new(
                    "TT-6",
                    format!(
                        "excised arc {}: cause={}",
                        excised.arc,
                        excised.cause.label()
                    ),
                ),
            ));
        }
        let tier = if excluded.is_empty() && self.certified_face_count == 0 {
            ExhaustivenessTier::Complete
        } else {
            ExhaustivenessTier::Incomplete
        };
        IntersectionCover::from_parts(Vec::new(), excluded, vec![pair], tier)
    }

    /// Emits the graded R3 seam values (G-1). The excised holes are resolved as
    /// the band the five-stage checker accepted: each becomes an excluded cell
    /// carrying a `FloatDecided` grade, so R3 can proceed over the gap. Excised
    /// arcs with no band cell stay ungraded (the honest G-2 remainder). The
    /// certified seam values are unchanged; a graded cover is never `Complete`.
    pub fn emit_graded_intersection_cover(&self) -> IntersectionCover {
        let Some(pair) = self.incidence else {
            return IntersectionCover::default();
        };
        let left = pair.left();
        let mut excluded = Vec::new();
        for (index, hole) in self.holes.iter().enumerate() {
            let witness = TraceFailure::new(
                "TT-6",
                format!(
                    "excised hole {index}: cause={} projected={:?}",
                    hole.cause.label(),
                    hole.projected
                ),
            );
            match ExcludedLeaf::graded(
                left.leaf(),
                left.face(),
                witness.clone(),
                P2Grade::FloatDecided,
            ) {
                Some(cell) => excluded.push(cell),
                None => excluded.push(ExcludedLeaf::new(left.leaf(), left.face(), witness)),
            }
        }
        for excised in &self.excised_arcs {
            excluded.push(ExcludedLeaf::new(
                left.leaf(),
                left.face(),
                TraceFailure::new(
                    "TT-6",
                    format!(
                        "excised arc {}: cause={}",
                        excised.arc,
                        excised.cause.label()
                    ),
                ),
            ));
        }
        let tier = if excluded.is_empty() && self.certified_face_count == 0 {
            ExhaustivenessTier::Complete
        } else {
            ExhaustivenessTier::Incomplete
        };
        IntersectionCover::from_parts(Vec::new(), excluded, vec![pair], tier)
    }
}

/// The per-pair budget ladder, in escalation order (TT-6.1 A). Every rung is
/// an ordinary landed `census_real_pair` run; the ladder itself adds no budget
/// pin and no global spend.
pub const LADDER_BUDGETS: [u32; 4] = [256, 1_024, 4_096, 8_192];

/// The residue measure share at or below which a ladder rung's residue is
/// *excised-acceptable*: the unresolved sub-domain is a thin band that the
/// arrangement carries as holes with their cause labels. It is never promoted
/// to regular geometry; the threshold only says the ladder no longer needs to
/// escalate.
pub const EXCISED_ACCEPTABLE_RHO_F: f64 = 1.0e-11;

/// One rung of a per-pair budget ladder: the checked census at one budget and
/// its verdict.
#[derive(Clone, Debug, PartialEq)]
pub struct LadderRung {
    budget: u32,
    census: PairCensus,
    complete: bool,
    excised_acceptable: bool,
}

impl LadderRung {
    /// The subdivision budget this rung ran at.
    pub const fn budget(&self) -> u32 {
        self.budget
    }

    /// The checked census of this rung.
    pub const fn census(&self) -> &PairCensus {
        &self.census
    }

    /// Whether the pair's cover is a completeness identity at this budget.
    pub const fn complete(&self) -> bool {
        self.complete
    }

    /// Whether the remaining residue is a thin, cause-labelled excised band.
    pub const fn excised_acceptable(&self) -> bool {
        self.excised_acceptable
    }

    /// The stable rung verdict label.
    pub const fn verdict(&self) -> &'static str {
        if self.complete {
            "complete"
        } else if self.excised_acceptable {
            "excised-acceptable"
        } else {
            "residual"
        }
    }
}

/// The per-pair budget ladder: the rungs actually run and the selected rung
/// (the first complete-or-excised-acceptable one, else the last honest row).
#[derive(Clone, Debug, PartialEq)]
pub struct PairLadder {
    rungs: Vec<LadderRung>,
    selected: usize,
}

impl PairLadder {
    /// Every rung in escalation order.
    pub fn rungs(&self) -> &[LadderRung] {
        &self.rungs
    }

    /// The selected rung.
    pub fn selected(&self) -> Option<&LadderRung> {
        self.rungs.get(self.selected)
    }

    /// The selected census, when the ladder ran at least one rung.
    pub fn selected_census(&self) -> Option<&PairCensus> {
        self.selected().map(LadderRung::census)
    }

    /// The deterministic per-pair ladder summary (the L1 observable).
    pub fn summary_line(&self) -> String {
        let rungs = self
            .rungs
            .iter()
            .map(|rung| {
                format!(
                    "{}:{}:rho_f={:.3e}:{}{}{}{}",
                    rung.budget,
                    rung.verdict(),
                    rung.census.rho_f(),
                    rung.census.residue_count(ResidueCause::NearTangency),
                    rung.census.residue_count(ResidueCause::Boundary),
                    rung.census.residue_count(ResidueCause::Budget),
                    rung.census.residue_count(ResidueCause::Undecomposed),
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        format!(
            "TT-6 ladder: rungs={} selected={} [{}]",
            self.rungs.len(),
            self.selected()
                .map(LadderRung::budget)
                .map(|budget| budget.to_string())
                .unwrap_or_else(|| "none".to_string()),
            rungs
        )
    }
}

/// Resolves one certified pair's budget ladder (TT-6.1 A): escalate through
/// [`LADDER_BUDGETS`] until the cover is complete or the residue is a thin
/// cause-labelled excised band, and otherwise keep the last honest rung.
pub fn ladder_real_pair(
    leaves: &[LeafSolid],
    chain: &CertifiedTraceChain,
    pair: FaceIncidencePair,
) -> Result<PairLadder, FaceArrangementRefusal> {
    let mut rungs = Vec::new();
    let mut selected = None;
    for budget in LADDER_BUDGETS {
        let census = census_real_pair(leaves, chain, pair, budget)?;
        let complete = census.is_complete();
        let excised_acceptable = census.rho_f() <= EXCISED_ACCEPTABLE_RHO_F
            && census.residue_count(ResidueCause::NearTangency) == 0
            && census.residue_count(ResidueCause::Undecomposed) == 0;
        let stop = complete || excised_acceptable;
        rungs.push(LadderRung {
            budget,
            census,
            complete,
            excised_acceptable,
        });
        if stop {
            selected = Some(rungs.len() - 1);
            break;
        }
    }
    let selected = selected.unwrap_or_else(|| rungs.len().saturating_sub(1));
    Ok(PairLadder { rungs, selected })
}

/// One certified trim segment of a lifted regular leaf, with its exact DCEL
/// provenance. The `(from_uv, to_uv)` pair is the face-parameter trace; the
/// `dcel_edge` names the half-edge run the trim loop was lifted from.
#[derive(Clone, Debug, PartialEq)]
pub struct TrimProvenance {
    /// The DCEL edge the segment traces.
    pub dcel_edge: usize,
    /// The DCEL tail vertex.
    pub from: usize,
    /// The DCEL head vertex.
    pub to: usize,
    /// The tail's face parameter.
    pub from_uv: Point2,
    /// The head's face parameter.
    pub to_uv: Point2,
}

/// One lifted regular leaf: the R3 cell plus the DCEL trim-loop provenance it
/// was lifted from. The producer only lifts faces the accepted arrangement
/// certifies; it never invents a loop.
#[derive(Clone, Debug, PartialEq)]
pub struct ClippedRegularLeaf {
    /// The R3 regular cell (clipped geometry on the owning patch).
    pub cell: RegularLeaf,
    /// The accepted DCEL face the trim loop came from.
    pub dcel_face: usize,
    /// The closed trim-loop provenance, in loop order.
    pub trim: Vec<TrimProvenance>,
}

/// One resolved pair of the recorded tree: its ladder rung, the accepted planar
/// arrangement, and the regular leaves lifted from that arrangement.
#[derive(Clone, Debug, PartialEq)]
pub struct PairArrangement {
    /// The face-incidence pair.
    pub incidence: FaceIncidencePair,
    /// The ladder budget the selected census ran at.
    pub budget: u32,
    /// The selected rung's residue measure share.
    pub rho_f: f64,
    /// Whether the selected rung was a completeness identity.
    pub census_complete: bool,
    /// The accepted planar arrangement of this pair.
    pub certificate: FaceArrangementCertificate,
    /// The lifted certified regular leaves (empty when no face was certified).
    pub regular: Vec<ClippedRegularLeaf>,
    /// The graded band leaves (G-1): the accepted excised cells assigned to
    /// adjacent certified DCEL faces. Empty when nothing was excised.
    pub graded: Vec<RegularLeaf>,
}

/// The merged multi-pair arrangement: the per-pair certificates remain
/// inspectable, and the global cover carries every pair's excluded leaves,
/// face-incidence row, and lifted regular leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct MergedFaceArrangement {
    /// The resolved per-pair arrangements, in input order.
    pub pairs: Vec<PairArrangement>,
    /// The merged global `IntersectionCover` (the R3 seam value).
    pub cover: IntersectionCover,
}

impl MergedFaceArrangement {
    /// The per-pair arrangements, in input order.
    pub fn pairs(&self) -> &[PairArrangement] {
        &self.pairs
    }

    /// The merged global cover.
    pub const fn cover(&self) -> &IntersectionCover {
        &self.cover
    }

    /// The number of lifted regular leaves in the merged cover.
    pub fn regular(&self) -> &[RegularLeaf] {
        self.cover.regular()
    }
}

/// Resolves one ladder-selected census into an accepted pair arrangement and
/// lifts its certified DCEL faces to clipped regular leaves.
pub fn resolve_pair_arrangement(
    census: &PairCensus,
    chain: &CertifiedTraceChain,
    incidence: FaceIncidencePair,
    leaves: &[LeafSolid],
    budget: u32,
) -> Result<PairArrangement, FaceArrangementRefusal> {
    let certificate = build_from_census(census, chain, incidence)?;
    let regular = lift_regular_leaves(&certificate, leaves);
    let graded = lift_graded_band(&certificate, leaves, census.rho_f());
    Ok(PairArrangement {
        incidence,
        budget,
        rho_f: census.rho_f(),
        census_complete: census.is_complete(),
        certificate,
        regular,
        graded,
    })
}

/// Lifts every certified bounded DCEL face of a pair's arrangement to a
/// `RegularLeaf` on the owning (left) face's patch. The trim loop is exactly the
/// DCEL half-edge cycle, and its provenance names the DCEL edge of every
/// segment. A face the arrangement does not certify is never lifted.
pub fn lift_regular_leaves(
    certificate: &FaceArrangementCertificate,
    leaves: &[LeafSolid],
) -> Vec<ClippedRegularLeaf> {
    let Some(pair) = certificate.incidence else {
        return Vec::new();
    };
    let left = pair.left();
    let Some(leaf) = leaves.get(left.leaf()) else {
        return Vec::new();
    };
    let Ok(patch) = crate::boolean::nary::face_patch_eval(leaf, left) else {
        return Vec::new();
    };
    let edge_map = dcel_edge_map(&certificate.dcel);
    let mut out = Vec::new();
    for (face_index, face) in certificate.dcel.faces.iter().enumerate() {
        if !face.bounded {
            continue;
        }
        if !matches!(
            certificate.classify_point(face.seed),
            PointClassification::Certified { .. }
        ) {
            continue;
        }
        if face.cycle.len() < 3 {
            continue;
        }
        crate::boolean::witness::event_if(
            "dcel",
            "certified_face_with_holes",
            !face.holes.is_empty(),
        ); // @witness(dcel.certified_face_with_holes)
        let cycles: Vec<&Vec<usize>> = std::iter::once(&face.cycle)
            .chain(face.holes.iter())
            .collect();
        let total: usize = cycles.iter().map(|cycle| cycle.len()).sum();
        let mut vertices = Vec::with_capacity(total);
        let mut uvs = Vec::with_capacity(total);
        let mut trim = Vec::with_capacity(total);
        let mut loop_ranges: Vec<std::ops::Range<usize>> = Vec::with_capacity(cycles.len());
        let mut valid = true;
        for cycle in &cycles {
            let begin = vertices.len();
            for (position, &vertex) in cycle.iter().enumerate() {
                let Some(uv) = certificate.dcel.vertices.get(vertex).copied() else {
                    valid = false;
                    break;
                };
                let Ok(point) = patch.eval(uv[0], uv[1]) else {
                    valid = false;
                    break;
                };
                vertices.push(point);
                uvs.push(uv);
                let next = cycle.get((position + 1) % cycle.len()).copied();
                let Some(to) = next else {
                    valid = false;
                    break;
                };
                let Some(to_uv) = certificate.dcel.vertices.get(to).copied() else {
                    valid = false;
                    break;
                };
                let Some(&edge) = edge_map.get(&(vertex.min(to), vertex.max(to))) else {
                    valid = false;
                    break;
                };
                trim.push(TrimProvenance {
                    dcel_edge: edge,
                    from: vertex,
                    to,
                    from_uv: uv,
                    to_uv,
                });
            }
            if !valid {
                break;
            }
            loop_ranges.push(begin..vertices.len());
        }
        if !valid || trim.len() != total {
            continue;
        }
        let ids: Vec<u64> = (0..vertices.len())
            .map(|index| ((face_index as u64) << 32) | index as u64)
            .collect();
        let mut segments = Vec::with_capacity(trim.len());
        for range in &loop_ranges {
            let len = range.len();
            for offset in 0..len {
                let pos = range.start + offset;
                let next_pos = range.start + (offset + 1) % len;
                let (Some(&from), Some(&to), Some(entry)) =
                    (ids.get(pos), ids.get(next_pos), trim.get(pos))
                else {
                    valid = false;
                    break;
                };
                let trace = certificate
                    .dcel
                    .edges
                    .get(entry.dcel_edge)
                    .is_some_and(|edge| edge.arc.is_some());
                // TRACE-1: a trace 1-cell names the other leaf of the
                // producing pair; this cell belongs to the pair's left leaf.
                let crossings = if trace {
                    crate::boolean::nary::LeafSet::singleton(pair.right().leaf())
                } else {
                    crate::boolean::nary::LeafSet::new()
                };
                segments.push(CellSegment::with_crossings(
                    from,
                    to,
                    if trace {
                        CellSegmentSource::Trace
                    } else {
                        CellSegmentSource::FaceBoundary
                    },
                    crossings,
                ));
            }
        }
        if !valid || segments.len() != trim.len() {
            continue;
        }
        let loops: Vec<Vec<usize>> = loop_ranges.into_iter().map(|r| r.collect()).collect();
        let Some(chart) = clip_chart(&patch, face.seed, &vertices) else {
            // @allow(R2-silent-loss): a failed clip means the DCEL face is not liftable; this read-only lift leaves it in the census residue
            continue;
        };
        // The chart's witness is a one-point sample with a zero contraction.
        // It is a label, not an interval certificate, so the cell is graded
        // `FloatDecided` with the authored loop's measured area.
        let measure = model_loop_measure(&vertices);
        let Some(cell) = RegularLeaf::graded_with_cell(
            // @allow(R2-silent-loss): a refused graded cell keeps its typed R2 refusal; this read-only lift does not decide the face
            left.leaf(),
            left.face(),
            0,
            vertices,
            loops,
            ids,
            chart,
            CellSide::Minus,
            segments,
            P2Grade::FloatDecided,
            measure,
        ) else {
            continue;
        };
        let cell = cell.with_uvs(uvs);
        out.push(ClippedRegularLeaf {
            cell,
            dcel_face: face_index,
            trim,
        });
    }
    out
}

/// Assembles a float-mode face arrangement (G-2): the face domain plus the
/// float trace arcs, with no preimage rows and no completeness certificate.
/// The excised accounting is empty; the DCEL is the whole output. This is the
/// same planar engine as [`assemble`], so the float path never carries a
/// parallel arrangement implementation.
pub fn assemble_float(
    domain: [Point2; 2],
    arcs: Vec<ArcDraft>,
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    assemble(ArrangementInput {
        domain,
        preimages: Vec::new(),
        arcs,
        holes: Vec::new(),
        incidence: None,
    })
}

/// Lifts every bounded DCEL face of a float-mode arrangement to a graded
/// `RegularLeaf` on `face`'s patch (G-2). A face whose trim loop carries a
/// non-certified float edge is `FloatDecided`; a face whose edges are all
/// certified (the certified-chain override or the authored domain boundary)
/// keeps the certified constructor. The measure of a float-decided cell is
/// the face-domain area of its trim loop. The lift never fabricates a face:
/// a cycle that does not close or does not lift is skipped.
pub fn lift_float_leaves(
    certificate: &FaceArrangementCertificate,
    leaf: &LeafSolid,
    face: FaceRef,
    certified_runs: &[usize],
    joined_runs: &[usize],
) -> Vec<RegularLeaf> {
    let Ok(patch) = crate::boolean::nary::face_patch_eval(leaf, face) else {
        return Vec::new();
    };
    let lifted_vertices: Vec<Option<[f64; 3]>> = certificate
        .dcel
        .vertices
        .iter()
        .map(|uv| patch.eval(uv[0], uv[1]).ok())
        .collect();
    let boundary_index = RingIndex::new(&certificate.boundary);
    lift_float_leaves_with_precomputed(
        certificate,
        face,
        &patch,
        &lifted_vertices,
        &boundary_index,
        certified_runs,
        joined_runs,
    )
    .into_iter()
    .map(|(cell, _, _)| cell)
    .collect()
}

/// Lifts every bounded DCEL face using pre-evaluated 3D DCEL vertices and an
/// existing [`RingIndex`], returning `(raw_cell, dcel_vertex_per_cell_vertex, face_seed_uv)`
/// so `float_cover` avoids re-evaluating `patch.eval` and rebuilding coordinate maps.
#[allow(clippy::too_many_arguments)]
pub(crate) fn lift_float_leaves_with_precomputed(
    certificate: &FaceArrangementCertificate,
    face: FaceRef,
    patch: &crate::boolean::nary::FacePatchEval,
    lifted_vertices: &[Option<[f64; 3]>],
    boundary_index: &RingIndex<'_>,
    certified_runs: &[usize],
    joined_runs: &[usize],
) -> Vec<(RegularLeaf, Vec<usize>, Point2)> {
    let edge_map = dcel_edge_map(&certificate.dcel);
    let mut out = Vec::new();
    for (face_index, dcel_face) in certificate.dcel.faces.iter().enumerate() {
        if !dcel_face.bounded || dcel_face.cycle.len() < 3 {
            continue;
        }
        // The outer cycle, then each hole cycle, each a closed loop of the cell.
        let cycles: Vec<&Vec<usize>> = std::iter::once(&dcel_face.cycle)
            .chain(dcel_face.holes.iter())
            .collect();
        let total: usize = cycles.iter().map(|cycle| cycle.len()).sum();
        let mut vertices = Vec::with_capacity(total);
        let mut uvs = Vec::with_capacity(total);
        let mut cell_dcel_vertices = Vec::with_capacity(total);
        let mut trim = Vec::with_capacity(total);
        let mut loop_ranges: Vec<std::ops::Range<usize>> = Vec::with_capacity(cycles.len());
        let mut valid = true;
        for cycle in &cycles {
            let begin = vertices.len();
            for (position, &vertex) in cycle.iter().enumerate() {
                let Some(uv) = certificate.dcel.vertices.get(vertex).copied() else {
                    valid = false;
                    break;
                };
                let Some(point) = lifted_vertices.get(vertex).copied().flatten() else {
                    valid = false;
                    break;
                };
                vertices.push(point);
                uvs.push(uv);
                cell_dcel_vertices.push(vertex);
                let Some(to) = cycle.get((position + 1) % cycle.len()).copied() else {
                    valid = false;
                    break;
                };
                let Some(to_uv) = certificate.dcel.vertices.get(to).copied() else {
                    valid = false;
                    break;
                };
                let Some(&edge) = edge_map.get(&(vertex.min(to), vertex.max(to))) else {
                    valid = false;
                    break;
                };
                trim.push(TrimProvenance {
                    dcel_edge: edge,
                    from: vertex,
                    to,
                    from_uv: uv,
                    to_uv,
                });
            }
            if !valid {
                break;
            }
            loop_ranges.push(begin..vertices.len());
        }
        if !valid || trim.len() != total {
            continue;
        }
        let mut float_edge = false;
        for entry in &trim {
            let edge = certificate.dcel.edges.get(entry.dcel_edge);
            let certified_edge = match edge.and_then(|edge| edge.arc) {
                Some(arc) => {
                    let run = certificate.arcs.get(arc).map(|arc| arc.run);
                    run.is_some_and(|run| {
                        certified_runs.contains(&run) && !joined_runs.contains(&run)
                    })
                }
                // An arc-less edge is an original face-boundary edge only when
                // both endpoints are on the domain boundary. A bridge to a
                // tolerance-joined vertex is not a face-boundary edge.
                None => {
                    boundary_index.on_boundary(entry.from_uv, POINT_TOL)
                        && boundary_index.on_boundary(entry.to_uv, POINT_TOL)
                }
            };
            if !certified_edge {
                float_edge = true;
            }
        }
        // A face whose cycle does not account for every arc of the arrangement
        // is not a complete face of that arrangement: an arc may be a floating
        // (unjoined) certified piece, and a whole-domain cycle must not hide it
        // under a certified grade.
        let represented: std::collections::HashSet<usize> = trim
            .iter()
            .filter_map(|entry| {
                certificate
                    .dcel
                    .edges
                    .get(entry.dcel_edge)
                    .and_then(|edge| edge.arc)
            })
            .collect();
        if certificate
            .arcs
            .iter()
            .enumerate()
            .any(|(index, _)| !represented.contains(&index))
        {
            float_edge = true;
        }
        let ids: Vec<u64> = (0..vertices.len())
            .map(|index| ((face_index as u64) << 32) | index as u64)
            .collect();
        let segments = trim
            .iter()
            .enumerate()
            .filter_map(|(position, entry)| {
                let range = loop_ranges.iter().find(|range| range.contains(&position))?;
                let next = if position + 1 == range.end {
                    range.start
                } else {
                    position + 1
                };
                let from = ids.get(position)?;
                let to = ids.get(next)?;
                let dcel_edge = certificate.dcel.edges.get(entry.dcel_edge);
                let trace = dcel_edge.is_some_and(|edge| edge.arc.is_some());
                let cut =
                    dcel_edge.is_some_and(|edge| edge.arc.is_none() && edge.segment == CUT_SEGMENT);
                let crossings = if trace {
                    dcel_edge
                        .map(|edge| certificate.edge_crossing_set(edge, face.leaf()))
                        .unwrap_or_default()
                } else {
                    crate::boolean::nary::LeafSet::new()
                };
                Some(CellSegment::with_crossings(
                    *from,
                    *to,
                    if trace {
                        CellSegmentSource::Trace
                    } else if cut {
                        CellSegmentSource::Cut
                    } else {
                        CellSegmentSource::FaceBoundary
                    },
                    crossings,
                ))
            })
            .collect::<Vec<_>>();
        if segments.len() != trim.len() {
            continue;
        }
        let loops: Vec<Vec<usize>> = loop_ranges
            .iter()
            .map(|range| range.clone().collect())
            .collect();
        let Some(chart) = clip_chart(patch, dcel_face.seed, &vertices) else {
            // @allow(R2-silent-loss): a failed clip leaves the DCEL face to its typed float residual, not a silent production decision
            crate::boolean::witness::event("lift", "float_clip_failed"); // @witness(lift.float_clip_failed)
            if crate::boolean::diag::on("LOOK_UNPAIRED_TRACE") {
                eprintln!(
                    "CLIP failed face={:?} seed={:?} cycle_uv={:?}",
                    (face.leaf(), face.face()),
                    dcel_face.seed,
                    dcel_face
                        .cycle
                        .iter()
                        .filter_map(|&index| certificate.dcel.vertices.get(index).copied())
                        .collect::<Vec<_>>()
                );
            }
            continue;
        };
        let cell = if float_edge {
            let polygon: Vec<Point2> = dcel_face
                .cycle
                .iter()
                .filter_map(|&index| certificate.dcel.vertices.get(index).copied())
                .collect();
            let hole_area: f64 = dcel_face
                .holes
                .iter()
                .map(|hole| polygon_area(&cycle_points(hole, &certificate.dcel.vertices)).abs())
                .sum();
            let measure = polygon_area(&polygon).abs() - hole_area;
            if !measure.is_finite() {
                continue;
            }
            RegularLeaf::graded_with_cell(
                face.leaf(),
                face.face(),
                0,
                vertices,
                loops,
                ids,
                chart,
                CellSide::Minus,
                segments,
                P2Grade::FloatDecided,
                measure,
            )
        } else {
            // A non-float edge still carries the same one-point chart sample;
            // grade it `FloatDecided` with the clipped loop's measured area.
            let measure = model_loop_measure(&vertices);
            RegularLeaf::graded_with_cell(
                face.leaf(),
                face.face(),
                0,
                vertices,
                loops,
                ids,
                chart,
                CellSide::Minus,
                segments,
                P2Grade::FloatDecided,
                measure,
            )
        };
        if let Some(cell) = cell {
            // @allow(R2-if-let-drop): a refused graded cell keeps its typed R2 refusal; no entity is lost from the production cover
            out.push((cell.with_uvs(uvs), cell_dcel_vertices, dcel_face.seed));
        }
    }
    out
}

/// Lifts the accepted excised holes to the graded band (G-1): each hole is
/// assigned to the adjacent certified DCEL face across its certified arc and
/// materialized as a `FloatDecided` leaf on the owning (left) patch. The
/// certified regular leaves are untouched. `total_measure` (the selected
/// partition's residue measure) is distributed over the band by projected
/// area, so the census reports the producer's own measure.
pub fn lift_graded_band(
    certificate: &FaceArrangementCertificate,
    leaves: &[LeafSolid],
    total_measure: f64,
) -> Vec<RegularLeaf> {
    if !total_measure.is_finite() || total_measure <= 0.0 {
        return Vec::new();
    }
    let Some(pair) = certificate.incidence else {
        return Vec::new();
    };
    let left = pair.left();
    let Some(leaf) = leaves.get(left.leaf()) else {
        return Vec::new();
    };
    let Ok(patch) = crate::boolean::nary::face_patch_eval(leaf, left) else {
        return Vec::new();
    };
    let total_area: f64 = certificate
        .holes
        .iter()
        .map(|hole| box_area(hole.projected))
        .filter(|area| area.is_finite() && *area > 0.0)
        .sum();
    let mut out = Vec::new();
    let mut next_id: u64 = 1u64 << 63;
    for hole in &certificate.holes {
        let projected = hole.projected;
        let area = box_area(projected);
        if !area.is_finite() || area <= 0.0 {
            continue;
        }
        let Some(dcel_face) = adjacent_certified_face(certificate, projected) else {
            continue;
        };
        let side = certificate
            .dcel
            .faces
            .get(dcel_face)
            .filter(|face| face.signature & 1 == 1)
            .map_or(CellSide::Minus, |_| CellSide::Plus);
        let corners = [
            [projected[0][0], projected[1][0]],
            [projected[0][1], projected[1][0]],
            [projected[0][1], projected[1][1]],
            [projected[0][0], projected[1][1]],
        ];
        let mut vertices = Vec::with_capacity(corners.len());
        let mut valid = true;
        for corner in corners {
            match patch.eval(corner[0], corner[1]) {
                Ok(point) if point.iter().all(|value| value.is_finite()) => vertices.push(point),
                Ok(_) | Err(_) => {
                    valid = false;
                    break;
                }
            }
        }
        if !valid {
            continue;
        }
        let mut ids = Vec::with_capacity(vertices.len());
        for _ in 0..vertices.len() {
            ids.push(next_id);
            next_id = next_id.saturating_add(1);
        }
        let loops = vec![(0..vertices.len()).collect::<Vec<usize>>()];
        let segments = (0..ids.len())
            .map(|index| {
                CellSegment::new(
                    ids[index],
                    ids[(index + 1) % ids.len()],
                    CellSegmentSource::FaceBoundary,
                )
            })
            .collect::<Vec<_>>();
        let center = [
            0.5 * projected[0][0] + 0.5 * projected[0][1],
            0.5 * projected[1][0] + 0.5 * projected[1][1],
        ];
        let Some(chart) = clip_chart(&patch, center, &vertices) else {
            continue;
        };
        let measure = if total_area > 0.0 {
            total_measure * area / total_area
        } else {
            0.0
        };
        let Some(cell) = RegularLeaf::graded_with_cell(
            left.leaf(),
            left.face(),
            0,
            vertices,
            loops,
            ids,
            chart,
            side,
            segments,
            P2Grade::FloatDecided,
            measure,
        ) else {
            continue;
        };
        out.push(cell);
    }
    out
}

/// The authored loop's measured model-space area: a fan triangulation. It is a
/// recorded finite measure for a `FloatDecided` cell, never a certified area.
fn model_loop_measure(vertices: &[[f64; 3]]) -> f64 {
    if vertices.len() < 3 {
        return 0.0;
    }
    let origin = vertices[0];
    let mut area = 0.0;
    for index in 1..vertices.len() - 1 {
        let a = [
            vertices[index][0] - origin[0],
            vertices[index][1] - origin[1],
            vertices[index][2] - origin[2],
        ];
        let b = [
            vertices[index + 1][0] - origin[0],
            vertices[index + 1][1] - origin[1],
            vertices[index + 1][2] - origin[2],
        ];
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        area += 0.5 * (cross[0].powi(2) + cross[1].powi(2) + cross[2].powi(2)).sqrt();
    }
    if area.is_finite() && area >= 0.0 {
        area
    } else {
        0.0
    }
}

/// The projected area of a face-domain box.
fn box_area(box_: [[f64; 2]; 2]) -> f64 {
    (box_[0][1] - box_[0][0]).max(0.0) * (box_[1][1] - box_[1][0]).max(0.0)
}

/// The adjacent accepted DCEL face of a hole: the bounded certified face on its
/// side of a certified arc, preferring an arc edge whose midpoint lies in the
/// hole; otherwise the nearest certified seed.
fn adjacent_certified_face(
    certificate: &FaceArrangementCertificate,
    projected: [[f64; 2]; 2],
) -> Option<usize> {
    for edge in &certificate.dcel.edges {
        if edge.arc.is_none() {
            continue;
        }
        let (Some(from), Some(to)) = (
            // @allow(R2-silent-loss): a dangling DCEL edge index has no adjacent face; the search continues to the nearest certified seed
            certificate.dcel.vertices.get(edge.from),
            certificate.dcel.vertices.get(edge.to),
        ) else {
            continue;
        };
        let midpoint = [0.5 * (from[0] + to[0]), 0.5 * (from[1] + to[1])];
        if !point_in_box(midpoint, projected) {
            continue;
        }
        for face in [edge.left_face, edge.right_face] {
            if is_certified_face(certificate, face) {
                return Some(face);
            }
        }
    }
    let center = [
        0.5 * projected[0][0] + 0.5 * projected[0][1],
        0.5 * projected[1][0] + 0.5 * projected[1][1],
    ];
    let mut best: Option<(f64, usize)> = None;
    for (index, face) in certificate.dcel.faces.iter().enumerate() {
        if !is_certified_face(certificate, index) {
            continue;
        }
        let dx = face.seed[0] - center[0];
        let dy = face.seed[1] - center[1];
        let distance = dx * dx + dy * dy;
        let better = match best {
            None => true,
            Some((current, _)) => distance.total_cmp(&current).is_lt(),
        };
        if better {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

fn is_certified_face(certificate: &FaceArrangementCertificate, index: usize) -> bool {
    certificate.dcel.faces.get(index).is_some_and(|face| {
        face.bounded
            && matches!(
                certificate.classify_point(face.seed),
                PointClassification::Certified { .. }
            )
    })
}

/// The regular chart of one clipped face: the owning patch's jet at the face
/// seed, the non-singular transverse projection, and the finite cell box.
fn clip_chart(
    patch: &crate::boolean::nary::FacePatchEval,
    seed: Point2,
    vertices: &[[f64; 3]],
) -> Option<RegularChart> {
    let (_, du, dv) = patch.jet(seed[0], seed[1]).ok()?;
    let mut best: Option<(u8, f64)> = None;
    for axis in 0..3usize {
        let first = (axis + 1) % 3;
        let second = (axis + 2) % 3;
        let determinant = du[first] * dv[second] - du[second] * dv[first];
        if !determinant.is_finite() || determinant == 0.0 {
            continue;
        }
        let better = best.is_none_or(|(_, value)| determinant.abs() > value.abs());
        if better {
            best = Some((axis as u8, determinant));
        }
    }
    let (projection, determinant) = best?;
    let mut center = [0.0_f64; 3];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for vertex in vertices {
        for axis in 0..3 {
            center[axis] += vertex[axis];
            lo[axis] = lo[axis].min(vertex[axis]);
            hi[axis] = hi[axis].max(vertex[axis]);
        }
    }
    let count = vertices.len() as f64;
    if count <= 0.0 {
        return None;
    }
    for axis in 0..3 {
        center[axis] /= count;
    }
    let span = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(hi[2] - lo[2]);
    let floor = (1.0e-6 * span.min(1.0)).max(1.0e-12);
    let radius = [
        ((hi[0] - lo[0]) * 0.5).max(floor),
        ((hi[1] - lo[1]) * 0.5).max(floor),
        ((hi[2] - lo[2]) * 0.5).max(floor),
    ];
    let witness = UniquenessWitness::certified(center, radius, 0.0)?;
    RegularChart::from_parts(projection, (determinant, determinant), witness, Vec::new())
}

/// The index of the DCEL edge between two canonical vertices (either
/// orientation).
/// The first edge (lowest index) between each unordered vertex pair: what a
/// scan with `dcel_edge_between` finds, built once per arrangement.
fn dcel_edge_map(dcel: &PlanarDcel) -> std::collections::HashMap<(usize, usize), usize> {
    let mut map = std::collections::HashMap::with_capacity(dcel.edges.len());
    for (index, edge) in dcel.edges.iter().enumerate() {
        map.entry((edge.from.min(edge.to), edge.from.max(edge.to)))
            .or_insert(index);
    }
    map
}

/// Merges the resolved per-pair arrangements into ONE global cover (TT-6.1 B).
/// Excluded leaves from every pair's holes and excised arcs are carried with
/// their causes, face-incidence rows stay per pair, and the regular leaves are
/// the lifted stage-C cells. The tier is `Complete` only when every pair is a
/// completeness identity AND that pair's certified faces all lifted.
pub fn merge_pair_arrangements(
    pairs: Vec<PairArrangement>,
) -> Result<MergedFaceArrangement, FaceArrangementRefusal> {
    if pairs.is_empty() {
        return Err(FaceArrangementRefusal::EmptyDomain);
    }
    let mut regular = Vec::new();
    let mut excluded = Vec::new();
    let mut incidence = Vec::new();
    let mut complete = true;
    for pair in &pairs {
        if pair.certificate.incidence != Some(pair.incidence) {
            return Err(FaceArrangementRefusal::MergedInconsistent);
        }
        incidence.push(pair.incidence);
        for clipped in &pair.regular {
            regular.push(clipped.cell.clone());
        }
        for cell in &pair.graded {
            regular.push(cell.clone());
        }
        let pair_cover = pair.certificate.emit_graded_intersection_cover();
        for cell in pair_cover.excluded() {
            excluded.push(cell.clone());
        }
        let lifted_all = pair.regular.len() >= pair.certificate.certified_face_count;
        if !pair.census_complete
            || !pair.certificate.holes.is_empty()
            || !pair.certificate.excised_arcs.is_empty()
            || !pair.graded.is_empty()
            || !lifted_all
        {
            complete = false;
        }
    }
    let tier = if complete {
        ExhaustivenessTier::Complete
    } else {
        ExhaustivenessTier::Incomplete
    };
    let cover = IntersectionCover::from_parts(regular, excluded, incidence, tier);
    Ok(MergedFaceArrangement { pairs, cover })
}

/// The point classification of the accepted arrangement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointClassification {
    /// The point is in the certified sub-domain with this side signature.
    Certified {
        /// The material-side signature.
        signature: u8,
    },
    /// The point is inside an explicitly unresolved region.
    Unresolved {
        /// The carried cause.
        cause: ResidueCause,
    },
}

/// One producer arc draft.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcDraft {
    /// The source maximal-chain run index.
    pub run: usize,
    /// The Graph preimage rows.
    pub preimages: Vec<usize>,
    /// The projected polyline (at least two vertices).
    pub vertices: Vec<Point2>,
    /// The certified projected tube radius.
    pub tube_radius: f64,
}

/// One producer hole draft.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleDraft {
    /// The TypedU preimage row.
    pub preimage: usize,
    /// The projected rectangle.
    pub projected: [[f64; 2]; 2],
    /// The landed residue cause.
    pub cause: ResidueCause,
}

/// The producer input shared by the real-face path and the unit fixtures.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrangementInput {
    /// The face-domain square.
    pub domain: [Point2; 2],
    /// The projected 4D cover rows.
    pub preimages: Vec<FacePreimage>,
    /// The projected Graph runs.
    pub arcs: Vec<ArcDraft>,
    /// The projected TypedU regions.
    pub holes: Vec<HoleDraft>,
    /// The face-incidence pair, when the seam is known.
    pub incidence: Option<FaceIncidencePair>,
}

/// Builds the arrangement certificate from the landed census at the recorded
/// smallest pair's budget.
pub fn build_from_census(
    census: &PairCensus,
    chain: &CertifiedTraceChain,
    incidence: FaceIncidencePair,
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    let witness = census.outcome().witness();
    let domain = [[0.0, 0.0], [1.0, 1.0]];
    let mut preimages = Vec::with_capacity(witness.leaves().len());
    for (leaf, partition_leaf) in witness.leaves().iter().enumerate() {
        let cell = partition_leaf.cell();
        preimages.push(FacePreimage {
            leaf,
            kind: partition_leaf.kind(),
            cell,
            projected: projected_cell(cell, domain),
        });
    }

    let mut drafts: Vec<ArcDraft> = Vec::new();
    for (run, links) in chain.maximal_chains().iter().enumerate() {
        let mut run_preimages = Vec::new();
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut tube_radius = 0.0_f64;
        let mut cells_seen = 0usize;
        for &link_index in links {
            let Some(cell) = chain.cells().get(link_index) else {
                continue;
            };
            let ChainCell::Graph(graph) = cell else {
                continue;
            };
            cells_seen += 1;
            let chart = graph.chart_index();
            let box_ = graph.chart_box();
            let clipped = clip_cell(box_, domain);
            let Some(index) = preimages
                .iter()
                .position(|preimage| preimage.kind == LeafKind::Graph && preimage.cell == clipped)
            else {
                return Err(FaceArrangementRefusal::MissingGraphPreimage { chart });
            };
            if !run_preimages.contains(&index) {
                run_preimages.push(index);
            }
            for axis in 0..2 {
                lo[axis] = lo[axis].min(clipped[axis][0]);
                hi[axis] = hi[axis].max(clipped[axis][1]);
                let width = clipped[axis][1] - clipped[axis][0];
                tube_radius = tube_radius.max(0.5 * width);
            }
        }
        if cells_seen == 0 || run_preimages.is_empty() {
            continue;
        }
        let width_u = hi[0] - lo[0];
        let width_v = hi[1] - lo[1];
        if width_u <= POINT_TOL && width_v <= POINT_TOL {
            return Err(FaceArrangementRefusal::DegenerateArc { run });
        }
        let vertices = if width_v >= width_u {
            let u = 0.5 * lo[0] + 0.5 * hi[0];
            vec![[u, lo[1]], [u, hi[1]]]
        } else {
            let v = 0.5 * lo[1] + 0.5 * hi[1];
            vec![[lo[0], v], [hi[0], v]]
        };
        drafts.push(ArcDraft {
            run,
            preimages: run_preimages,
            vertices,
            tube_radius,
        });
    }
    if drafts.is_empty() {
        return Err(FaceArrangementRefusal::EmptyDomain);
    }

    let mut holes = Vec::new();
    for (index, preimage) in preimages.iter().enumerate() {
        if preimage.kind != LeafKind::TypedU {
            continue;
        }
        holes.push(HoleDraft {
            preimage: index,
            projected: preimage.projected,
            cause: residue_cause(census, preimage.cell, [[0.0, 1.0]; 4]),
        });
    }

    assemble(ArrangementInput {
        domain,
        preimages,
        arcs: drafts,
        holes,
        incidence: Some(incidence),
    })
}

fn residue_cause(census: &PairCensus, cell: [[f64; 2]; 4], domain: [[f64; 2]; 4]) -> ResidueCause {
    for residue in census.drive().residues() {
        if covers_box(residue.cell(), cell) {
            return residue.cause();
        }
    }
    if touches_domain(domain, cell) {
        ResidueCause::Boundary
    } else {
        ResidueCause::Undecomposed
    }
}

fn touches_domain(domain: [[f64; 2]; 4], cell: [[f64; 2]; 4]) -> bool {
    (0..4).any(|axis| cell[axis][0] <= domain[axis][0] || cell[axis][1] >= domain[axis][1])
}

fn covers_box(outer: [[f64; 2]; 4], inner: [[f64; 2]; 4]) -> bool {
    (0..4).all(|axis| outer[axis][0] <= inner[axis][0] && outer[axis][1] >= inner[axis][1])
}

fn clip_cell(cell: [[f64; 2]; 4], domain: [[f64; 2]; 2]) -> [[f64; 2]; 4] {
    let mut out = cell;
    for axis in 0..2 {
        out[axis] = [
            cell[axis][0].max(domain[0][axis]),
            cell[axis][1].min(domain[1][axis]),
        ];
    }
    out
}

fn projected_cell(cell: [[f64; 2]; 4], domain: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    [
        [
            cell[0][0].max(domain[0][0]).min(domain[1][0]),
            cell[0][1].max(domain[0][0]).min(domain[1][0]),
        ],
        [
            cell[1][0].max(domain[0][1]).min(domain[1][1]),
            cell[1][1].max(domain[0][1]).min(domain[1][1]),
        ],
    ]
}

/// Assembles the planar arrangement from the projected cover rows.
pub fn assemble(
    input: ArrangementInput,
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    assemble_rows(input, None, &[], &[], Vec::new(), false, &[])
}

/// @rep(entity=Arc, form=float_arrangement_with_ids, role=authoritative)
/// Assembles a float-mode face arrangement whose arcs carry cross-operand
/// identities (EC-1). The identities reach the DCEL so the duplicate-identity
/// counter can be read from the vertices the arcs actually carry.
pub fn assemble_float_owned(
    domain: [Point2; 2],
    arcs: Vec<ArcDraft>,
    arc_keys: Vec<Vec<u64>>,
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    assemble_float_owned_in(domain, &[], arcs, arc_keys, Vec::new())
}

/// [`assemble_float_owned`] over the face's own outer boundary: `boundary` is
/// the face's trim polygon in `(u, v)` (at least three corners), and an empty
/// slice means the domain box. See [`boundary_ring`].
pub fn assemble_float_owned_in(
    domain: [Point2; 2],
    boundary: &[Point2],
    arcs: Vec<ArcDraft>,
    arc_keys: Vec<Vec<u64>>,
    arc_partners: Vec<Option<usize>>,
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    assemble_rows(
        ArrangementInput {
            domain,
            preimages: Vec::new(),
            arcs,
            holes: Vec::new(),
            incidence: None,
        },
        Some(arc_keys),
        boundary,
        &[],
        arc_partners,
        false,
        &[],
    )
}

/// Float-cover arrangement assembly: identical DCEL, arcs, and signatures to
/// [`assemble_float_owned_in`], skipping the certified-only `detect_crossings`
/// and `emit_intersection_cover` summaries that `float_cover` never consumes.
///
/// `trim_holes` are polygonal trim hole rings in UV space excluded from the
/// bounded face cells. `ring_splits` are direct boundary-segment split points
/// inserted into the outer ring without emitting synthetic inward spikes.
pub(crate) fn assemble_float_for_cover(
    domain: [Point2; 2],
    boundary: &[Point2],
    trim_holes: Vec<Vec<Point2>>,
    arcs: Vec<ArcDraft>,
    arc_keys: Vec<Vec<u64>>,
    arc_partners: Vec<Option<usize>>,
    ring_splits: &[Point2],
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    assemble_rows(
        ArrangementInput {
            domain,
            preimages: Vec::new(),
            arcs,
            holes: Vec::new(),
            incidence: None,
        },
        Some(arc_keys),
        boundary,
        &trim_holes,
        arc_partners,
        true,
        ring_splits,
    )
}

/// @rep(entity=Arc, form=float_arrangement_identity_rows, role=authoritative)
fn assemble_rows(
    input: ArrangementInput,
    arc_keys: Option<Vec<Vec<u64>>>,
    boundary: &[Point2],
    trim_holes: &[Vec<Point2>],
    arc_partners: Vec<Option<usize>>,
    skip_certified_summaries: bool,
    ring_splits: &[Point2],
) -> Result<FaceArrangementCertificate, FaceArrangementRefusal> {
    let domain = input.domain;
    if !(domain[0][0].is_finite()
        && domain[0][1].is_finite()
        && domain[1][0].is_finite()
        && domain[1][1].is_finite()
        && domain[0][0] < domain[1][0]
        && domain[0][1] < domain[1][1])
    {
        return Err(FaceArrangementRefusal::EmptyDomain);
    }

    let mut arcs = Vec::with_capacity(input.arcs.len());
    for (index, draft) in input.arcs.iter().enumerate() {
        if draft.vertices.len() < 2 {
            return Err(FaceArrangementRefusal::EmptyDomain);
        }
        let mut segments = Vec::new();
        let mut footprint_lo = [f64::INFINITY; 2];
        let mut footprint_hi = [f64::NEG_INFINITY; 2];
        let mut all_immersion = true;
        for pair in draft.vertices.windows(2) {
            let (Some(&from), Some(&to)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let dx = to[0] - from[0];
            let dy = to[1] - from[1];
            let minor = (dx * dx + dy * dy).sqrt();
            let injectivity = if minor > POINT_TOL {
                InjectivityCertificate::Immersion { minor }
            } else {
                all_immersion = false;
                InjectivityCertificate::Unresolved {
                    detail: "zero projected tangent".to_string(),
                }
            };
            segments.push(ArcSegmentCertificate {
                from,
                to,
                injectivity,
            });
            footprint_lo[0] = footprint_lo[0].min(from[0]).min(to[0]);
            footprint_lo[1] = footprint_lo[1].min(from[1]).min(to[1]);
            footprint_hi[0] = footprint_hi[0].max(from[0]).max(to[0]);
            footprint_hi[1] = footprint_hi[1].max(from[1]).max(to[1]);
        }
        let ids = arc_keys
            .as_ref()
            .and_then(|rows| rows.get(index))
            .cloned()
            .unwrap_or_default();
        arcs.push(ArcCertificate {
            index,
            run: draft.run,
            preimages: draft.preimages.clone(),
            vertices: draft.vertices.clone(),
            ids,
            segments,
            footprint: [footprint_lo, footprint_hi],
            tube_radius: draft.tube_radius,
            flip: all_immersion,
            fold: None,
        });
    }

    let mut holes = Vec::with_capacity(input.holes.len());
    for hole in &input.holes {
        if hole.preimage >= input.preimages.len() {
            return Err(FaceArrangementRefusal::EmptyDomain);
        }
        holes.push(ExcisedHole {
            preimage: hole.preimage,
            projected: hole.projected,
            cause: hole.cause,
        });
    }

    let step_started = std::time::Instant::now();
    let mut crossings = if skip_certified_summaries {
        Vec::new()
    } else {
        detect_crossings(&arcs, &input.preimages)
    };
    add_step(0, step_started);
    crossings.sort_by(|left, right| compare_points(left.point, right.point));

    let hole_boxes: Vec<[[f64; 2]; 2]> = holes.iter().map(|hole| hole.projected).collect();
    let domain_covered_by_holes = cover_gap_2d(domain, &hole_boxes).is_none();
    let hole_area = union_area_2d(domain, &hole_boxes);

    let mut excised_arcs = Vec::new();
    for arc in &arcs {
        let center = [
            0.5 * arc.footprint[0][0] + 0.5 * arc.footprint[1][0],
            0.5 * arc.footprint[0][1] + 0.5 * arc.footprint[1][1],
        ];
        if let Some(hole) = holes
            .iter()
            .find(|hole| point_in_box(center, hole.projected))
        {
            excised_arcs.push(ExcisedArc {
                arc: arc.index,
                cause: hole.cause,
            });
        }
    }

    for arc in &arcs {
        for (segment_index, segment) in arc.segments.iter().enumerate() {
            if let InjectivityCertificate::Unresolved { .. } = segment.injectivity {
                let excised = excised_arcs.iter().any(|entry| entry.arc == arc.index);
                if !excised {
                    return Err(FaceArrangementRefusal::VanishingChart {
                        arc: arc.index,
                        segment: segment_index,
                    });
                }
            }
        }
    }

    let step_started = std::time::Instant::now();
    let mut dcel = build_dcel_with_splits(&arcs, domain, boundary, trim_holes, ring_splits);
    add_step(1, step_started);
    let step_started = std::time::Instant::now();
    let (certified_face_count, hole_face_count) =
        assign_face_preimages(&mut dcel, &input.preimages, &holes);
    let sign_conflicts = assign_signatures(&mut dcel, &arcs);
    add_step(2, step_started);

    let mut certificate = FaceArrangementCertificate {
        domain,
        boundary: boundary_ring(domain, boundary),
        arc_partners,
        arc_also: Vec::new(),
        preimages: input.preimages,
        arcs,
        crossings,
        dcel,
        holes,
        excised_arcs,
        incidence: input.incidence,
        cover: None,
        domain_covered_by_holes,
        hole_area,
        certified_face_count,
        hole_face_count,
        sign_conflicts,
    };
    if !skip_certified_summaries {
        let cover = certificate.emit_intersection_cover();
        certificate.cover = Some(cover);
    }
    Ok(certificate)
}

fn detect_crossings(
    arcs: &[ArcCertificate],
    preimages: &[FacePreimage],
) -> Vec<CrossingCertificate> {
    let mut crossings: Vec<CrossingCertificate> = Vec::new();
    let arc_boxes: Vec<[f64; 4]> = arcs.iter().map(arc_box).collect();
    for first in 0..arcs.len() {
        for second in (first + 1)..arcs.len() {
            // Two segments whose padded boxes are apart cannot meet (a
            // reported crossing lies on both segments), so disjoint arcs and
            // segment pairs are skipped without changing the crossing set.
            if !boxes_meet(arc_boxes[first], arc_boxes[second]) {
                continue;
            }
            // Only this pair's own crossings can match the dedup test below.
            let pair_start = crossings.len();
            for left in &arcs[first].segments {
                let left_box = segment_box(left.from, left.to);
                if !boxes_meet(left_box, arc_boxes[second]) {
                    continue;
                }
                for right in &arcs[second].segments {
                    if !boxes_meet(left_box, segment_box(right.from, right.to)) {
                        continue;
                    }
                    let Hit::Point(point) = // @allow(R2-silent-loss): a non-point hit is not a single crossing point; the other hit variants are not a crossing certificate
                        intersect_segments(left.from, left.to, right.from, right.to)
                    else {
                        continue;
                    };
                    let exact_cross = (left.from != right.from
                        && left.from != right.to
                        && left.to != right.from
                        && left.to != right.to)
                        .then(|| IndirectPoint2::ssi(left.from, left.to, right.from, right.to))
                        .flatten()
                        .filter(|pt| pt.is_defined());
                    if crossings[pair_start..].iter().any(|existing| {
                        existing.arcs == [first, second] && close_points(existing.point, point)
                    }) {
                        continue;
                    }
                    let mut meeting = Vec::new();
                    for arc in [first, second] {
                        for &preimage in &arcs[arc].preimages {
                            if preimages.get(preimage).is_some_and(|row| {
                                exact_cross.as_ref().map_or_else(
                                    || point_in_box(point, row.projected),
                                    |pt| point_in_box_indirect(pt, row.projected),
                                )
                            }) && !meeting.contains(&preimage)
                            {
                                meeting.push(preimage);
                            }
                        }
                    }
                    let verdict = match meeting.as_slice() {
                        [only] => CrossingVerdict::GenuineIncidence { preimage: *only },
                        [a, b] => {
                            if separated(
                                preimages.get(*a).map(|row| row.cell),
                                preimages.get(*b).map(|row| row.cell),
                            ) {
                                CrossingVerdict::DoublePoint {
                                    preimages: [*a, *b],
                                }
                            } else {
                                CrossingVerdict::Unresolved {
                                    detail: "the two projected preimages are not separated in 4D"
                                        .to_string(),
                                }
                            }
                        }
                        _ => CrossingVerdict::Unresolved {
                            detail: format!(
                                "the meeting names {} projected preimages",
                                meeting.len()
                            ),
                        },
                    };
                    let (branch_count, cyclic_order) = junction_rays(arcs, point);
                    crossings.push(CrossingCertificate {
                        point,
                        arcs: [first, second],
                        verdict,
                        branch_count,
                        cyclic_order,
                    });
                }
            }
        }
    }
    crossings
}

/// The pad of the box tests: far above the rounding of a segment
/// intersection and of POINT_TOL, far below any real separation.
const BOX_PAD: f64 = 1.0e-9;

/// `[min x, max x, min y, max y]` of one segment.
fn segment_box(a: Point2, b: Point2) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[0].max(b[0]),
        a[1].min(b[1]),
        a[1].max(b[1]),
    ]
}

/// The box of every vertex and segment of one arc.
fn arc_box(arc: &ArcCertificate) -> [f64; 4] {
    let mut out = [
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ];
    for segment in &arc.segments {
        let b = segment_box(segment.from, segment.to);
        out = [
            out[0].min(b[0]),
            out[1].max(b[1]),
            out[2].min(b[2]),
            out[3].max(b[3]),
        ];
    }
    for vertex in &arc.vertices {
        out = [
            out[0].min(vertex[0]),
            out[1].max(vertex[0]),
            out[2].min(vertex[1]),
            out[3].max(vertex[1]),
        ];
    }
    out
}

/// The pad of one box comparison, scaled to the coordinates.
fn box_pad(left: [f64; 4], right: [f64; 4]) -> f64 {
    let scale = 1.0
        + left
            .iter()
            .chain(right.iter())
            .filter(|value| value.is_finite())
            .fold(0.0_f64, |acc, value| acc.max(value.abs()));
    BOX_PAD * scale
}

/// Whether two boxes meet within the pad.
fn boxes_meet(left: [f64; 4], right: [f64; 4]) -> bool {
    let pad = box_pad(left, right);
    !(left[1] + pad < right[0]
        || right[1] + pad < left[0]
        || left[3] + pad < right[2]
        || right[3] + pad < left[2])
}

/// For each segment index `first`, the ascending indices `second > first`
/// whose boxes meet: the pairs the all-pairs loop visits, in the same order,
/// less the pairs that cannot intersect.
fn overlapping_pairs(boxes: &[[f64; 4]]) -> Vec<Vec<usize>> {
    let finite = boxes.iter().flatten().all(|value| value.is_finite());
    if boxes.len() >= 256 && finite {
        overlapping_pairs_grid(boxes)
    } else {
        overlapping_pairs_sweep(boxes)
    }
}

/// [`overlapping_pairs_sweep`]'s result through a grid: the sweep visits,
/// for each box in sweep order, the later boxes until the first one that
/// starts beyond its end plus the pair's pad, and keeps those that meet.
/// That stop is found exactly (the pad lies between the box's own pad and
/// the largest pad, so only boxes starting in that sliver need the pair's
/// pad), and the grid lists the boxes that can meet. Finite boxes only.
fn overlapping_pairs_grid(boxes: &[[f64; 4]]) -> Vec<Vec<usize>> {
    let n = boxes.len();
    let extent = |lo: usize, hi: usize| -> f64 {
        boxes
            .iter()
            .map(|b| b[hi] - b[lo])
            .filter(|d| d.is_finite())
            .sum()
    };
    let (lo, hi) = if extent(2, 3) < extent(0, 1) {
        (2, 3)
    } else {
        (0, 1)
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&left, &right| boxes[left][lo].total_cmp(&boxes[right][lo]));
    let mut position = vec![0usize; n];
    for (at, &index) in order.iter().enumerate() {
        position[index] = at;
    }
    let reach: Vec<f64> = boxes
        .iter()
        .map(|b| {
            b.iter()
                .filter(|value| value.is_finite())
                .fold(0.0_f64, |acc, value| acc.max(value.abs()))
        })
        .collect();
    let largest = reach.iter().fold(0.0_f64, |acc, value| acc.max(*value));
    let pad_of = |left: usize, right: usize| BOX_PAD * (1.0 + reach[left].max(reach[right]));
    let starts: Vec<f64> = order.iter().map(|&index| boxes[index][lo]).collect();
    // Where the sweep stops for each box (a position in `order`).
    let stop: Vec<usize> = order
        .iter()
        .enumerate()
        .map(|(at, &index)| {
            let end = boxes[index][hi];
            let (low_pad, high_pad) = (
                BOX_PAD * (1.0 + reach[index]),
                BOX_PAD * (1.0 + reach[index].max(largest)),
            );
            let after =
                |limit: f64| at + 1 + starts[at + 1..].partition_point(|start| *start <= limit);
            let (first, last) = (after(end + low_pad), after(end + high_pad));
            (first..last)
                .find(|&next| starts[next] > end + pad_of(index, order[next]))
                .unwrap_or(last)
        })
        .collect();
    // If the 1-D sweep window is already small, scan `order[at + 1..stop[at]]`
    // directly without building a 2-D HashMap grid.
    let sweep_work: usize = stop
        .iter()
        .enumerate()
        .map(|(at, &end_at)| end_at.saturating_sub(at + 1))
        .sum();
    if sweep_work <= 16384 || sweep_work <= n * 16 {
        let mut partners: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut compared = 0u64;
        for (at, &index) in order.iter().enumerate() {
            let end_at = stop[at];
            if end_at <= at + 1 {
                continue;
            }
            let left = boxes[index];
            for &other in &order[at + 1..end_at] {
                compared += 1;
                let pad = pad_of(index, other);
                let right = boxes[other];
                let meet = !(left[1] + pad < right[0]
                    || right[1] + pad < left[0]
                    || left[3] + pad < right[2]
                    || right[3] + pad < left[2]);
                if meet {
                    let (low, high) = if index < other {
                        (index, other)
                    } else {
                        (other, index)
                    };
                    partners[low].push(high);
                }
            }
        }
        for list in &mut partners {
            list.sort_unstable();
        }
        DCEL_SPLIT_NS[6].fetch_add(compared, std::sync::atomic::Ordering::Relaxed);
        return partners;
    }
    // A grid over the boxes; a query box grown by the largest pad finds
    // every box that can meet it.
    let mut origin = [f64::INFINITY; 2];
    let mut far = [f64::NEG_INFINITY; 2];
    let mut sides: Vec<f64> = Vec::with_capacity(n);
    for b in boxes {
        origin = [origin[0].min(b[0]), origin[1].min(b[2])];
        far = [far[0].max(b[1]), far[1].max(b[3])];
        sides.push((b[1] - b[0]).max(b[3] - b[2]));
    }
    sides.sort_by(f64::total_cmp);
    let span = (far[0] - origin[0]).max(far[1] - origin[1]);
    let grow = BOX_PAD * (1.0 + largest);
    // Cells far wider than any pad, and queries one cell wider on each side,
    // so rounding in the grown bounds can never hide a box that meets.
    let cell = sides[n / 2]
        .max(span / (n as f64).sqrt())
        .max(4.0 * grow)
        .max(f64::MIN_POSITIVE);
    let key = |x: f64, axis: usize| ((x - origin[axis]) / cell).floor() as i64;
    let cells_of = |b: [f64; 4], pad: f64| {
        (
            key(b[0] - pad, 0),
            key(b[1] + pad, 0),
            key(b[2] - pad, 1),
            key(b[3] + pad, 1),
        )
    };
    const MOST_CELLS: i64 = 64;
    let count = |(x0, x1, y0, y1): (i64, i64, i64, i64)| {
        (x1.saturating_sub(x0).saturating_add(1))
            .saturating_mul(y1.saturating_sub(y0).saturating_add(1))
    };
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    let mut always: Vec<usize> = Vec::new();
    for (index, b) in boxes.iter().enumerate() {
        let range = cells_of(*b, 0.0);
        if count(range) > MOST_CELLS {
            always.push(index);
            continue;
        }
        for x in range.0..=range.1 {
            for y in range.2..=range.3 {
                cells.entry((x, y)).or_default().push(index);
            }
        }
    }
    let mut partners: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut seen = vec![usize::MAX; n];
    let mut compared = 0u64;
    for (at, &index) in order.iter().enumerate() {
        let end_at = stop[at];
        if end_at <= at + 1 {
            continue;
        }
        // When the 1-D sweep window has <= 24 candidates, scanning it directly
        // avoids >= 9 HashMap cell lookups and deduplication overhead.
        if end_at - (at + 1) <= 24 {
            let left = boxes[index];
            for &other in &order[at + 1..end_at] {
                compared += 1;
                let pad = pad_of(index, other);
                let right = boxes[other];
                let meet = !(left[1] + pad < right[0]
                    || right[1] + pad < left[0]
                    || left[3] + pad < right[2]
                    || right[3] + pad < left[2]);
                if meet {
                    let (low, high) = if index < other {
                        (index, other)
                    } else {
                        (other, index)
                    };
                    partners[low].push(high);
                }
            }
            continue;
        }
        let mut consider = |other: usize, partners: &mut Vec<Vec<usize>>| {
            if seen[other] == index {
                return;
            }
            seen[other] = index;
            let other_at = position[other];
            if other_at <= at || other_at >= end_at {
                return;
            }
            compared += 1;
            let pad = pad_of(index, other);
            let (left, right) = (boxes[index], boxes[other]);
            let meet = !(left[1] + pad < right[0]
                || right[1] + pad < left[0]
                || left[3] + pad < right[2]
                || right[3] + pad < left[2]);
            if meet {
                let (low, high) = if index < other {
                    (index, other)
                } else {
                    (other, index)
                };
                partners[low].push(high);
            }
        };
        let range = cells_of(boxes[index], grow);
        let range = (
            range.0.saturating_sub(1),
            range.1.saturating_add(1),
            range.2.saturating_sub(1),
            range.3.saturating_add(1),
        );
        if count(range) > MOST_CELLS {
            // A long box: the sweep's own candidates.
            for &other in &order[at + 1..end_at] {
                consider(other, &mut partners);
            }
            continue;
        }
        for &other in &always {
            consider(other, &mut partners);
        }
        for x in range.0..=range.1 {
            for y in range.2..=range.3 {
                for &other in cells.get(&(x, y)).into_iter().flatten() {
                    consider(other, &mut partners);
                }
            }
        }
    }
    for list in &mut partners {
        list.sort_unstable();
    }
    DCEL_SPLIT_NS[6].fetch_add(compared, std::sync::atomic::Ordering::Relaxed);
    partners
}

/// The sweep form of [`overlapping_pairs`] (used for small or non-finite
/// box sets, and as the reference of the grid form).
fn overlapping_pairs_sweep(boxes: &[[f64; 4]]) -> Vec<Vec<usize>> {
    // Sweep along the axis the boxes overlap least on (total extent): long
    // segments along x made an x sweep compare every pair they span.
    let extent = |lo: usize, hi: usize| -> f64 {
        boxes
            .iter()
            .map(|b| b[hi] - b[lo])
            .filter(|d| d.is_finite())
            .sum()
    };
    let (lo, hi) = if extent(2, 3) < extent(0, 1) {
        (2, 3)
    } else {
        (0, 1)
    };
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|&left, &right| boxes[left][lo].total_cmp(&boxes[right][lo]));
    // Each box's largest finite |coordinate|, once: the pair's pad
    // (`box_pad`) is BOX_PAD x (1 + the larger of the two), the same value.
    let reach: Vec<f64> = boxes
        .iter()
        .map(|b| {
            b.iter()
                .filter(|value| value.is_finite())
                .fold(0.0_f64, |acc, value| acc.max(value.abs()))
        })
        .collect();
    let pad_of = |left: usize, right: usize| BOX_PAD * (1.0 + reach[left].max(reach[right]));
    let mut partners: Vec<Vec<usize>> = vec![Vec::new(); boxes.len()];
    let mut compared = 0u64;
    for (position, &index) in order.iter().enumerate() {
        for &other in &order[position + 1..] {
            compared += 1;
            let pad = pad_of(index, other);
            // `other` starts at or past `index` on the sweep axis; once it
            // starts beyond `index`'s end plus the pad, so does every later one.
            if boxes[other][lo] > boxes[index][hi] + pad {
                break;
            }
            let (left, right) = (boxes[index], boxes[other]);
            let meet = !(left[1] + pad < right[0]
                || right[1] + pad < left[0]
                || left[3] + pad < right[2]
                || right[3] + pad < left[2]);
            if meet {
                let (low, high) = if index < other {
                    (index, other)
                } else {
                    (other, index)
                };
                partners[low].push(high);
            }
        }
    }
    for list in &mut partners {
        list.sort_unstable();
    }
    DCEL_SPLIT_NS[6].fetch_add(compared, std::sync::atomic::Ordering::Relaxed);
    partners
}

fn separated(left: Option<[[f64; 2]; 4]>, right: Option<[[f64; 2]; 4]>) -> bool {
    let (Some(left), Some(right)) = (left, right) else {
        return false;
    };
    (0..4).any(|axis| left[axis][1] < right[axis][0] || right[axis][1] < left[axis][0])
}

fn junction_rays(arcs: &[ArcCertificate], point: Point2) -> (usize, Vec<f64>) {
    let mut angles = Vec::new();
    for arc in arcs {
        // A segment within POINT_TOL of the point has its padded box around it.
        if !boxes_meet(arc_box(arc), [point[0], point[0], point[1], point[1]]) {
            continue;
        }
        for segment in &arc.segments {
            if !point_on_segment(point, segment.from, segment.to, POINT_TOL) {
                // @allow(R2-silent-loss): a segment not through the junction is not a ray of it; this is a filter, not a drop
                continue;
            }
            for endpoint in [segment.from, segment.to] {
                let dx = endpoint[0] - point[0];
                let dy = endpoint[1] - point[1];
                if dx.abs() <= POINT_TOL && dy.abs() <= POINT_TOL {
                    continue;
                }
                let angle = dy.atan2(dx);
                if !angles
                    .iter()
                    .any(|existing: &f64| (existing - angle).abs() <= POINT_TOL)
                {
                    angles.push(angle);
                }
            }
        }
    }
    angles.sort_by(|left, right| left.total_cmp(right));
    (angles.len(), angles)
}

fn assign_face_preimages(
    dcel: &mut PlanarDcel,
    preimages: &[FacePreimage],
    holes: &[ExcisedHole],
) -> (usize, usize) {
    let mut certified = 0usize;
    let mut hole_faces = 0usize;
    for face in &mut dcel.faces {
        if !face.bounded {
            continue;
        }
        let mut covering = Vec::new();
        for (index, preimage) in preimages.iter().enumerate() {
            if point_in_box(face.seed, preimage.projected) {
                covering.push(index);
            }
        }
        let typed: Vec<usize> = covering
            .iter()
            .copied()
            .filter(|&index| {
                preimages
                    .get(index)
                    .is_some_and(|row| row.kind == LeafKind::TypedU)
            })
            .collect();
        let chosen = if typed.is_empty() {
            covering.first().copied().into_iter().collect()
        } else {
            vec![typed[0]]
        };
        let inside_hole = holes
            .iter()
            .any(|hole| point_in_box(face.seed, hole.projected));
        if inside_hole {
            hole_faces += 1;
        } else {
            certified += 1;
        }
        face.preimages = chosen;
    }
    (certified, hole_faces)
}

fn assign_signatures(dcel: &mut PlanarDcel, arcs: &[ArcCertificate]) -> usize {
    let count = dcel.faces.len();
    let mut adj: Vec<Vec<(usize, bool)>> = vec![Vec::new(); count];
    for edge in &dcel.edges {
        // @allow(R2-silent-loss): a domain-boundary edge carries no arc and therefore no cross-face signature
        let Some(arc_idx) = edge.arc else {
            continue;
        };
        let left_bounded = dcel.faces.get(edge.left_face).is_some_and(|f| f.bounded);
        let right_bounded = dcel.faces.get(edge.right_face).is_some_and(|f| f.bounded);
        if !left_bounded || !right_bounded || edge.left_face == edge.right_face {
            // @allow(R2-silent-loss): an unbounded face has no material side to propagate
            continue;
        }
        let flip = arcs.get(arc_idx).is_some_and(|a| a.flip);
        adj[edge.left_face].push((edge.right_face, flip));
        adj[edge.right_face].push((edge.left_face, flip));
    }
    let mut assigned: Vec<Option<u8>> = vec![None; count];
    let mut conflicts = 0usize;
    for start in 0..count {
        if assigned.get(start).is_some_and(|value| value.is_some()) {
            continue;
        }
        if let Some(slot) = assigned.get_mut(start) {
            *slot = Some(0);
        }
        let mut queue = vec![start];
        while let Some(current) = queue.pop() {
            let current_sign = assigned.get(current).copied().flatten().unwrap_or(0);
            for &(other, flip) in &adj[current] {
                let expected = current_sign ^ u8::from(flip);
                match assigned.get(other).copied().flatten() {
                    Some(sign) => {
                        if sign != expected {
                            conflicts += 1;
                        }
                    }
                    None => {
                        if let Some(slot) = assigned.get_mut(other) {
                            *slot = Some(expected);
                        }
                        queue.push(other);
                    }
                }
            }
        }
    }
    for (index, sign) in assigned.iter().enumerate() {
        if let Some(face) = dcel.faces.get_mut(index) {
            face.signature = sign.unwrap_or(0);
        }
    }
    conflicts
}

#[derive(Clone, Copy, Debug)]
struct RawSegment {
    a: Point2,
    b: Point2,
    arc: Option<usize>,
    segment: usize,
}

#[derive(Clone, Copy, Debug)]
struct HalfDart {
    from: usize,
    to: usize,
    twin: usize,
    next: usize,
}

/// Attaches every inner boundary cycle to the bounded face that contains it.
///
/// A closed arc ring that touches neither the domain boundary nor any other
/// arc is its own connected component. Its outward cycle has non-positive
/// area like the domain's outer cycle and was treated as unbounded, so the
/// face around the ring had no hole loop: its region overlapped the ring's
/// inside and every ring edge was used from one side only (ladder/16: the hoop
/// stay's footprint is a closed ring inside skin face 2885; 55 one-sided
/// edges). A non-positive cycle with no vertex on the domain boundary is such
/// a hole. It is attached to the smallest bounded face whose outer cycle
/// contains one of its vertices. A face seed that falls inside one of its
/// holes moves to a point just left of a hole edge, inside the face.
fn attach_holes(
    faces: &mut [DcelFace],
    vertices: &[Point2],
    ring: &[Point2],
    ring_index: &RingIndex<'_>,
) {
    let mut attach: Vec<(usize, Vec<usize>, Point2)> = Vec::new();
    for face in faces.iter() {
        if face.bounded || face.cycle.len() < 3 {
            continue;
        }
        // A dangling arc (a slit with free ends inside the face) gives a
        // there-and-back cycle of zero area; it is not a hole. A ring's
        // outward cycle encloses area.
        let area = polygon_area(&cycle_points(&face.cycle, vertices));
        let scale = ring_signed_area(ring).abs().max(f64::MIN_POSITIVE);
        if area >= -1.0e-12 * scale {
            // H-3: dimensionless fraction of the domain area
            continue;
        }
        let touches_domain = face.cycle.iter().any(|&vertex| {
            vertices
                .get(vertex)
                .is_some_and(|uv| ring_index.on_boundary(*uv, POINT_TOL))
        });
        if touches_domain {
            continue;
        }
        let Some(&a) = face.cycle.first() else {
            continue;
        };
        let Some(&corner) = vertices.get(a) else {
            continue;
        };
        // The hole shares no vertex with any other cycle, so each of its
        // vertices lies strictly inside the face that contains it, however
        // close the hole comes to that face's boundary. The containing face
        // is the smallest bounded face around a hole vertex, other than the
        // hole's own inside.
        let mut best: Option<(usize, f64)> = None;
        for (index, candidate) in faces.iter().enumerate() {
            if !candidate.bounded || candidate.cycle.contains(&a) {
                continue;
            }
            let polygon = cycle_points(&candidate.cycle, vertices);
            if !point_in_polygon(corner, &polygon) {
                continue;
            }
            let area = polygon_area(&polygon);
            if best.is_none_or(|(_, current)| area < current) {
                best = Some((index, area));
            }
        }
        let Some((index, _)) = best else {
            crate::boolean::witness::event("dcel", "hole_orphan"); // @witness(dcel.hole_orphan)
            continue;
        };
        // A point just left of a hole edge, inside the containing face: the
        // face's seed when its own seed falls inside the hole.
        let outer = cycle_points(&faces[index].cycle, vertices);
        let hole = cycle_points(&face.cycle, vertices);
        let count = hole.len();
        let probe_at = |k: usize, offset: f64| {
            let (pa, pb) = (hole[k], hole[(k + 1) % count]);
            [
                0.5 * (pa[0] + pb[0]) - (pb[1] - pa[1]) * offset,
                0.5 * (pa[1] + pb[1]) + (pb[0] - pa[0]) * offset,
            ]
        };
        // H-3: dimensionless offsets, fractions of the edge length.
        let probe = [1.0e-6, 1.0e-9, 1.0e-12]
            .iter()
            .flat_map(|&offset| (0..count).map(move |k| (k, offset)))
            .map(|(k, offset)| probe_at(k, offset))
            .find(|p| point_in_polygon(*p, &outer) && !point_in_polygon(*p, &hole))
            .unwrap_or(corner);
        attach.push((index, face.cycle.clone(), probe));
    }
    for (index, hole, probe) in attach {
        let Some(face) = faces.get_mut(index) else {
            // @allow(R2-silent-loss): the index came from enumerating faces; the else is unreachable
            continue;
        };
        let polygon = cycle_points(&hole, vertices);
        if point_in_polygon(face.seed, &polygon) {
            face.seed = probe;
        }
        face.holes.push(hole);
        crate::boolean::witness::event("dcel", "hole_attached"); // @witness(dcel.hole_attached)
    }
}

/// The segment marker of a hole cut (an arc-less, non-boundary DCEL edge).
pub const CUT_SEGMENT: usize = usize::MAX - 1;

#[cfg(test)]
fn build_dcel(arcs: &[ArcCertificate], domain: [Point2; 2], boundary: &[Point2]) -> PlanarDcel {
    build_dcel_with_splits(arcs, domain, boundary, &[], &[])
}

fn build_dcel_with_splits(
    arcs: &[ArcCertificate],
    domain: [Point2; 2],
    boundary: &[Point2],
    trim_holes: &[Vec<Point2>],
    ring_splits: &[Point2],
) -> PlanarDcel {
    let first = build_dcel_with(arcs, domain, boundary, trim_holes, &[], ring_splits);
    // A face with a hole is not a simple cell: R3 cells chain one loop and
    // R6 assembles one loop per face. Two cuts from the hole ring to the
    // face's outer cycle split it into two simple cells; the arrangement is
    // rebuilt with the cuts as ordinary edges.
    let mut cuts: Vec<RawSegment> = Vec::new();
    for face in first.faces.iter().filter(|face| face.bounded) {
        if face.holes.is_empty() {
            continue;
        }
        cut_face_holes(&first, face, &mut cuts);
    }
    if cuts.is_empty() {
        return first;
    }
    let second = build_dcel_with(arcs, domain, boundary, trim_holes, &cuts, ring_splits);
    if crate::boolean::dlog::on() {
        for cut in &cuts {
            crate::boolean::dlog::record("arrangement", "hole_cut")
                .outcome("cut")
                .text(|| format!("uv {:?} -> {:?}", cut.a, cut.b))
                .emit();
        }
        // a cut runs between existing vertices: any vertex the rebuild adds
        // is a point the cut created on another edge
        for v in &second.vertices {
            if !first.vertices.iter().any(|u| u == v) {
                crate::boolean::dlog::record("arrangement", "hole_cut_new_vertex")
                    .outcome("created")
                    .text(|| format!("uv {v:?}"))
                    .emit();
            }
        }
    }
    crate::boolean::witness::event_if(
        "dcel",
        "hole_after_cut",
        second.faces.iter().any(|face| !face.holes.is_empty()),
    ); // @witness(dcel.hole_after_cut)
    second
}

/// Attaches every hole of `face` to its outer boundary using pairwise
/// non-crossing, non-grazing vertex-to-vertex cuts (two cuts per hole).
///
/// Holes are attached in Prim order against the growing connected boundary
/// component (starting with `face.cycle`, then absorbing each attached hole's
/// vertices) while respecting all existing DCEL edges, all other holes, and
/// every cut already added for this face. Because every cut avoids all earlier
/// cuts and all DCEL edges/vertices, `build_dcel_with` introduces zero new
/// vertices and every cut edge separates two distinct simple faces (no fins).
fn cut_face_holes(dcel: &PlanarDcel, face: &DcelFace, cuts: &mut Vec<RawSegment>) {
    let point = |index: usize| dcel.vertices.get(index).copied();
    let mut degree = vec![0usize; dcel.vertices.len()];
    for edge in &dcel.edges {
        if let Some(slot) = degree.get_mut(edge.from) {
            *slot += 1;
        }
        if let Some(slot) = degree.get_mut(edge.to) {
            *slot += 1;
        }
    }
    let non_slit = |verts: &[usize]| -> Vec<usize> {
        let mut filtered: Vec<usize> = verts
            .iter()
            .copied()
            .filter(|&v| degree.get(v).copied().unwrap_or(0) >= 2)
            .collect();
        if filtered.is_empty() {
            filtered = verts.to_vec();
        }
        filtered.sort_unstable();
        filtered.dedup();
        filtered
    };
    let outer_polygon = cycle_points(&face.cycle, &dcel.vertices);
    let hole_polygons: Vec<Vec<Point2>> = face
        .holes
        .iter()
        .map(|h| cycle_points(h, &dcel.vertices))
        .collect();
    // Never attach a hole cut to a degree-1 dangling slit tip: doing so turns
    // a removable slit into a non-slit edge with no trace partner (R4
    // `partnerless_edges` refusal on faces with holes + dangling slits).
    let mut attached: Vec<usize> = non_slit(&face.cycle);

    let mut face_cuts: Vec<(usize, usize)> = Vec::new();
    let mut remaining: Vec<usize> = (0..face.holes.len()).collect();

    while !remaining.is_empty() {
        // Order remaining holes by their shortest vertex-to-attached distance
        // (Prim order) so holes closest to the connected boundary attach first
        // and never block or get blocked by farther holes.
        let mut order: Vec<(f64, usize)> = remaining
            .iter()
            .map(|&hi| {
                let mut best = f64::INFINITY;
                for &hv in &non_slit(&face.holes[hi]) {
                    let Some(hp) = point(hv) else { continue };
                    for &av in &attached {
                        let Some(ap) = point(av) else { continue };
                        let d2 = (hp[0] - ap[0]).powi(2) + (hp[1] - ap[1]).powi(2);
                        if d2 < best {
                            best = d2;
                        }
                    }
                }
                (best, hi)
            })
            .collect();
        order.sort_by(|l, r| l.0.total_cmp(&r.0).then(l.1.cmp(&r.1)));

        let mut attached_any = false;
        for &(_, hi) in &order {
            let hole = non_slit(&face.holes[hi]);
            let started = std::time::Instant::now();
            let found = hole_cuts_against(
                dcel,
                &outer_polygon,
                &hole_polygons,
                &attached,
                &face_cuts,
                &hole,
            );
            crate::boolean::dlog::timed("arrangement", "hole_cuts", started)
                .outcome(if found.is_some() { "cut" } else { "failed" })
                .text(|| {
                    format!(
                        "hole ring {} outer cycle {} edges {}",
                        hole.len(),
                        face.cycle.len(),
                        dcel.edges.len()
                    )
                })
                .emit();
            if let Some(((h0, o0), (h1, o1))) = found {
                if let (Some(a0), Some(b0), Some(a1), Some(b1)) =
                    (point(h0), point(o0), point(h1), point(o1))
                {
                    face_cuts.push((h0, o0));
                    face_cuts.push((h1, o1));
                    for (a, b) in [(a0, b0), (a1, b1)] {
                        cuts.push(RawSegment {
                            a,
                            b,
                            arc: None,
                            segment: CUT_SEGMENT,
                        });
                    }
                    crate::boolean::witness::event("dcel", "hole_cut"); // @witness(dcel.hole_cut)
                    attached.extend(hole.iter().copied());
                    attached.sort_unstable();
                    attached.dedup();
                    remaining.retain(|&idx| idx != hi);
                    attached_any = true;
                    break;
                }
            }
        }
        if !attached_any {
            for _ in &remaining {
                crate::boolean::witness::event("dcel", "hole_cut_failed"); // @witness(dcel.hole_cut_failed)
            }
            break;
        }
    }
}

/// Two non-crossing, non-grazing cuts from `hole` to `attached` vertices,
/// avoiding every DCEL edge, every hole interior, and every previously added
/// cut in `existing_cuts`.
fn hole_cuts_against(
    dcel: &PlanarDcel,
    outer_polygon: &[Point2],
    hole_polygons: &[Vec<Point2>],
    attached: &[usize],
    existing_cuts: &[(usize, usize)],
    hole: &[usize],
) -> Option<((usize, usize), (usize, usize))> {
    let point = |index: usize| dcel.vertices.get(index).copied();
    let mut ring: Vec<usize> = hole.to_vec();
    ring.sort_unstable();
    ring.dedup();
    // True when `p` lies on or within `eps` of the closed segment `a -> b`.
    let on_segment = |p: Point2, a: Point2, b: Point2| -> bool {
        let abx = b[0] - a[0];
        let aby = b[1] - a[1];
        let len2 = abx * abx + aby * aby;
        if len2 <= 1.0e-30 {
            return (p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2) <= 1.0e-22;
        }
        let apx = p[0] - a[0];
        let apy = p[1] - a[1];
        let t = (apx * abx + apy * aby) / len2;
        if !(-1.0e-9..=1.0 + 1.0e-9).contains(&t) {
            return false;
        }
        let cx = a[0] + t.clamp(0.0, 1.0) * abx;
        let cy = a[1] + t.clamp(0.0, 1.0) * aby;
        let d2 = (p[0] - cx).powi(2) + (p[1] - cy).powi(2);
        d2 <= (1.0e-11_f64).powi(2).max(1.0e-20 * len2)
    };
    // True when segment `(a, b)` intersects, overlaps, or grazes `(c, d)`.
    let segments_conflict = |from: usize, to: usize, e0: usize, e1: usize| -> bool {
        if (from == e0 && to == e1) || (from == e1 && to == e0) {
            return true;
        }
        let (Some(a), Some(b), Some(c), Some(d)) = (point(from), point(to), point(e0), point(e1))
        else {
            return false;
        };
        if from == e0 || from == e1 || to == e0 || to == e1 {
            // Sharing one endpoint is allowed unless the two segments overlap
            // collinearly (one other endpoint lies on the other segment).
            let other_e = if e0 == from || e0 == to { d } else { c };
            let other_s = if from == e0 || from == e1 { b } else { a };
            return on_segment(other_e, a, b) || on_segment(other_s, c, d);
        }
        let (o1, o2, o3, o4) = (
            orient2d_direct(a, b, c),
            orient2d_direct(a, b, d),
            orient2d_direct(c, d, a),
            orient2d_direct(c, d, b),
        );
        if o1 != CertifiedSign::Zero
            && o2 != CertifiedSign::Zero
            && o1 != o2
            && o3 != CertifiedSign::Zero
            && o4 != CertifiedSign::Zero
            && o3 != o4
        {
            return true;
        }
        on_segment(c, a, b) || on_segment(d, a, b) || on_segment(a, c, d) || on_segment(b, c, d)
    };
    let clear = |from: usize, to: usize, extra: Option<(usize, usize)>| -> bool {
        let (Some(a), Some(b)) = (point(from), point(to)) else {
            return false;
        };
        let middle = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
        if !point_in_polygon(middle, outer_polygon)
            || hole_polygons.iter().any(|hp| point_in_polygon(middle, hp))
        {
            return false;
        }
        if dcel
            .edges
            .iter()
            .any(|edge| segments_conflict(from, to, edge.from, edge.to))
        {
            return false;
        }
        if existing_cuts
            .iter()
            .any(|&(c0, c1)| segments_conflict(from, to, c0, c1))
        {
            return false;
        }
        if let Some((c0, c1)) = extra {
            if segments_conflict(from, to, c0, c1) {
                return false;
            }
        }
        true
    };
    // The candidates are every (hole vertex, attached vertex) pair in order of
    // squared distance, then hole, then attached index; the cuts are the first
    // clear ones. They are visited band by band (squared distance in
    // (previous r^2, r^2], r doubling), each band gathered from a grid of the
    // attached vertices and sorted by that key: the same order as sorting every
    // pair, without forming the ring x outer product (28.8M pairs, ~10 s, on
    // a 2832-vertex hole in a 10155-vertex face).
    let ring_set: std::collections::HashSet<usize> = ring.iter().copied().collect();
    let holes: Vec<(usize, Point2)> = ring.iter().filter_map(|&h| Some((h, point(h)?))).collect();
    let outers: Vec<(usize, Point2)> = attached
        .iter()
        .filter(|o| !ring_set.contains(o))
        .filter_map(|&o| Some((o, point(o)?)))
        .collect();
    if holes.is_empty() || outers.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (_, p) in holes.iter().chain(&outers) {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let diagonal2 = (hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2);
    let cell =
        ((hi[0] - lo[0]).max(hi[1] - lo[1]) / (outers.len() as f64).sqrt()).max(f64::MIN_POSITIVE);
    let cell_of = |p: Point2| {
        (
            ((p[0] - lo[0]) / cell).floor() as i64,
            ((p[1] - lo[1]) / cell).floor() as i64,
        )
    };
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> =
        std::collections::HashMap::new();
    for (index, (_, p)) in outers.iter().enumerate() {
        grid.entry(cell_of(*p)).or_default().push(index);
    }
    let first = |accept: &dyn Fn(usize, usize) -> bool| -> Option<(usize, usize)> {
        let mut below = -1.0f64;
        let mut radius = cell;
        loop {
            let r2 = radius * radius;
            let mut band: Vec<(f64, usize, usize)> = Vec::new();
            let span = (radius / cell).ceil() as i64;
            for &(h, a) in &holes {
                let (cx, cy) = cell_of(a);
                for x in cx - span..=cx + span {
                    for y in cy - span..=cy + span {
                        for &index in grid.get(&(x, y)).into_iter().flatten() {
                            let (o, b) = outers[index];
                            let d2 = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
                            if d2 > below && d2 <= r2 {
                                band.push((d2, h, o));
                            }
                        }
                    }
                }
            }
            band.sort_by(|left, right| {
                left.0
                    .total_cmp(&right.0)
                    .then(left.1.cmp(&right.1))
                    .then(left.2.cmp(&right.2))
            });
            if let Some(&(_, h, o)) = band.iter().find(|&&(_, h, o)| accept(h, o)) {
                return Some((h, o));
            }
            if r2 >= diagonal2 {
                return None;
            }
            below = r2;
            radius *= 2.0;
        }
    };
    let (h0, o0) = first(&|h, o| clear(h, o, None))?;
    let (h1, o1) = first(&|h, o| h != h0 && o != o0 && clear(h, o, Some((h0, o0))))
        .or_else(|| first(&|h, o| h != h0 && clear(h, o, Some((h0, o0)))))?;
    Some(((h0, o0), (h1, o1)))
}

fn build_dcel_with(
    arcs: &[ArcCertificate],
    domain: [Point2; 2],
    boundary: &[Point2],
    trim_holes: &[Vec<Point2>],
    cuts: &[RawSegment],
    ring_splits: &[Point2],
) -> PlanarDcel {
    let section = std::time::Instant::now();
    let mut segments: Vec<RawSegment> = Vec::new();
    let ring = boundary_ring(domain, boundary);
    let ring_index = RingIndex::new(&ring);
    let corner_count = ring.len();
    // Arc ends and direct boundary split points that lie on the outer ring.
    // Each one is inserted as a split of the ring segment it lies on (below),
    // not left to the segment intersection test: on a side that is not
    // axis-aligned (a cap triangle's diagonal `u = v`) an end exactly on the
    // side can round to a parameter just outside `[0, 1]` and be missed,
    // leaving the arc a slit.
    let mut ring_ends: Vec<Point2> = ring_splits.to_vec();
    for (index, &a) in ring.iter().enumerate() {
        let Some(&b) = ring.get((index + 1) % corner_count) else {
            continue;
        };
        segments.push(RawSegment {
            a,
            b,
            arc: None,
            segment: index,
        });
    }
    // Authored trim hole rims enter as boundary segments (`arc: None`) so
    // intersecting trace arcs split cleanly on hole edges and hole interiors
    // are excluded from bounded cells below.
    let mut hole_seg_idx = corner_count;
    for hole in trim_holes {
        let hn = hole.len();
        if hn < 3 {
            continue;
        }
        for i in 0..hn {
            let a = hole[i];
            let b = hole[(i + 1) % hn];
            if !close_points(a, b) {
                segments.push(RawSegment {
                    a,
                    b,
                    arc: None,
                    segment: hole_seg_idx,
                });
                hole_seg_idx += 1;
            }
        }
    }
    for arc in arcs {
        for &vertex in &arc.vertices {
            if ring_index.on_boundary(vertex, POINT_TOL) {
                ring_ends.push(vertex);
            }
        }
        for (segment, pair) in arc.vertices.windows(2).enumerate() {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if a == b {
                continue;
            }
            segments.push(RawSegment {
                a,
                b,
                arc: Some(arc.index),
                segment,
            });
        }
        if arc.vertices.first() == arc.vertices.last() {
            continue;
        }
        let Some(&first) = arc.vertices.first() else {
            continue;
        };
        let Some(&last) = arc.vertices.last() else {
            continue;
        };
        let tolerance = arc.tube_radius.max(POINT_TOL);
        for endpoint in [first, last] {
            if ring_index.on_boundary(endpoint, POINT_TOL) {
                continue;
            }
            crate::boolean::witness::event("dcel", "nearest_boundary_search"); // @witness(dcel.nearest_boundary_search)
            let target = ring_index.nearest(endpoint).1;
            let distance =
                ((target[0] - endpoint[0]).powi(2) + (target[1] - endpoint[1]).powi(2)).sqrt();
            if distance > tolerance {
                crate::boolean::witness::event("dcel", "bridge_skipped"); // @witness(dcel.bridge_skipped)
                continue;
            }
            if distance > POINT_TOL {
                crate::boolean::witness::event("dcel", "bridge_inserted");
                crate::boolean::witness::margin("dcel.bridge_inserted", distance, tolerance); // @witness(dcel.bridge_inserted)
                segments.push(RawSegment {
                    a: endpoint,
                    b: target,
                    arc: None,
                    segment: usize::MAX,
                });
            }
        }
    }

    segments.extend(cuts.iter().copied());
    let mut split_clock = section;
    split_lap(0, &mut split_clock);

    let mut splits: Vec<Vec<(f64, Point2)>> = segments
        .iter()
        .map(|segment| vec![(0.0, segment.a), (1.0, segment.b)])
        .collect();
    for &end in &ring_ends {
        for index in ring_index.segments_within(end, POINT_TOL) {
            let Some(segment) = segments.get(index).copied() else {
                continue;
            };
            let foot = closest_on_segment(end, segment.a, segment.b);
            let offset = sub(foot, end);
            if dot2(offset, offset).sqrt() > POINT_TOL {
                continue;
            }
            if let (Some(parameter), Some(list)) = (
                segment_parameter(segment.a, segment.b, end),
                splits.get_mut(index),
            ) {
                list.push((parameter, end));
                crate::boolean::witness::event("dcel", "ring_end_inserted"); // @witness(dcel.ring_end_inserted)
            }
        }
    }
    split_lap(1, &mut split_clock);
    let partners = overlapping_pairs(
        &segments
            .iter()
            .map(|segment| segment_box(segment.a, segment.b))
            .collect::<Vec<_>>(),
    );
    split_lap(2, &mut split_clock);
    DCEL_SPLIT_NS[5].fetch_add(
        partners.iter().map(Vec::len).sum::<usize>() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    for (first, seconds) in partners.iter().enumerate() {
        for &second in seconds {
            let left = segments[first];
            let right = segments[second];
            if left.arc.is_some() && left.arc == right.arc {
                let adjacent = left.segment.abs_diff(right.segment) <= 1
                    || left.segment == usize::MAX
                    || right.segment == usize::MAX;
                if adjacent {
                    continue;
                }
            }
            match intersect_segments(left.a, left.b, right.a, right.b) {
                Hit::None => {}
                Hit::Overlap => {
                    let left_pts: Vec<Point2> = splits[first].iter().map(|&(_, p)| p).collect();
                    let right_pts: Vec<Point2> = splits[second].iter().map(|&(_, p)| p).collect();
                    for candidate in right_pts {
                        if let Some(parameter) = segment_parameter(left.a, left.b, candidate) {
                            if let Some(list) = splits.get_mut(first) {
                                list.push((parameter, candidate));
                            }
                        }
                    }
                    for candidate in left_pts {
                        if let Some(parameter) = segment_parameter(right.a, right.b, candidate) {
                            if let Some(list) = splits.get_mut(second) {
                                list.push((parameter, candidate));
                            }
                        }
                    }
                }
                Hit::Point(mut point) => {
                    let mut endpoint: Option<(Point2, f64)> = None;
                    for candidate in [left.a, left.b, right.a, right.b] {
                        if close_points(candidate, point) {
                            let dx = candidate[0] - point[0];
                            let dy = candidate[1] - point[1];
                            let distance = dx * dx + dy * dy;
                            if endpoint.map_or(true, |(_, best)| distance < best) {
                                endpoint = Some((candidate, distance));
                            }
                        }
                    }
                    if let Some((candidate, _)) = endpoint {
                        point = candidate;
                    }
                    if let Some(parameter) = segment_parameter(left.a, left.b, point) {
                        if let Some(list) = splits.get_mut(first) {
                            list.push((parameter, point));
                        }
                    }
                    if let Some(parameter) = segment_parameter(right.a, right.b, point) {
                        if let Some(list) = splits.get_mut(second) {
                            list.push((parameter, point));
                        }
                    }
                }
            }
        }
    }

    split_lap(3, &mut split_clock);
    let mut points: Vec<Point2> = Vec::new();
    for (index, _segment) in segments.iter().enumerate() {
        let Some(list) = splits.get_mut(index) else {
            continue;
        };
        list.sort_by(|left, right| {
            left.0
                .total_cmp(&right.0)
                .then_with(|| compare_points(left.1, right.1))
        });
        let mut merged: Vec<(f64, Point2)> = Vec::with_capacity(list.len());
        for &(parameter, point) in list.iter() {
            if let Some((last_parameter, last_point)) = merged.last().copied() {
                if close_points(last_point, point) {
                    let last_is_endpoint = last_parameter == 0.0 || last_parameter == 1.0;
                    let current_is_endpoint = parameter == 0.0 || parameter == 1.0;
                    if !last_is_endpoint && current_is_endpoint {
                        if let Some(slot) = merged.last_mut() {
                            *slot = (parameter, point);
                        }
                    }
                    continue;
                }
            }
            merged.push((parameter, point));
        }
        *list = merged;
        points.extend(list.iter().map(|&(_, point)| point));
    }
    split_lap(4, &mut split_clock);
    DCEL_STEP_NS[0].fetch_add(
        section.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    let section = std::time::Instant::now();
    let vertices = canonical_points(&points);
    let vertex_grid = VertexGrid2D::new(&vertices);
    let duplicates = duplicate_vertex_identities_in(arcs, &vertices, &vertex_grid);
    crate::boolean::witness::event_by("dcel", "dup_vertex_ids", duplicates as u64); // @witness(dcel.dup_vertex_ids)
    DCEL_DUP_ID_TOTAL.fetch_add(duplicates, std::sync::atomic::Ordering::Relaxed);
    DCEL_STEP_NS[1].fetch_add(
        section.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    let section = std::time::Instant::now();
    let mut edges: Vec<(usize, usize, Option<usize>, usize)> = Vec::new();
    let mut also_arcs: Vec<Vec<usize>> = Vec::new();
    let mut also_segments: Vec<Vec<(usize, usize)>> = Vec::new();
    let mut edge_slot: rustc_hash::FxHashMap<(usize, usize), usize> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(segments.len(), Default::default());
    let mut index_margins = crate::boolean::witness::MarginRecord::default();
    let mut indices: Vec<usize> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let Some(list) = splits.get(index) else {
            continue;
        };
        indices.clear();
        for &(_, point) in list.iter() {
            let Some(vertex) = vertex_grid.find(&vertices, point, &mut index_margins) else {
                continue;
            };
            if indices.last() != Some(&vertex) {
                indices.push(vertex);
            }
        }
        for pair in indices.windows(2) {
            let (Some(&from), Some(&to)) = (pair.first(), pair.get(1)) else {
                continue;
            };
            if from == to {
                continue;
            }
            let key = if from < to { (from, to) } else { (to, from) };
            if let Some(&slot) = edge_slot.get(&key) {
                let existing = &mut edges[slot];
                match (existing.2, segment.arc) {
                    (None, Some(_)) => *existing = (key.0, key.1, segment.arc, segment.segment),
                    (Some(kept), Some(arc)) => {
                        if kept != arc && !also_arcs[slot].contains(&arc) {
                            also_arcs[slot].push(arc);
                        }
                        if !(kept == arc && existing.3 == segment.segment)
                            && !also_segments[slot].contains(&(arc, segment.segment))
                        {
                            also_segments[slot].push((arc, segment.segment));
                        }
                    }
                    _ => {}
                }
            } else {
                edge_slot.insert(key, edges.len());
                edges.push((key.0, key.1, segment.arc, segment.segment));
                also_arcs.push(Vec::new());
                also_segments.push(Vec::new());
            }
        }
    }
    crate::boolean::witness::margin_merge("dcel.vertex_index", &index_margins);

    let mut half_edges: Vec<HalfDart> = Vec::with_capacity(edges.len() * 2);
    for (from, to, _, _) in &edges {
        let index = half_edges.len();
        half_edges.push(HalfDart {
            from: *from,
            to: *to,
            twin: index + 1,
            next: usize::MAX,
        });
        half_edges.push(HalfDart {
            from: *to,
            to: *from,
            twin: index,
            next: usize::MAX,
        });
    }
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); vertices.len()];
    for (index, half) in half_edges.iter().enumerate() {
        if let Some(list) = outgoing.get_mut(half.from) {
            list.push(index);
        }
    }
    for list in &mut outgoing {
        list.sort_by(|left, right| {
            let angle_left = dart_angle(half_edges.get(*left), &vertices);
            let angle_right = dart_angle(half_edges.get(*right), &vertices);
            angle_left
                .partial_cmp(&angle_right)
                .unwrap_or(Ordering::Equal)
                .then(left.cmp(right))
        });
    }
    for index in 0..half_edges.len() {
        let Some(half) = half_edges.get(index).copied() else {
            continue;
        };
        let tail = half.to;
        let twin = half.twin;
        let Some(list) = outgoing.get(tail) else {
            continue;
        };
        let position = list
            .iter()
            .position(|&candidate| candidate == twin)
            .unwrap_or(0);
        let previous = if position == 0 {
            list.len().saturating_sub(1)
        } else {
            position - 1
        };
        let next = list.get(previous).copied();
        if let (Some(slot), Some(next)) = (half_edges.get_mut(index), next) {
            slot.next = next;
        }
    }

    let mut visited = vec![false; half_edges.len()];
    let mut cycle_of_dart = vec![0usize; half_edges.len()];
    let mut cycles: Vec<Vec<usize>> = Vec::new();
    for start in 0..half_edges.len() {
        if visited.get(start).copied().unwrap_or(true) {
            continue;
        }
        let mut cycle = Vec::new();
        let mut current = start;
        let face = cycles.len();
        loop {
            if current >= half_edges.len() {
                break;
            }
            if let Some(slot) = visited.get_mut(current) {
                *slot = true;
            }
            if let Some(slot) = cycle_of_dart.get_mut(current) {
                *slot = face;
            }
            if let Some(half) = half_edges.get(current) {
                cycle.push(half.from);
                current = half.next;
            }
            if current == start || current == usize::MAX {
                break;
            }
        }
        cycles.push(cycle);
    }

    DCEL_STEP_NS[2].fetch_add(
        section.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    let section = std::time::Instant::now();
    let mut faces = Vec::with_capacity(cycles.len());
    for cycle in &cycles {
        let polygon = cycle_points(cycle, &vertices);
        let area = polygon_area(&polygon);
        // A simple cycle (>= 3 distinct vertices) whose area is within
        // rounding of zero is a real but degenerate cell (three nearly
        // collinear arc crossings): its sign is noise, and dropping it would
        // leave its neighbours' 1-cells along it unpaired. A slit
        // (X -> Y -> X, repeated vertices) is not such a cycle.
        let domain_area = ((domain[1][0] - domain[0][0]) * (domain[1][1] - domain[0][1]))
            .abs()
            .max(f64::MIN_POSITIVE);
        let distinct = {
            let mut sorted = cycle.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len() == cycle.len()
        };
        let degenerate_cell = !(area > 0.0)
            && area.abs() <= 1.0e-12 * domain_area // H-3: dimensionless fraction of the domain area
            && cycle.len() >= 3
            && distinct;
        crate::boolean::witness::event_if("dcel", "degenerate_cell_kept", degenerate_cell); // @witness(dcel.degenerate_cell_kept)
        let mut bounded = area > 0.0 || degenerate_cell;
        let seed = if bounded {
            face_seed(&polygon, domain)
        } else {
            crate::boolean::witness::event("dcel", "unbounded_face_seed"); // @witness(dcel.unbounded_face_seed)
            [domain[0][0] - 1.0, domain[0][1] - 1.0]
        };
        if bounded
            && trim_holes
                .iter()
                .any(|h| h.len() >= 3 && point_in_polygon(seed, h))
        {
            bounded = false;
        }
        faces.push(DcelFace {
            cycle: cycle.clone(),
            seed,
            bounded,
            signature: 0,
            preimages: Vec::new(),
            holes: Vec::new(),
        });
    }
    DCEL_STEP_NS[3].fetch_add(
        section.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );
    let section = std::time::Instant::now();
    attach_holes(&mut faces, &vertices, &ring, &ring_index);
    DCEL_STEP_NS[4].fetch_add(
        section.elapsed().as_nanos() as u64,
        std::sync::atomic::Ordering::Relaxed,
    );

    let dcel_edges = edges
        .iter()
        .enumerate()
        .map(|(index, (from, to, arc, segment))| {
            let left_face = match cycle_of_dart.get(index * 2).copied() {
                Some(face) => face,
                None => {
                    crate::boolean::witness::event("dcel", "edge_left_face_missing"); // @witness(dcel.edge_left_face_missing)
                    usize::MAX
                }
            };
            let right_face = match cycle_of_dart.get(index * 2 + 1).copied() {
                Some(face) => face,
                None => {
                    crate::boolean::witness::event("dcel", "edge_right_face_missing"); // @witness(dcel.edge_right_face_missing)
                    usize::MAX
                }
            };
            DcelEdge {
                from: *from,
                to: *to,
                arc: *arc,
                also_arcs: also_arcs[index].clone(),
                also_segments: also_segments[index].clone(),
                segment: *segment,
                left_face,
                right_face,
            }
        })
        .collect();

    PlanarDcel {
        vertices,
        edges: dcel_edges,
        faces,
    }
}

fn dart_angle(dart: Option<&HalfDart>, vertices: &[Point2]) -> f64 {
    let Some(dart) = dart else {
        return 0.0;
    };
    let from = vertices.get(dart.from).copied().unwrap_or([0.0, 0.0]);
    let to = vertices.get(dart.to).copied().unwrap_or([0.0, 0.0]);
    (to[1] - from[1]).atan2(to[0] - from[0])
}

/// Exact 2-D cell key for spatial hashing at cell width `FAR_WINDOW`.
/// Returns `None` if either coordinate is non-finite or would overflow `i64`.
#[inline]
fn far_grid_cell(point: Point2) -> Option<(i64, i64)> {
    let fx = (point[0] / FAR_WINDOW).floor();
    let fy = (point[1] / FAR_WINDOW).floor();
    if !fx.is_finite() || !fy.is_finite() || fx.abs() > 4.0e18 || fy.abs() > 4.0e18 {
        return None;
    }
    Some((fx as i64, fy as i64))
}

/// 2-D spatial hash index over canonical DCEL vertices (cell width `FAR_WINDOW`).
/// Probing the 3x3 cell neighborhood visits every vertex within `FAR_WINDOW` in
/// O(1) expected time even when thousands of vertices lie along a near-iso-`u` curve.
struct VertexGrid2D {
    cells: Option<rustc_hash::FxHashMap<(i64, i64), Vec<usize>>>,
}

impl VertexGrid2D {
    fn new(vertices: &[Point2]) -> Self {
        if vertices.len() <= 64 {
            return Self { cells: None };
        }
        let mut cells: rustc_hash::FxHashMap<(i64, i64), Vec<usize>> =
            rustc_hash::FxHashMap::with_capacity_and_hasher(vertices.len(), Default::default());
        for (idx, &v) in vertices.iter().enumerate() {
            let Some(cell) = far_grid_cell(v) else {
                return Self { cells: None };
            };
            cells.entry(cell).or_default().push(idx);
        }
        Self { cells: Some(cells) }
    }

    fn find(
        &self,
        vertices: &[Point2],
        point: Point2,
        margins: &mut crate::boolean::witness::MarginRecord,
    ) -> Option<usize> {
        let Some(cells) = &self.cells else {
            return vertex_index_in(vertices, point, margins);
        };
        let Some((cx, cy)) = far_grid_cell(point) else {
            return vertex_index_in(vertices, point, margins);
        };
        let mut checked = 0usize;
        let mut best: Option<(usize, f64)> = None;
        for dx_c in -1..=1 {
            for dy_c in -1..=1 {
                let Some(bucket) = cells.get(&(cx + dx_c, cy + dy_c)) else {
                    continue;
                };
                for &index in bucket {
                    let candidate = vertices[index];
                    let dx = candidate[0] - point[0];
                    let dy = candidate[1] - point[1];
                    if dx.abs() > FAR_WINDOW || dy.abs() > FAR_WINDOW {
                        continue;
                    }
                    checked += 1;
                    let distance = dx * dx + dy * dy;
                    margins.record(dx.abs().max(dy.abs()), POINT_TOL); // @witness(dcel.vertex_index)
                    if dx.abs() <= POINT_TOL && dy.abs() <= POINT_TOL {
                        match best {
                            Some((best_index, best_distance))
                                if best_distance < distance
                                    || (best_distance == distance && best_index < index) => {}
                            _ => best = Some((index, distance)),
                        }
                    }
                }
            }
        }
        margins.record_far((vertices.len().saturating_sub(checked)) as u64);
        best.map(|(index, _)| index)
    }
}

/// Deduplicates 2-D points within `POINT_TOL` in sorted `(u, v)` order using a
/// 2-D spatial hash grid of width `FAR_WINDOW` for O(N) lookups even on
/// near-constant-`u` curves.
fn canonical_points(points: &[Point2]) -> Vec<Point2> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|left, right| compare_points(*left, *right));
    let mut out: Vec<Point2> = Vec::with_capacity(sorted.len());
    let mut chained = 0usize;
    let mut margins = crate::boolean::witness::MarginRecord::default();
    let use_grid = sorted.len() > 64 && sorted.iter().all(|&p| far_grid_cell(p).is_some());
    if use_grid {
        let mut grid: rustc_hash::FxHashMap<(i64, i64), Vec<usize>> =
            rustc_hash::FxHashMap::with_capacity_and_hasher(sorted.len(), Default::default());
        for point in sorted {
            let (cx, cy) = match far_grid_cell(point) {
                Some(c) => c,
                None => continue,
            };
            let mut checked = 0usize;
            let mut nearest: Option<(usize, f64)> = None;
            let mut within = 0usize;
            for dx_c in -1..=1 {
                for dy_c in -1..=1 {
                    let Some(bucket) = grid.get(&(cx + dx_c, cy + dy_c)) else {
                        continue;
                    };
                    for &index in bucket {
                        let vertex = out[index];
                        let dx_abs = (vertex[0] - point[0]).abs();
                        let dy_abs = (vertex[1] - point[1]).abs();
                        if dx_abs > FAR_WINDOW || dy_abs > FAR_WINDOW {
                            continue;
                        }
                        checked += 1;
                        margins.record(dx_abs.max(dy_abs), POINT_TOL); // @witness(dcel.merge_margin)
                        if close_points(vertex, point) {
                            within += 1;
                            let dx = vertex[0] - point[0];
                            let dy = vertex[1] - point[1];
                            let distance = dx * dx + dy * dy;
                            match nearest {
                                Some((best_idx, best))
                                    if best < distance
                                        || (best == distance && best_idx < index) => {}
                                _ => nearest = Some((index, distance)),
                            }
                        }
                    }
                }
            }
            margins.record_far((out.len().saturating_sub(checked)) as u64);
            if within >= 2 {
                chained += 1;
            }
            if nearest.is_none() {
                let idx = out.len();
                out.push(point);
                grid.entry((cx, cy)).or_default().push(idx);
            }
        }
        crate::boolean::witness::margin_merge("dcel.merge_margin", &margins);
        DCEL_CHAINED_TOTAL.fetch_add(chained, std::sync::atomic::Ordering::Relaxed);
        return out;
    }
    let mut start = 0usize;
    for point in sorted {
        while start < out.len() && point[0] - out[start][0] > FAR_WINDOW {
            start += 1;
        }
        let mut far = start;
        let mut nearest: Option<(usize, f64)> = None;
        let mut within = 0usize;
        for (offset, &vertex) in out[start..].iter().enumerate() {
            let index = start + offset;
            let dy_abs = (vertex[1] - point[1]).abs();
            if dy_abs > FAR_WINDOW {
                far += 1;
                continue;
            }
            margins.record((vertex[0] - point[0]).abs().max(dy_abs), POINT_TOL); // @witness(dcel.merge_margin)
            if close_points(vertex, point) {
                within += 1;
                let dx = vertex[0] - point[0];
                let dy = vertex[1] - point[1];
                let distance = dx * dx + dy * dy;
                match nearest {
                    Some((_, best)) if best <= distance => {}
                    _ => nearest = Some((index, distance)),
                }
            }
        }
        margins.record_far(far as u64);
        if within >= 2 {
            chained += 1;
        }
        if nearest.is_none() {
            out.push(point);
        }
    }
    crate::boolean::witness::margin_merge("dcel.merge_margin", &margins);
    DCEL_CHAINED_TOTAL.fetch_add(chained, std::sync::atomic::Ordering::Relaxed);
    out
}

/// @rep(entity=DcelV, form=duplicate_identity_count, role=authoritative)
/// Counts the identities that occur as more than one DCEL vertex. The count is
/// read from the identities the arcs carry, never from uv proximity.
fn duplicate_vertex_identities_in(
    arcs: &[ArcCertificate],
    vertices: &[Point2],
    grid: &VertexGrid2D,
) -> usize {
    let mut first_vertex: rustc_hash::FxHashMap<u64, usize> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(vertices.len(), Default::default());
    let mut margins = crate::boolean::witness::MarginRecord::default();
    let mut duplicates = 0usize;
    for arc in arcs {
        if arc.ids.len() != arc.vertices.len() {
            continue;
        }
        for (&identity, &point) in arc.ids.iter().zip(arc.vertices.iter()) {
            if let Some(index) = grid.find(vertices, point, &mut margins) {
                match first_vertex.entry(identity) {
                    std::collections::hash_map::Entry::Vacant(e) => {
                        e.insert(index);
                    }
                    std::collections::hash_map::Entry::Occupied(mut e) => {
                        let prev = *e.get();
                        if prev != index && prev != usize::MAX {
                            *e.get_mut() = usize::MAX;
                            duplicates += 1;
                        }
                    }
                }
            }
        }
    }
    crate::boolean::witness::margin_merge("dcel.vertex_index", &margins);
    duplicates
}

/// The DCEL vertex for `point`, over `vertices` sorted by `u`: binary search
/// to the `[u - FAR_WINDOW, u + FAR_WINDOW]` slice, returning the nearest
/// vertex within `POINT_TOL`, ties to the lowest index.
fn vertex_index_in(
    vertices: &[Point2],
    point: Point2,
    margins: &mut crate::boolean::witness::MarginRecord,
) -> Option<usize> {
    let u_lo = point[0] - FAR_WINDOW;
    let u_hi = point[0] + FAR_WINDOW;
    let start = vertices.partition_point(|v| v[0] < u_lo);
    let end = start + vertices[start..].partition_point(|v| v[0] <= u_hi);
    let mut checked = 0usize;
    let mut best: Option<(usize, f64)> = None;
    let mut scan = |lo: usize, hi: usize| {
        for (offset, &candidate) in vertices[lo..hi].iter().enumerate() {
            let dy = candidate[1] - point[1];
            if dy.abs() > FAR_WINDOW {
                continue;
            }
            checked += 1;
            let dx = candidate[0] - point[0];
            let distance = dx * dx + dy * dy;
            margins.record(dx.abs().max(dy.abs()), POINT_TOL); // @witness(dcel.vertex_index)
            if dx.abs() <= POINT_TOL && dy.abs() <= POINT_TOL {
                let index = lo + offset;
                match best {
                    Some((_, best_distance)) if best_distance <= distance => {}
                    _ => best = Some((index, distance)),
                }
            }
        }
    };
    if end - start <= 32 {
        scan(start, end);
    } else {
        let v_lo = point[1] - FAR_WINDOW;
        let v_hi = point[1] + FAR_WINDOW;
        let mut run = start;
        while run < end {
            let run_u = vertices[run][0];
            let run_end = run + vertices[run..end].partition_point(|v| v[0] == run_u);
            if run_end - run <= 16 {
                scan(run, run_end);
            } else {
                let s_lo = run + vertices[run..run_end].partition_point(|v| v[1] < v_lo);
                let s_hi = s_lo + vertices[s_lo..run_end].partition_point(|v| v[1] <= v_hi);
                scan(s_lo, s_hi);
            }
            run = run_end;
        }
    }
    margins.record_far((vertices.len() - checked) as u64);
    best.map(|(index, _)| index)
}

/// The closed outer boundary ring of a face arrangement: the face's own trim
/// polygon when it has one, otherwise the four corners of the domain box.
///
/// COVER-DOMAIN (2026-11-10 audit): the arrangement of a face must be built on
/// the face's real domain. Built on the box, a face whose trim is not the box
/// (a loft cap triangle `[(0,0), (1,0), (1,1)]`) has no edge on its own
/// `c -> a` side: its cells run to the box corner `(0, 1)`, which carries no
/// authored identity, and the face uses `c -> (0,1) -> a` where its neighbour
/// uses `c -> a`, two unpaired 1-cells per crossed face at R3.
pub fn boundary_ring(domain: [Point2; 2], boundary: &[Point2]) -> Vec<Point2> {
    if boundary.len() >= 3 {
        // Canonical counter-clockwise order. The arrangement's output must not
        // depend on which way a trim loop is listed: measured on
        // f1/grown/blister_skin, the unit square listed clockwise (a
        // normal-flipped face's loop) instead of counter-clockwise moved the
        // row's volume by 5.5e-7 relative, a rounding-sensitive decision at
        // the boundary crossings (docs/R3_COVER_AUDIT.md, section 6).
        let mut ring = boundary.to_vec();
        if polygon_area(&ring) < 0.0 {
            ring.reverse();
        }
        // ... starting at its least `(u, v)` corner, the box's start, so a
        // square trim yields exactly the box's segment list.
        if let Some(start) = (0..ring.len()).min_by(|&left, &right| {
            ring.get(left)
                .zip(ring.get(right))
                .map_or(Ordering::Equal, |(l, r)| compare_points(*l, *r))
        }) {
            ring.rotate_left(start);
        }
        return ring;
    }
    let [lo, hi] = domain;
    vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]]
}

/// The signed area of a closed `(u, v)` ring: positive when counter-clockwise.
pub fn ring_signed_area(ring: &[Point2]) -> f64 {
    polygon_area(ring)
}

/// The closest point to `point` on the segment `a -> b`.
fn closest_on_segment(point: Point2, a: Point2, b: Point2) -> Point2 {
    let direction = sub(b, a);
    let length_squared = dot2(direction, direction);
    if length_squared == 0.0 {
        return a;
    }
    let parameter = (dot2(sub(point, a), direction) / length_squared).clamp(0.0, 1.0);
    add(a, scale(direction, parameter))
}

/// The distance from `point` to the closed ring's nearest edge, with that
/// nearest boundary point.
fn ring_nearest(point: Point2, ring: &[Point2]) -> (f64, Point2) {
    let mut best = (f64::INFINITY, point);
    let count = ring.len();
    for (index, &a) in ring.iter().enumerate() {
        let Some(&b) = ring.get((index + 1) % count) else {
            continue;
        };
        let candidate = closest_on_segment(point, a, b);
        let offset = sub(candidate, point);
        let distance = dot2(offset, offset).sqrt();
        if distance < best.0 {
            best = (distance, candidate);
        }
    }
    best
}

/// A closed ring's segments by grid cell, for nearest-segment queries that
/// answer exactly what [`ring_nearest`] answers (the smallest distance; among
/// equal distances the lowest segment index). Rings under `RING_INDEX_MIN`
/// segments are scanned as before (a grid costs more than it saves there).
pub(crate) struct RingIndex<'r> {
    ring: &'r [Point2],
    grid: Option<RingGrid>,
}

struct RingGrid {
    lo: Point2,
    cell: f64,
    nx: i64,
    ny: i64,
    buckets: std::collections::HashMap<(i64, i64), Vec<usize>>,
}

const RING_INDEX_MIN: usize = 64;

impl<'r> RingIndex<'r> {
    pub(crate) fn new(ring: &'r [Point2]) -> Self {
        let count = ring.len();
        if count < RING_INDEX_MIN {
            return Self { ring, grid: None };
        }
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in ring {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let span = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        if !(span > 0.0) || !span.is_finite() {
            return Self { ring, grid: None };
        }
        let cell = span / (count as f64).sqrt();
        let index_of = |v: f64, k: usize| ((v - lo[k]) / cell).floor() as i64;
        let (nx, ny) = (index_of(hi[0], 0) + 1, index_of(hi[1], 1) + 1);
        let mut buckets: std::collections::HashMap<(i64, i64), Vec<usize>> =
            std::collections::HashMap::new();
        for index in 0..count {
            let (a, b) = (ring[index], ring[(index + 1) % count]);
            for x in index_of(a[0].min(b[0]), 0)..=index_of(a[0].max(b[0]), 0) {
                for y in index_of(a[1].min(b[1]), 1)..=index_of(a[1].max(b[1]), 1) {
                    buckets.entry((x, y)).or_default().push(index);
                }
            }
        }
        Self {
            ring,
            grid: Some(RingGrid {
                lo,
                cell,
                nx,
                ny,
                buckets,
            }),
        }
    }

    fn segment(&self, index: usize) -> (Point2, Point2) {
        let count = self.ring.len();
        (self.ring[index], self.ring[(index + 1) % count])
    }

    /// The same answer as [`ring_nearest`].
    pub(crate) fn nearest(&self, point: Point2) -> (f64, Point2) {
        let Some(grid) = &self.grid else {
            return ring_nearest(point, self.ring);
        };
        let cx = ((point[0] - grid.lo[0]) / grid.cell).floor() as i64;
        let cy = ((point[1] - grid.lo[1]) / grid.cell).floor() as i64;
        let reach = [cx, grid.nx - 1 - cx, cy, grid.ny - 1 - cy]
            .iter()
            .map(|v| v.abs())
            .max()
            .unwrap_or(0)
            + 1;
        let mut best: Option<(f64, usize, Point2)> = None;
        let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut k = 0i64;
        loop {
            for x in cx - k..=cx + k {
                for y in cy - k..=cy + k {
                    if (x - cx).abs() != k && (y - cy).abs() != k {
                        continue;
                    }
                    for &index in grid.buckets.get(&(x, y)).into_iter().flatten() {
                        if !seen.insert(index) {
                            continue;
                        }
                        let (a, b) = self.segment(index);
                        let candidate = closest_on_segment(point, a, b);
                        let offset = sub(candidate, point);
                        let distance = dot2(offset, offset).sqrt();
                        let better = match best {
                            None => true,
                            Some((d, i, _)) => distance < d || (distance == d && index < i),
                        };
                        if better {
                            best = Some((distance, index, candidate));
                        }
                    }
                }
            }
            // cells k + 1 or more rings out are at least k cells away
            if best.is_some_and(|(d, _, _)| (k as f64) * grid.cell > d) || k > reach {
                break;
            }
            k += 1;
        }
        match best {
            Some((d, _, p)) => (d, p),
            None => ring_nearest(point, self.ring),
        }
    }

    pub(crate) fn on_boundary(&self, point: Point2, tolerance: f64) -> bool {
        let Some(grid) = &self.grid else {
            return ring_nearest(point, self.ring).0 <= tolerance;
        };
        let reach = (tolerance / grid.cell).ceil().max(1.0) as i64;
        let cx = ((point[0] - grid.lo[0]) / grid.cell).floor() as i64;
        let cy = ((point[1] - grid.lo[1]) / grid.cell).floor() as i64;
        for x in cx - reach..=cx + reach {
            for y in cy - reach..=cy + reach {
                for &index in grid.buckets.get(&(x, y)).into_iter().flatten() {
                    let (a, b) = self.segment(index);
                    let offset = sub(closest_on_segment(point, a, b), point);
                    if dot2(offset, offset).sqrt() <= tolerance {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// The indices (ascending) of the segments whose closest point to
    /// `point` is within `tolerance`.
    fn segments_within(&self, point: Point2, tolerance: f64) -> Vec<usize> {
        let within = |index: usize| {
            let (a, b) = self.segment(index);
            let offset = sub(closest_on_segment(point, a, b), point);
            dot2(offset, offset).sqrt() <= tolerance
        };
        let Some(grid) = &self.grid else {
            return (0..self.ring.len()).filter(|&i| within(i)).collect();
        };
        let reach = (tolerance / grid.cell).ceil() as i64 + 1;
        let cx = ((point[0] - grid.lo[0]) / grid.cell).floor() as i64;
        let cy = ((point[1] - grid.lo[1]) / grid.cell).floor() as i64;
        let mut out: Vec<usize> = Vec::new();
        for x in cx - reach..=cx + reach {
            for y in cy - reach..=cy + reach {
                out.extend(grid.buckets.get(&(x, y)).into_iter().flatten().copied());
            }
        }
        out.sort_unstable();
        out.dedup();
        out.retain(|&i| within(i));
        out
    }
}

/// Whether `point` lies on the ring's boundary within `tolerance`.
pub fn on_boundary(point: Point2, ring: &[Point2], tolerance: f64) -> bool {
    ring_nearest(point, ring).0 <= tolerance
}

fn cycle_points(cycle: &[usize], vertices: &[Point2]) -> Vec<Point2> {
    cycle
        .iter()
        .filter_map(|&index| vertices.get(index).copied())
        .collect()
}

fn polygon_area(points: &[Point2]) -> f64 {
    let mut area = 0.0;
    for index in 0..points.len() {
        let current = points[index];
        let next = points[(index + 1) % points.len()];
        area += current[0] * next[1] - next[0] * current[1];
    }
    0.5 * area
}

fn face_seed(polygon: &[Point2], domain: [Point2; 2]) -> Point2 {
    if polygon.is_empty() {
        return [
            0.5 * (domain[0][0] + domain[1][0]),
            0.5 * (domain[0][1] + domain[1][1]),
        ];
    }
    let mut seed = [0.0, 0.0];
    for point in polygon {
        seed[0] += point[0];
        seed[1] += point[1];
    }
    seed[0] /= polygon.len() as f64;
    seed[1] /= polygon.len() as f64;
    if point_in_polygon(seed, polygon) {
        return seed;
    }
    let mut scale = 0.0_f64;
    for point in polygon {
        scale = scale
            .max((point[0] - seed[0]).abs())
            .max((point[1] - seed[1]).abs());
    }
    let step = (scale * 1.0e-6).max(1.0e-9);
    for index in 0..polygon.len() {
        let current = polygon[index];
        let next = polygon[(index + 1) % polygon.len()];
        let midpoint = [0.5 * (current[0] + next[0]), 0.5 * (current[1] + next[1])];
        let dx = next[0] - current[0];
        let dy = next[1] - current[1];
        let length = (dx * dx + dy * dy).sqrt();
        if length <= POINT_TOL {
            continue;
        }
        for sign in [-1.0, 1.0] {
            let candidate = [
                midpoint[0] - sign * dy / length * step,
                midpoint[1] + sign * dx / length * step,
            ];
            if point_in_polygon(candidate, polygon) {
                return candidate;
            }
        }
    }
    seed
}

/// A segment intersection: none, one point, or a collinear overlap.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    None,
    Point(Point2),
    Overlap,
}

fn intersect_segments(a: Point2, b: Point2, c: Point2, d: Point2) -> Hit {
    // Two segments with a common endpoint p meet at p, and share another
    // point only when exactly collinear and pointing the same way (an
    // overlap). Intersecting their lines instead is ill-conditioned when they
    // are nearly collinear: the denominator is rounding noise and the
    // "crossing" lands anywhere along them.
    let shared = if a == c {
        Some((a, b, d))
    } else if a == d {
        Some((a, b, c))
    } else if b == c {
        Some((b, a, d))
    } else if b == d {
        Some((b, a, c))
    } else {
        None
    };
    if let Some((p, x, y)) = shared {
        if orient2d_direct(p, x, y) == CertifiedSign::Zero
            && dot_sign_2d(
                &IndirectPoint2::Explicit(x),
                &IndirectPoint2::Explicit(p),
                &IndirectPoint2::Explicit(y),
                &IndirectPoint2::Explicit(p),
            ) == Some(CertifiedSign::Positive)
        {
            return Hit::Overlap;
        }
        return Hit::Point(p);
    }
    // The same holds without a shared endpoint: a short segment lying on a
    // long one (an arc's run along a border segment, its points on the
    // border to rounding) is an overlap. Its line crossing would be a point
    // of neither, anywhere between two of its points.
    let near = |p: Point2, s0: Point2, s1: Point2| {
        let foot = closest_on_segment(p, s0, s1);
        let offset = sub(foot, p);
        dot2(offset, offset).sqrt() <= POINT_TOL
    };
    if (near(c, a, b) && near(d, a, b)) || (near(a, c, d) && near(b, c, d)) {
        crate::boolean::witness::event("dcel", "near_collinear_overlap"); // @witness(dcel.near_collinear_overlap)
        return Hit::Overlap;
    }
    let (o_abc, o_abd, o_cda, o_cdb) = (
        orient2d_direct(a, b, c),
        orient2d_direct(a, b, d),
        orient2d_direct(c, d, a),
        orient2d_direct(c, d, b),
    );
    if o_abc == CertifiedSign::Zero
        && o_abd == CertifiedSign::Zero
        && o_cda == CertifiedSign::Zero
        && o_cdb == CertifiedSign::Zero
    {
        if a == b || c == d {
            return Hit::None;
        }
        if point_on_segment_explicit(c, a, b)
            || point_on_segment_explicit(d, a, b)
            || point_on_segment_explicit(a, c, d)
            || point_on_segment_explicit(b, c, d)
        {
            return Hit::Overlap;
        }
        return Hit::None;
    }
    if (o_abc != CertifiedSign::Zero && o_abc == o_abd)
        || (o_cda != CertifiedSign::Zero && o_cda == o_cdb)
    {
        return Hit::None;
    }
    if o_abc == CertifiedSign::Zero {
        return if point_on_segment_explicit(c, a, b) {
            Hit::Point(c)
        } else {
            Hit::None
        };
    }
    if o_abd == CertifiedSign::Zero {
        return if point_on_segment_explicit(d, a, b) {
            Hit::Point(d)
        } else {
            Hit::None
        };
    }
    if o_cda == CertifiedSign::Zero {
        return if point_on_segment_explicit(a, c, d) {
            Hit::Point(a)
        } else {
            Hit::None
        };
    }
    if o_cdb == CertifiedSign::Zero {
        return if point_on_segment_explicit(b, c, d) {
            Hit::Point(b)
        } else {
            Hit::None
        };
    }
    let da = sub(b, a);
    let db = sub(d, c);
    let denominator = cross2(da, db);
    let offset = sub(c, a);
    if denominator != 0.0 {
        let t = (cross2(offset, db) / denominator).clamp(0.0, 1.0);
        let pt = add(a, scale(da, t));
        if pt[0].is_finite() && pt[1].is_finite() {
            return Hit::Point(pt);
        }
    }
    IndirectPoint2::ssi(a, b, c, d)
        .and_then(|pt| pt.approx())
        .map_or(Hit::None, Hit::Point)
}

fn segment_parameter(a: Point2, b: Point2, point: Point2) -> Option<f64> {
    let direction = sub(b, a);
    let length_squared = dot2(direction, direction);
    if length_squared == 0.0 {
        return None;
    }
    let parameter = dot2(sub(point, a), direction) / length_squared;
    if (-POINT_TOL..=1.0 + POINT_TOL).contains(&parameter) {
        Some(parameter.clamp(0.0, 1.0))
    } else {
        None
    }
}

fn point_on_segment(point: Point2, a: Point2, b: Point2, tolerance: f64) -> bool {
    let Some(parameter) = segment_parameter(a, b, point) else {
        return false;
    };
    let nearest = add(a, scale(sub(b, a), parameter));
    let dx = nearest[0] - point[0];
    let dy = nearest[1] - point[1];
    (dx * dx + dy * dy).sqrt() <= tolerance
}

fn point_in_box(point: Point2, box_: [[f64; 2]; 2]) -> bool {
    box_[0][0] <= point[0]
        && point[0] <= box_[0][1]
        && box_[1][0] <= point[1]
        && point[1] <= box_[1][1]
}

fn point_in_box_indirect(point: &IndirectPoint2, box_: [[f64; 2]; 2]) -> bool {
    let x0 = IndirectPoint2::Explicit([box_[0][0], box_[1][0]]);
    let x1 = IndirectPoint2::Explicit([box_[0][1], box_[1][1]]);
    compare_coord_2d(point, &x0, 0).is_some_and(|ord| ord != Ordering::Less)
        && compare_coord_2d(point, &x1, 0).is_some_and(|ord| ord != Ordering::Greater)
        && compare_coord_2d(point, &x0, 1).is_some_and(|ord| ord != Ordering::Less)
        && compare_coord_2d(point, &x1, 1).is_some_and(|ord| ord != Ordering::Greater)
}

fn point_in_polygon(point: Point2, polygon: &[Point2]) -> bool {
    matches!(
        point_in_polygon_explicit(point, polygon),
        PointInPolygon::Inside
    )
}

fn close_points(left: Point2, right: Point2) -> bool {
    (left[0] - right[0]).abs() <= POINT_TOL && (left[1] - right[1]).abs() <= POINT_TOL
}

fn compare_points(left: Point2, right: Point2) -> Ordering {
    left[0]
        .total_cmp(&right[0])
        .then_with(|| left[1].total_cmp(&right[1]))
}

fn add(a: Point2, b: Point2) -> Point2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: Point2, b: Point2) -> Point2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn scale(a: Point2, factor: f64) -> Point2 {
    [a[0] * factor, a[1] * factor]
}

fn dot2(a: Point2, b: Point2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross2(a: Point2, b: Point2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

/// The first uncovered midpoint of the domain by the closed 2D boxes, if any.
fn cover_gap_2d(domain: [Point2; 2], boxes: &[[[f64; 2]; 2]]) -> Option<Point2> {
    let mut xs = vec![domain[0][0], domain[1][0]];
    let mut ys = vec![domain[0][1], domain[1][1]];
    for box_ in boxes {
        let lo_x = box_[0][0].max(domain[0][0]);
        let hi_x = box_[0][1].min(domain[1][0]);
        let lo_y = box_[1][0].max(domain[0][1]);
        let hi_y = box_[1][1].min(domain[1][1]);
        if lo_x < hi_x {
            xs.push(lo_x);
            xs.push(hi_x);
        }
        if lo_y < hi_y {
            ys.push(lo_y);
            ys.push(hi_y);
        }
    }
    xs.sort_by(|left, right| left.total_cmp(right));
    xs.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    ys.sort_by(|left, right| left.total_cmp(right));
    ys.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let (Some(&x0), Some(&x1)) = (x.first(), x.get(1)) else {
                continue;
            };
            let (Some(&y0), Some(&y1)) = (y.first(), y.get(1)) else {
                continue;
            };
            let midpoint = [0.5 * (x0 + x1), 0.5 * (y0 + y1)];
            if !boxes.iter().any(|box_| point_in_box(midpoint, *box_)) {
                return Some(midpoint);
            }
        }
    }
    None
}

fn union_area_2d(domain: [Point2; 2], boxes: &[[[f64; 2]; 2]]) -> f64 {
    let mut xs = vec![domain[0][0], domain[1][0]];
    let mut ys = vec![domain[0][1], domain[1][1]];
    for box_ in boxes {
        let lo_x = box_[0][0].max(domain[0][0]);
        let hi_x = box_[0][1].min(domain[1][0]);
        let lo_y = box_[1][0].max(domain[0][1]);
        let hi_y = box_[1][1].min(domain[1][1]);
        if lo_x < hi_x {
            xs.push(lo_x);
            xs.push(hi_x);
        }
        if lo_y < hi_y {
            ys.push(lo_y);
            ys.push(hi_y);
        }
    }
    xs.sort_by(|left, right| left.total_cmp(right));
    xs.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    ys.sort_by(|left, right| left.total_cmp(right));
    ys.dedup_by(|left, right| (*left - *right).abs() <= POINT_TOL);
    let mut area = 0.0;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            let (Some(&x0), Some(&x1)) = (x.first(), x.get(1)) else {
                continue;
            };
            let (Some(&y0), Some(&y1)) = (y.first(), y.get(1)) else {
                continue;
            };
            let midpoint = [0.5 * (x0 + x1), 0.5 * (y0 + y1)];
            if boxes.iter().any(|box_| point_in_box(midpoint, *box_)) {
                area += (x1 - x0) * (y1 - y0);
            }
        }
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_pairs_equal_the_sweep_pairs() {
        let mut state = 0x1234_5678_9abc_def1u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        for case in 0..40 {
            let n = 1 + (next() * 900.0) as usize;
            let scale = [1.0, 1.0e3, 1.0e-3, 5.0e6][case % 4];
            let boxes: Vec<[f64; 4]> = (0..n)
                .map(|k| {
                    let (x, y) = (next() * scale, next() * scale);
                    let (w, h) = match k % 6 {
                        0 => (next() * scale, 0.0),              // long horizontal
                        1 => (0.0, next() * scale * 0.5),        // long vertical
                        2 => (0.0, 0.0),                         // point
                        3 => (1.0e-10 * scale, 1.0e-10 * scale), // pad-scale
                        _ => (next() * scale * 0.01, next() * scale * 0.01),
                    };
                    // shared starts (ties on the sweep axis) and touching ends
                    let x = if k % 7 == 0 {
                        (x * 8.0 / scale).floor() * scale / 8.0
                    } else {
                        x
                    };
                    [x, x + w, y, y + h]
                })
                .collect();
            assert_eq!(
                overlapping_pairs_grid(&boxes),
                overlapping_pairs_sweep(&boxes),
                "case {case} n={n}"
            );
        }
    }

    fn make_arc(index: usize, vertices: Vec<Point2>) -> ArcCertificate {
        ArcCertificate {
            index,
            run: index,
            preimages: Vec::new(),
            vertices,
            ids: Vec::new(),
            segments: Vec::new(),
            footprint: [[0.0, 1.0], [0.0, 1.0]], // H-3: unit fixture footprint
            tube_radius: POINT_TOL,              // H-3: fixture tube radius is the merge tolerance
            flip: false,
            fold: None,
        }
    }

    /// COVER-DOMAIN: an arc crossing a triangular face `[(0,0), (1,0), (1,1)]`
    /// from its diagonal `c -> a` to its `a -> b` side splits the triangle into
    /// two cells whose vertices are only the triangle's corners and the arc's
    /// two ends. On the unit box the same arc left a cell through the box
    /// corner `(0, 1)`, which is not a corner of the face.
    /// Two nearly collinear segments meeting head-on at a common endpoint
    /// meet only there. The line intersection of these two (a denominator of
    /// 1.5e-18) lands at t = s = 6/7, an interior point of the first segment.
    #[test]
    fn segments_with_a_common_endpoint_meet_only_there() {
        let a = [0.6277449868881126, 0.15404923513666607];
        let p = [0.5067206618136015, 0.13448448974753657];
        let c = [0.43318845715768506, 0.12259730210068426];
        assert_eq!(intersect_segments(a, p, c, p), Hit::Point(p));
        assert_eq!(intersect_segments(p, a, p, c), Hit::Point(p));
        // exactly collinear, same direction: an overlap
        assert_eq!(
            intersect_segments([0.0, 0.0], [1.0, 0.0], [0.0, 0.0], [0.5, 0.0]),
            Hit::Overlap
        );
        // exactly collinear, opposite directions: they touch at the endpoint
        assert_eq!(
            intersect_segments([0.0, 0.0], [1.0, 0.0], [0.0, 0.0], [-1.0, 0.0]),
            Hit::Point([0.0, 0.0])
        );
        // no common endpoint: the ordinary crossing
        assert_eq!(
            intersect_segments([0.0, 0.0], [1.0, 1.0], [0.0, 1.0], [1.0, 0.0]),
            Hit::Point([0.5, 0.5])
        );
    }

    #[test]
    fn a_closed_ring_inside_the_face_is_cut_into_simple_cells() {
        // H-3: unit fixture square ring in the unit square.
        let ring = make_arc(
            0,
            vec![[0.3, 0.3], [0.7, 0.3], [0.7, 0.7], [0.3, 0.7], [0.3, 0.3]],
        );
        let first = build_dcel_with(
            &[ring.clone()],
            [[0.0, 0.0], [1.0, 1.0]],
            &[],
            &[],
            &[],
            &[],
        );
        let holed: Vec<&DcelFace> = first
            .faces
            .iter()
            .filter(|face| !face.holes.is_empty())
            .collect();
        assert_eq!(
            holed.len(),
            1,
            "without cuts the face around the ring carries it as a hole"
        );
        let dcel = build_dcel(&[ring], [[0.0, 0.0], [1.0, 1.0]], &[]);
        let bounded: Vec<&DcelFace> = dcel.faces.iter().filter(|face| face.bounded).collect();
        assert!(
            bounded.iter().all(|face| face.holes.is_empty()),
            "no cell keeps a hole"
        );
        assert_eq!(bounded.len(), 3, "the inside and two halves of the annulus");
        let area: f64 = bounded
            .iter()
            .map(|face| polygon_area(&cycle_points(&face.cycle, &dcel.vertices)))
            .sum();
        assert!(
            (area - 1.0).abs() < 1.0e-12,
            "the cells tile the square, area {area}"
        ); // H-3: unit square
        let cuts = dcel
            .edges
            .iter()
            .filter(|edge| edge.arc.is_none() && edge.segment == CUT_SEGMENT)
            .count();
        assert_eq!(cuts, 2, "two cut edges");
        let ring_vertex = |v: Point2| [0.3, 0.7].contains(&v[0]) && [0.3, 0.7].contains(&v[1]);
        let corner = |v: Point2| [0.0, 1.0].contains(&v[0]) && [0.0, 1.0].contains(&v[1]);
        for edge in dcel.edges.iter().filter(|edge| edge.segment == CUT_SEGMENT) {
            let (a, b) = (dcel.vertices[edge.from], dcel.vertices[edge.to]);
            assert!(
                (ring_vertex(a) && corner(b)) || (ring_vertex(b) && corner(a)),
                "a cut joins existing vertices"
            );
        }
    }

    #[test]
    fn an_edge_shared_by_two_arcs_records_both() {
        // Two copies of one cut across the unit square, produced against
        // different leaves: the edge keeps one arc and lists the other.
        let first = make_arc(0, vec![[0.5, 0.0], [0.5, 1.0]]);
        let second = make_arc(1, vec![[0.5, 0.0], [0.5, 1.0]]);
        let dcel = build_dcel(&[first, second], [[0.0, 0.0], [1.0, 1.0]], &[]);
        let cut: Vec<_> = dcel
            .edges
            .iter()
            .filter(|edge| edge.arc.is_some())
            .collect();
        assert_eq!(cut.len(), 1, "one geometric edge: {cut:?}");
        let mut arcs = vec![cut[0].arc.unwrap()];
        arcs.extend(cut[0].also_arcs.iter().copied());
        arcs.sort_unstable();
        assert_eq!(arcs, vec![0, 1]);
    }

    #[test]
    fn a_triangular_face_arrangement_uses_its_own_trim_not_the_box() {
        let triangle = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]; // H-3: unit fixture triangle
        let arc = make_arc(0, vec![[0.5, 0.5], [0.6, 0.3], [0.7, 0.0]]); // H-3: unit fixture arc
        let boxed = build_dcel(&[arc.clone()], [[0.0, 0.0], [1.0, 1.0]], &[]);
        assert!(
            boxed.vertices.iter().any(|v| *v == [0.0, 1.0]),
            "the box arrangement carries the (0,1) corner the triangle does not have"
        );
        let dcel = build_dcel(&[arc], [[0.0, 0.0], [1.0, 1.0]], &triangle);
        assert!(
            !dcel.vertices.iter().any(|v| *v == [0.0, 1.0]),
            "the trim arrangement has no (0,1) vertex: {:?}",
            dcel.vertices
        );
        let allowed = [
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.5, 0.5],
            [0.6, 0.3],
            [0.7, 0.0],
        ];
        let bounded: Vec<&DcelFace> = dcel.faces.iter().filter(|face| face.bounded).collect();
        assert_eq!(
            bounded.len(),
            2,
            "the arc splits the triangle into two cells"
        );
        let mut area = 0.0;
        for face in &bounded {
            for &vertex in &face.cycle {
                let point = dcel.vertices[vertex];
                assert!(allowed.contains(&point), "unexpected cell vertex {point:?}");
            }
            area += polygon_area(&cycle_points(&face.cycle, &dcel.vertices));
        }
        assert!(
            (area - 0.5).abs() < 1.0e-12,
            "the cells tile the triangle, area {area}"
        ); // H-3: unit fixture area
    }

    /// COVER-DOMAIN: an arc that ends exactly on a cap triangle's diagonal
    /// splits the diagonal there. The coordinates are the real ones from
    /// `f1/grown/headrest_shoulder_skin` face `1:198` (seed S29): the segment
    /// intersection test rounds this end just outside the diagonal segment, so
    /// the arc stayed a slit and the face had one cell.
    #[test]
    fn an_arc_ending_exactly_on_a_diagonal_side_splits_that_side() {
        let triangle = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]; // H-3: unit fixture triangle
        let arc = make_arc(
            0,
            vec![
                [0.6376658354242559, 0.0],
                [0.5428161660810237, 0.17465051656791683],
                [0.39970090948252746, 0.39339233449713823],
                [0.39706441128777703, 0.39706441128777703],
            ],
        ); // H-3: real fixture uv
        let dcel = build_dcel(&[arc], [[0.0, 0.0], [1.0, 1.0]], &triangle);
        let bounded = dcel.faces.iter().filter(|face| face.bounded).count();
        assert_eq!(bounded, 2, "the arc splits the triangle: {:?}", dcel.faces);
    }

    /// COVER-DOMAIN: a trim listed clockwise yields exactly the box's
    /// arrangement. Without the canonical ring order, the clockwise unit
    /// square moved f1/grown/blister_skin's volume by 5.5e-7 relative.
    #[test]
    fn a_clockwise_square_trim_is_the_box_arrangement() {
        let clockwise = vec![[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]; // H-3: unit fixture square
        assert_eq!(
            boundary_ring([[0.0, 0.0], [1.0, 1.0]], &clockwise),
            boundary_ring([[0.0, 0.0], [1.0, 1.0]], &[])
        );
        let arc = make_arc(0, vec![[0.0, 0.3], [0.4, 0.45], [1.0, 0.7]]); // H-3: unit fixture arc
        let boxed = build_dcel(&[arc.clone()], [[0.0, 0.0], [1.0, 1.0]], &[]);
        let trimmed = build_dcel(&[arc], [[0.0, 0.0], [1.0, 1.0]], &clockwise);
        assert_eq!(boxed.vertices, trimmed.vertices);
        assert_eq!(boxed.faces, trimmed.faces);
    }

    fn degree(dcel: &PlanarDcel) -> Vec<usize> {
        let mut degree = vec![0usize; dcel.vertices.len()];
        for edge in &dcel.edges {
            degree[edge.from] += 1;
            degree[edge.to] += 1;
        }
        degree
    }

    #[test]
    fn dcel_arc_endpoint_exactly_on_a_side_is_one_vertex() {
        let domain = [[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square domain
        let endpoint = [0.0, 0.258805850538956]; // H-3: measured off-side u of the base
        let arc = make_arc(
            0,
            vec![
                endpoint,
                [0.5, 0.7],                              // H-3: interior loop vertex
                [0.712372990161671, 0.6527573612961988], // H-3: makes the closing crossing 1-ulp short
                endpoint,
            ],
        );
        let dcel = build_dcel(&[arc], domain, &[]);
        let near = dcel
            .vertices
            .iter()
            .filter(|vertex| close_points(**vertex, endpoint))
            .count();
        assert_eq!(
            near, 1,
            "exactly one vertex within POINT_TOL of the endpoint: {:?}",
            dcel.vertices
        );
        let degrees = degree(&dcel);
        assert!(
            degrees.iter().all(|&degree| degree != 1),
            "the endpoint on a side is not a free end: {degrees:?}"
        );
    }

    #[test]
    fn dcel_crossing_point_is_the_same_value_on_both_segments() {
        let domain = [[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square domain
        let horizontal = make_arc(0, vec![[0.2, 0.5], [0.8, 0.5]]); // H-3: crossing fixture
        let vertical = make_arc(1, vec![[0.5, 0.2], [0.5, 0.8]]); // H-3: crossing fixture
        let dcel = build_dcel(&[horizontal, vertical], domain, &[]);
        let crossing = [0.5, 0.5]; // H-3: the shared crossing value
        let near: Vec<usize> = dcel
            .vertices
            .iter()
            .enumerate()
            .filter(|(_, vertex)| close_points(**vertex, crossing))
            .map(|(index, _)| index)
            .collect();
        assert_eq!(
            near.len(),
            1,
            "the crossing is one vertex: {:?}",
            dcel.vertices
        );
        let degrees = degree(&dcel);
        assert_eq!(
            degrees[near[0]], 4,
            "the crossing has degree 4: {degrees:?}"
        );
    }

    #[test]
    fn dcel_points_within_point_tol_are_one_vertex_even_when_not_adjacent_in_sort_order() {
        let values = [[0.0, 0.5], [0.0, 0.7], [3.0e-17, 0.5]]; // H-3: near-duplicate fixture
        let vertices = canonical_points(&values);
        assert_eq!(vertices.len(), 2, "the near-duplicate merges: {vertices:?}");
        let near = vertices
            .iter()
            .filter(|vertex| close_points(**vertex, [0.0, 0.5])) // H-3: the shared value
            .count();
        assert_eq!(near, 1, "one vertex for the near-duplicate: {vertices:?}");
    }

    fn witness_count(
        snapshot: &crate::boolean::witness::WitnessSnapshot,
        site: &'static str,
        what: &'static str,
    ) -> u64 {
        snapshot.events.get(&(site, what)).copied().unwrap_or(0)
    }

    #[test]
    fn wit1_dcel_witnesses_fire_and_stay_controlled() {
        let _guard = crate::boolean::witness::test_lock();
        let before = crate::boolean::witness::snapshot();
        let domain = [[0.0, 0.0], [1.0, 1.0]]; // H-3: unit-square domain

        // Two crossing chords: merge margins and a skipped bridge on each far
        // endpoint.
        let horizontal = make_arc(0, vec![[0.2, 0.5], [0.8, 0.5]]); // H-3: crossing fixture
        let vertical = make_arc(1, vec![[0.5, 0.2], [0.5, 0.8]]); // H-3: crossing fixture
        let _ = build_dcel(&[horizontal, vertical], domain, &[]);

        // One endpoint just inside a larger tube radius: a bridge is inserted.
        let mut bridged = make_arc(
            2,
            vec![[5.0e-7, 0.3], [0.5, 0.7]], // H-3: near-side bridge fixture
        );
        bridged.tube_radius = 1.0e-6; // H-3: bridge radius
        let _ = build_dcel(&[bridged], domain, &[]);

        // One identity on two distant vertices: a duplicate identity.
        let mut duplicated = make_arc(3, vec![[0.2, 0.2], [0.8, 0.8]]); // H-3: distant fixture
        duplicated.ids = vec![7, 7];
        let _ = build_dcel(&[duplicated], domain, &[]);

        let after = crate::boolean::witness::snapshot();
        for what in ["bridge_skipped", "bridge_inserted", "dup_vertex_ids"] {
            assert!(
                witness_count(&after, "dcel", what) > witness_count(&before, "dcel", what),
                "the planted input fires dcel.{what}: {after:?}"
            );
        }
        for site in ["dcel.merge_margin", "dcel.bridge_inserted"] {
            let decisions = |snapshot: &crate::boolean::witness::WitnessSnapshot| {
                snapshot
                    .margins
                    .get(site)
                    .map(|record| record.decisions)
                    .unwrap_or(0)
            };
            assert!(
                decisions(&after) > decisions(&before),
                "the planted input records margins at {site}: {after:?}"
            );
        }

        // Control: an arc with no identities cannot create a duplicate identity.
        let duplicates = witness_count(&after, "dcel", "dup_vertex_ids");
        let clean = make_arc(4, vec![[0.3, 0.3], [0.7, 0.7]]); // H-3: identity-free fixture
        let _ = build_dcel(&[clean], domain, &[]);
        let control = crate::boolean::witness::snapshot();
        assert_eq!(
            witness_count(&control, "dcel", "dup_vertex_ids"),
            duplicates,
            "the control fires no duplicate identity"
        );
    }

    #[test]
    fn ring_splits_subdivide_outer_boundary_without_interior_spikes() {
        let domain = [[0.0, 0.0], [1.0, 1.0]];
        let triangle = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
        let splits = [[0.5, 0.0], [1.0, 0.25], [0.5, 0.5]];
        let cert = assemble_float_for_cover(
            domain,
            &triangle,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            &splits,
        )
        .expect("ring-split-only face assembles cleanly");
        let bounded: Vec<&DcelFace> = cert.dcel.faces.iter().filter(|f| f.bounded).collect();
        assert_eq!(bounded.len(), 1, "one bounded face");
        assert_eq!(bounded[0].cycle.len(), 6, "3 corners + 3 boundary splits");
        assert!(
            cert.dcel.edges.iter().all(|e| e.arc.is_none()),
            "no synthetic spike arcs emitted"
        );
        for split in splits {
            assert!(
                cert.dcel.vertices.iter().any(|v| close_points(*v, split)),
                "split {split:?} missing from DCEL vertices {:?}",
                cert.dcel.vertices
            );
        }
    }

    #[test]
    fn a_hole_any_distance_from_the_border_belongs_to_its_face() {
        let domain = [[0.0, 0.0], [1.0, 1.0]];
        for gap in [1.0e-1, 1.0e-6, 1.0e-9] {
            let hole = ArcDraft {
                run: 0,
                preimages: Vec::new(),
                vertices: vec![[0.3, gap], [0.7, gap], [0.7, 0.6], [0.3, 0.6], [0.3, gap]],
                tube_radius: POINT_TOL,
            };
            let cert = assemble_float_for_cover(
                domain,
                &[],
                Vec::new(),
                vec![hole],
                vec![vec![1, 2, 3, 4, 1]],
                vec![Some(1)],
                &[],
            )
            .expect("a hole near the border assembles");
            // Every point of the domain is in exactly one bounded face: the
            // face around the hole has it removed.
            let covered: f64 = cert
                .dcel
                .faces
                .iter()
                .filter(|f| f.bounded)
                .map(|f| {
                    let hole_area: f64 = f
                        .holes
                        .iter()
                        .map(|h| polygon_area(&cycle_points(h, &cert.dcel.vertices)).abs())
                        .sum();
                    polygon_area(&cycle_points(&f.cycle, &cert.dcel.vertices)) - hole_area
                })
                .sum();
            assert!(
                (covered - 1.0).abs() < 1.0e-12,
                "gap {gap:e}: bounded faces cover {covered}, not the unit domain"
            );
        }
    }

    #[test]
    fn ring_splits_coexist_with_interior_hole_cuts_without_slit_tips() {
        let domain = [[0.0, 0.0], [1.0, 1.0]];
        let hole = ArcDraft {
            run: 0,
            preimages: Vec::new(),
            vertices: vec![[0.3, 0.3], [0.7, 0.3], [0.7, 0.7], [0.3, 0.7], [0.3, 0.3]],
            tube_radius: POINT_TOL,
        };
        let splits = [[0.5, 0.0], [0.5, 1.0]];
        let cert = assemble_float_for_cover(
            domain,
            &[],
            Vec::new(),
            vec![hole],
            vec![vec![1, 2, 3, 4, 1]],
            vec![Some(1)],
            &splits,
        )
        .expect("hole + ring splits assembles cleanly");
        let bounded: Vec<&DcelFace> = cert.dcel.faces.iter().filter(|f| f.bounded).collect();
        assert_eq!(bounded.len(), 3, "2 cut outer halves + 1 interior hole");
        assert!(bounded.iter().all(|f| f.holes.is_empty()));
        let mut degree = vec![0usize; cert.dcel.vertices.len()];
        for edge in &cert.dcel.edges {
            degree[edge.from] += 1;
            degree[edge.to] += 1;
        }
        assert!(
            degree.iter().all(|&d| d >= 2),
            "no degree-1 slit tips: degrees={degree:?}"
        );
        for split in splits {
            assert!(
                cert.dcel.vertices.iter().any(|v| close_points(*v, split)),
                "split {split:?} missing from DCEL vertices {:?}",
                cert.dcel.vertices
            );
        }
    }

    #[test]
    fn canonical_points_and_vertex_grid_find_agree_on_diagonal_point_tol() {
        let a = [0.0, 0.0];
        let b = [0.9 * POINT_TOL, 0.9 * POINT_TOL];
        assert!(close_points(a, b));
        let verts = canonical_points(&[a, b]);
        assert_eq!(verts.len(), 1);
        let grid = VertexGrid2D::new(&verts);
        let mut margins = crate::boolean::witness::MarginRecord::default();
        assert_eq!(
            grid.find(&verts, b, &mut margins),
            Some(0),
            "every point deduplicated by canonical_points must be found by VertexGrid2D::find"
        );
    }

    #[test]
    fn assemble_float_for_cover_preserves_hole_on_non_unit_domain() {
        let domain = [[0.0, 0.0], [2.0, 2.0]];
        let outer = vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        // Interior hole [0.5, 1.5] x [0.5, 1.5], cut horizontally across at v = 1.0.
        let hole = vec![[0.5, 0.5], [0.5, 1.5], [1.5, 1.5], [1.5, 0.5]];
        let arc_left = ArcDraft {
            run: 0,
            preimages: Vec::new(),
            vertices: vec![[0.0, 1.0], [0.5, 1.0]],
            tube_radius: 1.0e-9,
        };
        let arc_right = ArcDraft {
            run: 1,
            preimages: Vec::new(),
            vertices: vec![[1.5, 1.0], [2.0, 1.0]],
            tube_radius: 1.0e-9,
        };
        let cert = assemble_float_for_cover(
            domain,
            &outer,
            vec![hole],
            vec![arc_left, arc_right],
            vec![vec![1, 2], vec![3, 4]],
            vec![Some(1), Some(1)],
            &[],
        )
        .expect("holed non-unit arrangement must assemble");
        // Two bounded faces (lower C-strip and upper C-strip), excluding the hole!
        let bounded: Vec<_> = cert.dcel.faces.iter().filter(|f| f.bounded).collect();
        assert_eq!(
            bounded.len(),
            2,
            "hole must remain excluded leaving 2 bounded strips: {bounded:?}"
        );
    }

    #[test]
    fn c7_dcel_edge_unifies_all_coincident_arc_segments_without_bleed() {
        use crate::boolean::nary::{LeafBoundary, LeafSet};
        let domain = [[0.0, 0.0], [1.0, 1.0]];
        // Arc 0: cuts straight vertically along x = 0.5 (1 segment, partner = leaf 1).
        let arc0 = ArcDraft {
            run: 0,
            preimages: Vec::new(),
            vertices: vec![[0.5, 0.0], [0.5, 1.0]],
            tube_radius: 1.0e-9,
        };
        // Arc 1: segment 0 runs vertically along x = 0.5 (shared with arc0),
        // segment 1 cuts diagonally across the right half (partner = leaf 2,
        // seg 0 also = {200}, seg 1 also = {250}).
        let arc1 = ArcDraft {
            run: 1,
            preimages: Vec::new(),
            vertices: vec![[0.5, 0.0], [0.5, 1.0], [1.0, 0.5]],
            tube_radius: 1.0e-9,
        };
        let mut cert = assemble_float_for_cover(
            domain,
            &[],
            Vec::new(),
            vec![arc0, arc1],
            vec![vec![1, 2], vec![1, 2, 3]],
            vec![Some(1), Some(2)],
            &[],
        )
        .expect("coincident multi-segment arcs assemble");
        cert.arc_also = vec![
            vec![LeafSet::new()],
            vec![[200].into_iter().collect(), [250].into_iter().collect()],
        ];
        let leaf0 = LeafSolid::from_boundary(
            0,
            LeafBoundary::from_parts(
                vec![
                    [0.0, 0.0, 0.0],
                    [1.0, 0.0, 0.0],
                    [1.0, 1.0, 0.0],
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 1.0],
                    [1.0, 0.0, 1.0],
                    [1.0, 1.0, 1.0],
                    [0.0, 1.0, 1.0],
                ],
                vec![
                    (
                        vec![0, 3, 2, 1],
                        vec![crate::boolean::nary::CarrierClass::Line; 4],
                    ),
                    (
                        vec![4, 5, 6, 7],
                        vec![crate::boolean::nary::CarrierClass::Line; 4],
                    ),
                    (
                        vec![0, 1, 5, 4],
                        vec![crate::boolean::nary::CarrierClass::Line; 4],
                    ),
                    (
                        vec![1, 2, 6, 5],
                        vec![crate::boolean::nary::CarrierClass::Line; 4],
                    ),
                    (
                        vec![2, 3, 7, 6],
                        vec![crate::boolean::nary::CarrierClass::Line; 4],
                    ),
                    (
                        vec![3, 0, 4, 7],
                        vec![crate::boolean::nary::CarrierClass::Line; 4],
                    ),
                ],
            )
            .expect("unit box boundary"),
        );
        let cells = lift_float_leaves(&cert, &leaf0, FaceRef::new(0, 0), &[], &[]);
        assert_eq!(cells.len(), 3);
        // The shared vertical edge at x = 0.5 must carry {1, 2, 200} from
        // arc0 + arc1 segment 0, and must NOT bleed leaf 250 from arc1 segment 1.
        // The diagonal edge carries {2, 250} and must NOT bleed {1, 200}.
        let trace_sets: Vec<Vec<usize>> = cells
            .iter()
            .flat_map(|c| c.segments())
            .filter(|s| s.source() == CellSegmentSource::Trace && !s.crossing_set().is_empty())
            .map(|s| s.crossing_set().iter().collect::<Vec<_>>())
            .collect();
        assert_eq!(trace_sets.len(), 4);
        assert_eq!(
            trace_sets.iter().filter(|s| **s == vec![1, 2, 200]).count(),
            2
        );
        assert_eq!(trace_sets.iter().filter(|s| **s == vec![2, 250]).count(), 2);
    }
}
