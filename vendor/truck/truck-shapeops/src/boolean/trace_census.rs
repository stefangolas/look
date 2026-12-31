//! RZ-56: the trace-topology face census instrument (theory §17, first
//! measurable slice).
//!
//! The instrument is additive and diagnostic. Given the landed [`Contacts`] of
//! a leaf set it emits one record per face R2 excluded as trace-crossed (the
//! RZ-47 witness class: a certified or unresolved trace crosses the cell), plus
//! a deterministic aggregate over the row.
//!
//! # What the landed evidence can say
//!
//! * The crossed-face set comes from the R2 cover's exclusion witnesses: the
//!   RZ-47 witness text names exactly the cells whose `trace_state` was
//!   non-zero. The witness is the emitter's typed record, not a re-diagnosis.
//! * Per face, the contributing broadphase pairs are read back from
//!   [`Contacts::pairs`]. A `Certified` outcome contributes its certified
//!   [`CertifiedTraceChain`](super::nary::CertifiedTraceChain); an
//!   `Unresolved` outcome contributes one unresolved trace contribution; a
//!   `Refused` outcome marks no cell (R2's `trace_state` class 0) and is not
//!   counted.
//! * A maximal chain (a run of accepted parameter boxes linked by overlapping
//!   guard boxes) is the landed trace unit. One maximal chain is counted as one
//!   certified segment; `n_pairs_certified` separately reports how many distinct
//!   broadphase pairs produced them, so a multi-chain pair is visible as
//!   fragmentation rather than hidden by pair counting.
//!
//! # Evidence-class honesty (binding)
//!
//! Every reported field names the evidence class it derives from. The classes
//! are:
//!
//! * [`EvidenceClass::CertifiedChartEnclosure`] — a field read from a landed
//!   `RegularChart` certificate (its Jacobian interval, existence-uniqueness
//!   witness, or certified boundary incidences).
//! * [`EvidenceClass::CertifiedPairOutcome`] — a field read from a landed
//!   `PairOutcome` class (certified / unresolved / refused) or from the R2
//!   cover's typed exclusion witness.
//! * [`EvidenceClass::TracePolyline`] — a polyline-derived observation. Never a
//!   certificate; this instrument does not currently produce one.
//! * [`EvidenceClass::AdjacencyHeuristic`] — a heuristic adjacency observation.
//!   Never a certificate; this instrument does not currently produce one.
//! * [`EvidenceClass::Undecidable`] — the landed evidence does not determine the
//!   value. A field needing Stage A1 machinery (endpoint classification,
//!   exclusion operators, join/separation certificates) is reported here,
//!   never as a certified value.
//!
//! # Endpoint evidence (RZ-62: the certified parameter footprint)
//!
//! The RZ-47 witness names the crossed face, and `PairOutcome::Certified` now
//! carries the [`CertifiedTraceChain`](super::nary::CertifiedTraceChain): the
//! accepted parameter boxes `(u, v, s, t)` that passed Krawczyk acceptance,
//! retained instead of discarded. Projecting an end box onto the owning face's
//! `(u, v)` or `(s, t)` gives a sound interval footprint, so each maximal
//! chain end is classified against `[0, 1]^2`:
//!
//! * [`EndpointClass::BoundaryAdjacent`] — the end footprint intersects `∂D`;
//!   the touched edges are recorded. TT-1B refines this to a restricted-root
//!   certificate (theory §10): the 4D system is restricted to the candidate
//!   edge's parameter line and the landed 1D isolator names an isolated root in
//!   both the edge parameter and the chain's own parameters. When the
//!   restriction is degenerate the end keeps its footprint class and records a
//!   typed fallback reason.
//! * [`EndpointClass::Interior`] — the end footprint is strictly inside `D`.
//! * [`EndpointClass::Undecidable`] — the chain carries no parameter enclosure
//!   (a legacy analytic/sweep chart, or an unresolved pair), or the footprint
//!   is not a finite ordered box. Every surviving undecidable endpoint records
//!   its reason.
//!
//! For a chart landed before the chain was carried the instrument falls back to
//! the certified chart boundary incidences: exactly two incidences classify both
//! endpoints `boundary-adjacent`; an empty incidence list is not a certificate
//! that the trace is interior, so it stays `undecidable` with its reason.
//!
//! # Two-sided pairing (TT-1B, theory §13)
//!
//! For every certified contribution the census recomputes both faces' world
//! image enclosures over the shared accepted parameter boxes. An agreed pairing
//! carries a [`PairingRecord`](super::nary::PairingRecord) whose two one-sided
//! enclosures overlap in the shared 3D space; a disagreement is a soundness
//! event, counted loudly in [`TraceCensus::pairing_agreements`] and never
//! silently dropped. A chain that cannot be compared (no enclosure, or a face
//! without an exact patch) is `not-applicable`, never a guessed agreement.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::wildcard_enum_match_arm
)]

use std::collections::BTreeMap;

use super::interval::isolate_roots;
use truck_base::evidence::Budget;

use super::nary::{
    face_local_patch, CertifiedTraceChain, Contacts, FacePairContact, LeafSolid, PairOutcome,
    TraceLink,
};
pub use super::nary::{BoundaryEdge, PairingRecord, RestrictedRootCertificate, RestrictionFailure};

/// The evidence class a census field derives from. See the module docs for the
/// binding honesty rule: only [`Self::CertifiedChartEnclosure`] and
/// [`Self::CertifiedPairOutcome`] name landed certificates; [`Self::TracePolyline`]
/// and [`Self::AdjacencyHeuristic`] are non-certified observations;
/// [`Self::Undecidable`] is the honest "the landed evidence does not determine
/// this" value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EvidenceClass {
    /// A landed `RegularChart` certificate (Jacobian interval,
    /// existence-uniqueness witness, or certified boundary incidences).
    CertifiedChartEnclosure,
    /// A landed R2 `PairOutcome` class or the typed cover-exclusion witness.
    CertifiedPairOutcome,
    /// A trace-polyline-derived observation (never a certificate).
    TracePolyline,
    /// An adjacency heuristic (never a certificate).
    AdjacencyHeuristic,
    /// The landed evidence does not determine the value (Stage A1 required).
    Undecidable,
}

impl EvidenceClass {
    /// The stable label carried in the recorded census.
    pub const fn label(self) -> &'static str {
        match self {
            Self::CertifiedChartEnclosure => "certified-chart-enclosure",
            Self::CertifiedPairOutcome => "certified-pair-outcome",
            Self::TracePolyline => "trace-polyline",
            Self::AdjacencyHeuristic => "adjacency-heuristic",
            Self::Undecidable => "undecidable",
        }
    }
}

/// The classification of one trace endpoint against the face's parameter
/// domain.
///
/// `interior` and `boundary-adjacent` are certificates only when the endpoint's
/// landed enclosure determines them. In the current seam only the certified
/// chart boundary incidences can determine `boundary-adjacent`; `interior` has
/// no landed certificate at all and is therefore never emitted by
/// [`census`] until Stage A1 lands a parameter-space endpoint certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EndpointClass {
    /// The endpoint is strictly inside the face's parameter domain.
    Interior,
    /// The endpoint's certified enclosure touches the parameter-domain
    /// boundary (the chart records an entry/exit incidence).
    BoundaryAdjacent,
    /// The landed evidence does not determine the endpoint's position.
    Undecidable,
}

impl EndpointClass {
    /// The stable label carried in the recorded census.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Interior => "interior",
            Self::BoundaryAdjacent => "boundary-adjacent",
            Self::Undecidable => "undecidable",
        }
    }
}

/// The restricted-root classification of one chain end (TT-1B, theory §10).
///
/// The footprint classes are unchanged; this class only refines a
/// `boundary-adjacent` footprint into a named edge + isolated root, or records
/// why that refinement did not cooperate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoundaryIncidenceClass {
    /// Exactly one candidate edge resolved to a restricted-root certificate.
    EdgeNamed,
    /// More than one candidate edge resolved, so the end names no single edge.
    EdgeAmbiguous,
    /// The end footprint is strictly inside the face domain.
    Interior,
    /// The landed evidence does not determine a single edge + root.
    Undecidable,
}

impl BoundaryIncidenceClass {
    /// The stable label carried in the recorded census.
    pub const fn label(self) -> &'static str {
        match self {
            Self::EdgeNamed => "edge-named",
            Self::EdgeAmbiguous => "edge-ambiguous",
            Self::Interior => "interior",
            Self::Undecidable => "undecidable",
        }
    }
}

/// The two-sided consistency of one physical trace segment (TT-1B, theory §13).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PairingAgreement {
    /// Both one-sided image enclosures overlap in the shared 3D space.
    Agreed,
    /// The two one-sided image enclosures do not overlap: a soundness event.
    Disagreed,
    /// The chain or a face carries no comparable enclosure/patch.
    NotApplicable,
}

impl PairingAgreement {
    /// The stable label carried in the recorded census.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Agreed => "agreed",
            Self::Disagreed => "disagreed",
            Self::NotApplicable => "not-applicable",
        }
    }
}

/// One landed trace contribution touching a crossed face.
///
/// A certified segment is one maximal chain of accepted parameter boxes from a
/// certified broadphase pair. An unresolved contribution is one `Unresolved`
/// pair; it carries no landed enclosure, so its endpoints stay undecidable with
/// that reason recorded.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentCensus {
    pair_index: usize,
    certified: bool,
    endpoints: [EndpointClass; 2],
    endpoint_edges: [Vec<(u8, i8)>; 2],
    endpoint_reasons: [Option<&'static str>; 2],
    endpoint_evidence: EvidenceClass,
    boundary_incidences: [BoundaryIncidenceClass; 2],
    restricted_roots: [Option<RestrictedRootCertificate>; 2],
    incidence_fallbacks: [Option<RestrictionFailure>; 2],
    pairing: PairingAgreement,
    pairing_record: Option<PairingRecord>,
    box_count: usize,
}

impl SegmentCensus {
    /// The index of the contributing broadphase pair in [`Contacts::pairs`].
    pub const fn pair_index(&self) -> usize {
        self.pair_index
    }

    /// Whether this contribution is a landed certified chain (rather than one
    /// unresolved pair).
    pub const fn certified(&self) -> bool {
        self.certified
    }

    /// The two endpoint classes, in chain order.
    pub const fn endpoints(&self) -> &[EndpointClass; 2] {
        &self.endpoints
    }

    /// The boundary edges each endpoint touches, as `(parameter axis, side)`
    /// with `side = -1` the lower edge and `+1` the upper one. Empty when the
    /// endpoint is not boundary-adjacent.
    pub fn endpoint_edges(&self) -> &[Vec<(u8, i8)>; 2] {
        &self.endpoint_edges
    }

    /// The recorded reason for every surviving `undecidable` endpoint; `None`
    /// when the endpoint is classified.
    pub const fn endpoint_reasons(&self) -> &[Option<&'static str>; 2] {
        &self.endpoint_reasons
    }

    /// The evidence class the endpoint classes derive from.
    pub const fn endpoint_evidence(&self) -> EvidenceClass {
        self.endpoint_evidence
    }

    /// The refined restricted-root classification of the two chain ends.
    pub const fn boundary_incidences(&self) -> &[BoundaryIncidenceClass; 2] {
        &self.boundary_incidences
    }

    /// The restricted-root certificates, when an end's restriction cooperated.
    pub const fn restricted_roots(&self) -> &[Option<RestrictedRootCertificate>; 2] {
        &self.restricted_roots
    }

    /// The typed non-cooperation reason for each end that did not name a root.
    pub const fn incidence_fallbacks(&self) -> &[Option<RestrictionFailure>; 2] {
        &self.incidence_fallbacks
    }

    /// The recomputed two-sided pairing outcome of this contribution.
    pub const fn pairing(&self) -> PairingAgreement {
        self.pairing
    }

    /// The recorded pairing evidence, when the two one-sided enclosures agreed.
    pub const fn pairing_record(&self) -> Option<&PairingRecord> {
        self.pairing_record.as_ref()
    }

    /// The number of accepted parameter boxes in this maximal chain.
    pub const fn box_count(&self) -> usize {
        self.box_count
    }
}

/// The census of one trace-crossed face.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceTraceCensus {
    leaf: usize,
    face: u32,
    n_seg_certified: usize,
    n_seg_unresolved: usize,
    n_pairs_certified: usize,
    n_pairs_unresolved: usize,
    distinct_pairs: usize,
    segments: Vec<SegmentCensus>,
    simple_arc_candidate: bool,
    simple_arc_evidence: EvidenceClass,
}

impl FaceTraceCensus {
    /// The owning leaf index.
    pub const fn leaf(&self) -> usize {
        self.leaf
    }

    /// The owning face id within the leaf.
    pub const fn face(&self) -> u32 {
        self.face
    }

    /// The number of landed certified maximal trace chains touching this face.
    pub const fn n_seg_certified(&self) -> usize {
        self.n_seg_certified
    }

    /// The number of unresolved trace contributions touching this face.
    pub const fn n_seg_unresolved(&self) -> usize {
        self.n_seg_unresolved
    }

    /// The number of distinct certified broadphase pairs that produced the
    /// certified segments.
    pub const fn n_pairs_certified(&self) -> usize {
        self.n_pairs_certified
    }

    /// The number of distinct unresolved broadphase pairs touching this face.
    pub const fn n_pairs_unresolved(&self) -> usize {
        self.n_pairs_unresolved
    }

    /// The number of distinct broadphase pairs contributing any trace evidence
    /// to this face (certified or unresolved).
    pub const fn distinct_pairs(&self) -> usize {
        self.distinct_pairs
    }

    /// The per-contribution records, in broadphase pair order.
    pub fn segments(&self) -> &[SegmentCensus] {
        &self.segments
    }

    /// Whether the face is touched by exactly one certified segment, no
    /// unresolved contribution, and that segment's two endpoints both classify
    /// `boundary-adjacent` — the §17 central question's first measurable proxy
    /// for "the complete topology is one simple transverse arc".
    pub const fn simple_arc_candidate(&self) -> bool {
        self.simple_arc_candidate
    }

    /// The evidence class the `simple_arc_candidate` verdict derives from.
    pub const fn simple_arc_evidence(&self) -> EvidenceClass {
        self.simple_arc_evidence
    }
}

/// The aggregate census over one leaf set's trace-crossed faces.
#[derive(Clone, Debug, PartialEq)]
pub struct TraceCensus {
    faces: Vec<FaceTraceCensus>,
    segment_count_histogram: BTreeMap<usize, usize>,
    certified_segment_count_histogram: BTreeMap<usize, usize>,
    pair_count_histogram: BTreeMap<usize, usize>,
    certified_pair_count_histogram: BTreeMap<usize, usize>,
    endpoint_class_histogram: BTreeMap<EndpointClass, usize>,
    endpoint_reason_histogram: BTreeMap<&'static str, usize>,
    boundary_incidence_histogram: BTreeMap<BoundaryIncidenceClass, usize>,
    pairing_agreements: BTreeMap<PairingAgreement, usize>,
    simple_arc_candidates: usize,
}

impl TraceCensus {
    /// The per-face records, in R2 cover order (deterministic).
    pub fn faces(&self) -> &[FaceTraceCensus] {
        &self.faces
    }

    /// The number of trace-crossed faces (the RZ-47 witness class).
    pub fn crossed_face_count(&self) -> usize {
        self.faces.len()
    }

    /// The total number of landed certified segments over the row.
    pub fn n_seg_certified_total(&self) -> usize {
        self.faces
            .iter()
            .map(FaceTraceCensus::n_seg_certified)
            .sum()
    }

    /// The total number of unresolved trace contributions over the row.
    pub fn n_seg_unresolved_total(&self) -> usize {
        self.faces
            .iter()
            .map(FaceTraceCensus::n_seg_unresolved)
            .sum()
    }

    /// The total number of distinct certified broadphase pairs over the row.
    pub fn n_pairs_certified_total(&self) -> usize {
        self.faces
            .iter()
            .map(FaceTraceCensus::n_pairs_certified)
            .sum()
    }

    /// The total number of distinct unresolved broadphase pairs over the row.
    pub fn n_pairs_unresolved_total(&self) -> usize {
        self.faces
            .iter()
            .map(FaceTraceCensus::n_pairs_unresolved)
            .sum()
    }

    /// The histogram of total trace contributions (certified charts plus
    /// unresolved contributions) per crossed face.
    pub fn segment_count_histogram(&self) -> &BTreeMap<usize, usize> {
        &self.segment_count_histogram
    }

    /// The histogram of certified maximal chains per crossed face.
    pub fn certified_segment_count_histogram(&self) -> &BTreeMap<usize, usize> {
        &self.certified_segment_count_histogram
    }

    /// The histogram of distinct contributing broadphase pairs per crossed
    /// face (certified plus unresolved). This is the pair-level companion of
    /// [`Self::segment_count_histogram`]: the chart count exposes chart
    /// fragmentation, the pair count exposes pair fragmentation.
    pub fn pair_count_histogram(&self) -> &BTreeMap<usize, usize> {
        &self.pair_count_histogram
    }

    /// The histogram of distinct certified broadphase pairs per crossed face.
    pub fn certified_pair_count_histogram(&self) -> &BTreeMap<usize, usize> {
        &self.certified_pair_count_histogram
    }

    /// The histogram of endpoint classes over every maximal chain end.
    pub fn endpoint_class_histogram(&self) -> &BTreeMap<EndpointClass, usize> {
        &self.endpoint_class_histogram
    }

    /// The histogram of recorded reasons for every surviving `undecidable`
    /// endpoint. Empty when every endpoint is classified.
    pub fn endpoint_reason_histogram(&self) -> &BTreeMap<&'static str, usize> {
        &self.endpoint_reason_histogram
    }

    /// The histogram of the restricted-root incidence classes over every chain
    /// end: `edge-named`, `edge-ambiguous`, `interior`, `undecidable`.
    pub fn boundary_incidence_histogram(&self) -> &BTreeMap<BoundaryIncidenceClass, usize> {
        &self.boundary_incidence_histogram
    }

    /// The histogram of the recomputed two-sided pairing outcomes over every
    /// contribution: `agreed`, `disagreed`, `not-applicable`.
    pub fn pairing_agreements(&self) -> &BTreeMap<PairingAgreement, usize> {
        &self.pairing_agreements
    }

    /// Alias for [`Self::pairing_agreements`], naming the histogram form.
    pub fn pairing_agreement_histogram(&self) -> &BTreeMap<PairingAgreement, usize> {
        &self.pairing_agreements
    }

    /// The number of faces whose complete landed trace topology is one simple
    /// transverse arc candidate.
    pub const fn simple_arc_candidates(&self) -> usize {
        self.simple_arc_candidates
    }

    /// `simple_arc_candidates / crossed_face_count` (0.0 for an empty row).
    pub fn simple_arc_candidate_fraction(&self) -> f64 {
        if self.faces.is_empty() {
            return 0.0;
        }
        self.simple_arc_candidates as f64 / self.faces.len() as f64
    }

    /// The evidence class of every aggregate field, with the actual per-run
    /// endpoint class folded into the fields that depend on it.
    pub fn field_evidence(&self) -> Vec<(&'static str, EvidenceClass)> {
        // A certified chain end with no parameter footprint is the only
        // endpoint class the landed chain cannot determine. An undecidable
        // endpoint from an unresolved pair is still a determined pair outcome.
        let certified_undecidable = self.faces.iter().any(|face| {
            face.segments.iter().any(|segment| {
                segment.certified && segment.endpoint_evidence == EvidenceClass::Undecidable
            })
        });
        let unresolved = self.faces.iter().any(|face| face.n_seg_unresolved > 0);
        let endpoints = if certified_undecidable {
            EvidenceClass::Undecidable
        } else if unresolved {
            EvidenceClass::CertifiedPairOutcome
        } else {
            EvidenceClass::CertifiedChartEnclosure
        };
        vec![
            ("crossed_face_count", EvidenceClass::CertifiedPairOutcome),
            ("n_seg_certified", EvidenceClass::CertifiedChartEnclosure),
            ("n_seg_unresolved", EvidenceClass::CertifiedPairOutcome),
            ("n_pairs_certified", EvidenceClass::CertifiedPairOutcome),
            ("n_pairs_unresolved", EvidenceClass::CertifiedPairOutcome),
            (
                "n_pairs_certified_total",
                EvidenceClass::CertifiedPairOutcome,
            ),
            (
                "n_pairs_unresolved_total",
                EvidenceClass::CertifiedPairOutcome,
            ),
            ("distinct_pairs", EvidenceClass::CertifiedPairOutcome),
            (
                "segment_count_histogram",
                EvidenceClass::CertifiedPairOutcome,
            ),
            (
                "certified_segment_count_histogram",
                EvidenceClass::CertifiedChartEnclosure,
            ),
            ("pair_count_histogram", EvidenceClass::CertifiedPairOutcome),
            (
                "certified_pair_count_histogram",
                EvidenceClass::CertifiedPairOutcome,
            ),
            ("endpoint_class_histogram", endpoints),
            ("endpoint_reason_histogram", endpoints),
            ("boundary_incidence_histogram", endpoints),
            ("pairing_agreements", EvidenceClass::CertifiedChartEnclosure),
            ("simple_arc_candidates", endpoints),
            ("simple_arc_candidate_fraction", endpoints),
        ]
    }
}

/// Read the trace-topology census of `contacts` over the authored `leaves`.
///
/// The `leaves` are the authored-domain authority: an R2 witness naming a leaf
/// or face outside them is not a crossed face of this row and is not counted.
/// The returned records are deterministic (cover order for faces, broadphase
/// order for contributions, `BTreeMap` for every histogram), so two calls on
/// identical inputs are identical values (G11).
pub fn census(leaves: &[LeafSolid], contacts: &Contacts) -> TraceCensus {
    let mut faces: Vec<FaceTraceCensus> = Vec::new();
    for cell in contacts.cover().excluded() {
        if !cell.witness().detail().contains("trace crosses the cell") {
            continue;
        }
        if !face_exists(leaves, cell.leaf(), cell.face()) {
            continue;
        }

        let mut n_seg_certified = 0usize;
        let mut n_seg_unresolved = 0usize;
        let mut n_pairs_certified = 0usize;
        let mut n_pairs_unresolved = 0usize;
        let mut distinct_pairs = 0usize;
        let mut segments: Vec<SegmentCensus> = Vec::new();

        for (pair_index, pair) in contacts.pairs().iter().enumerate() {
            let touches = touches_face(pair.left(), cell.leaf(), cell.face())
                || touches_face(pair.right(), cell.leaf(), cell.face());
            if !touches {
                continue;
            }
            match pair.outcome() {
                PairOutcome::Certified(chain) => {
                    n_pairs_certified += 1;
                    distinct_pairs += 1;
                    let left_face = touches_face(pair.left(), cell.leaf(), cell.face());
                    let side = if left_face {
                        ChainSide::Left
                    } else {
                        ChainSide::Right
                    };
                    let chains = chain.maximal_chains();
                    n_seg_certified += chains.len();
                    for chain_indices in chains {
                        let (endpoints, edges, reasons, endpoint_evidence) =
                            chain_endpoints(chain, &chain_indices, side);
                        let (boundary_incidences, restricted_roots, incidence_fallbacks) =
                            chain_boundary_incidences(
                                leaves,
                                pair,
                                chain,
                                &chain_indices,
                                side,
                                endpoints,
                                &edges,
                            );
                        let (pairing, pairing_record) =
                            chain_pairing(leaves, pair, chain, &chain_indices);
                        segments.push(SegmentCensus {
                            pair_index,
                            certified: true,
                            endpoints,
                            endpoint_edges: edges,
                            endpoint_reasons: reasons,
                            endpoint_evidence,
                            boundary_incidences,
                            restricted_roots,
                            incidence_fallbacks,
                            pairing,
                            pairing_record,
                            box_count: chain_indices.len(),
                        });
                    }
                }
                PairOutcome::Unresolved(_) => {
                    n_pairs_unresolved += 1;
                    distinct_pairs += 1;
                    n_seg_unresolved += 1;
                    segments.push(SegmentCensus {
                        pair_index,
                        certified: false,
                        endpoints: [EndpointClass::Undecidable; 2],
                        endpoint_edges: [Vec::new(), Vec::new()],
                        endpoint_reasons: [
                            Some("the broadphase pair is unresolved"),
                            Some("the broadphase pair is unresolved"),
                        ],
                        endpoint_evidence: EvidenceClass::Undecidable,
                        boundary_incidences: [BoundaryIncidenceClass::Undecidable; 2],
                        restricted_roots: [None, None],
                        incidence_fallbacks: [
                            Some(RestrictionFailure::MissingParameterEnclosure),
                            Some(RestrictionFailure::MissingParameterEnclosure),
                        ],
                        pairing: PairingAgreement::NotApplicable,
                        pairing_record: None,
                        box_count: 0,
                    });
                }
                PairOutcome::Refused(_) => {}
            }
        }

        let candidate_segment = segments.iter().find(|segment| {
            segment.certified && segment.endpoints == [EndpointClass::BoundaryAdjacent; 2]
        });
        let simple_arc_candidate = n_seg_certified == 1
            && n_seg_unresolved == 0
            && segments.len() == 1
            && candidate_segment.is_some();
        let simple_arc_evidence = if simple_arc_candidate {
            EvidenceClass::CertifiedChartEnclosure
        } else if segments
            .iter()
            .any(|segment| segment.endpoint_evidence == EvidenceClass::Undecidable)
        {
            EvidenceClass::Undecidable
        } else {
            EvidenceClass::CertifiedChartEnclosure
        };

        faces.push(FaceTraceCensus {
            leaf: cell.leaf(),
            face: cell.face(),
            n_seg_certified,
            n_seg_unresolved,
            n_pairs_certified,
            n_pairs_unresolved,
            distinct_pairs,
            segments,
            simple_arc_candidate,
            simple_arc_evidence,
        });
    }

    let mut segment_count_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut certified_segment_count_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut pair_count_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut certified_pair_count_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut endpoint_class_histogram: BTreeMap<EndpointClass, usize> = BTreeMap::new();
    let mut endpoint_reason_histogram: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut boundary_incidence_histogram: BTreeMap<BoundaryIncidenceClass, usize> = BTreeMap::new();
    let mut pairing_agreements: BTreeMap<PairingAgreement, usize> = BTreeMap::new();
    let mut simple_arc_candidates = 0usize;
    for face in &faces {
        let contributions = face.n_seg_certified + face.n_seg_unresolved;
        *segment_count_histogram.entry(contributions).or_insert(0) += 1;
        *certified_segment_count_histogram
            .entry(face.n_seg_certified)
            .or_insert(0) += 1;
        *pair_count_histogram
            .entry(face.n_pairs_certified + face.n_pairs_unresolved)
            .or_insert(0) += 1;
        *certified_pair_count_histogram
            .entry(face.n_pairs_certified)
            .or_insert(0) += 1;
        for segment in &face.segments {
            for (index, endpoint) in segment.endpoints.iter().enumerate() {
                *endpoint_class_histogram.entry(*endpoint).or_insert(0) += 1;
                if let Some(reason) = segment.endpoint_reasons.get(index).copied().flatten() {
                    *endpoint_reason_histogram.entry(reason).or_insert(0) += 1;
                }
            }
            for class in segment.boundary_incidences {
                *boundary_incidence_histogram.entry(class).or_insert(0) += 1;
            }
            *pairing_agreements.entry(segment.pairing).or_insert(0) += 1;
        }
        if face.simple_arc_candidate {
            simple_arc_candidates += 1;
        }
    }

    TraceCensus {
        faces,
        segment_count_histogram,
        certified_segment_count_histogram,
        pair_count_histogram,
        certified_pair_count_histogram,
        endpoint_class_histogram,
        endpoint_reason_histogram,
        boundary_incidence_histogram,
        pairing_agreements,
        simple_arc_candidates,
    }
}

/// Whether `(leaf, face)` is an authored face of the row.
fn face_exists(leaves: &[LeafSolid], leaf: usize, face: u32) -> bool {
    let Some(index) = usize::try_from(face).ok() else {
        return false;
    };
    leaves
        .get(leaf)
        .and_then(|leaf| leaf.boundary().faces().get(index))
        .is_some()
}

/// Whether one pair endpoint names the given face.
fn touches_face(endpoint: super::nary::FaceRef, leaf: usize, face: u32) -> bool {
    endpoint.leaf() == leaf && endpoint.face() == face
}

/// Which face of the pair the census record is reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChainSide {
    /// The pair's left face: parameters `(u, v)`.
    Left,
    /// The pair's right face: parameters `(s, t)`.
    Right,
}

type ChainEndpointsSummary = (
    [EndpointClass; 2],
    [Vec<(u8, i8)>; 2],
    [Option<&'static str>; 2],
    EvidenceClass,
);

/// The endpoint classes, touched edges, and undecidable reasons of one
/// maximal certified chain, read from the owning face's parameter footprint.
///
/// The end boxes' enclosures are certified by construction (they are the boxes
/// that passed Krawczyk acceptance), so an end footprint that intersects `∂D`
/// is `boundary-adjacent` and one strictly inside `D` is `interior`. A chart
/// landed before the chain was carried has no parameter enclosure: it falls
/// back to the certified boundary incidences, and otherwise stays undecidable
/// with its reason recorded.
fn chain_endpoints(
    chain: &CertifiedTraceChain,
    chain_indices: &[usize],
    side: ChainSide,
) -> ChainEndpointsSummary {
    let first = chain_indices
        .first()
        .and_then(|index| chain.links().get(*index));
    let last = chain_indices
        .last()
        .and_then(|index| chain.links().get(*index));
    let (first_class, first_edges, first_reason) = classify_link_end(chain, first, side);
    let (last_class, last_edges, last_reason) = classify_link_end(chain, last, side);
    let evidence =
        if first_class == EndpointClass::Undecidable || last_class == EndpointClass::Undecidable {
            EvidenceClass::Undecidable
        } else {
            EvidenceClass::CertifiedChartEnclosure
        };
    (
        [first_class, last_class],
        [first_edges, last_edges],
        [first_reason, last_reason],
        evidence,
    )
}

/// Classify one chain end against the owning face's `[0, 1]^2` parameter
/// domain.
fn classify_link_end(
    chain: &CertifiedTraceChain,
    link: Option<&TraceLink>,
    side: ChainSide,
) -> (EndpointClass, Vec<(u8, i8)>, Option<&'static str>) {
    let Some(link) = link else {
        return (
            EndpointClass::Undecidable,
            Vec::new(),
            Some("the maximal chain is empty"),
        );
    };
    if let Some(enclosure) = link.enclosure() {
        let offset = match side {
            ChainSide::Left => 0,
            ChainSide::Right => 2,
        };
        let Some(u) = enclosure.get(offset).copied() else {
            return (
                EndpointClass::Undecidable,
                Vec::new(),
                Some("the accepted enclosure has no first parameter interval"),
            );
        };
        let Some(v) = enclosure.get(offset + 1).copied() else {
            return (
                EndpointClass::Undecidable,
                Vec::new(),
                Some("the accepted enclosure has no second parameter interval"),
            );
        };
        if !u[0].is_finite()
            || !u[1].is_finite()
            || !v[0].is_finite()
            || !v[1].is_finite()
            || u[0] > u[1]
            || v[0] > v[1]
        {
            return (
                EndpointClass::Undecidable,
                Vec::new(),
                Some("the accepted enclosure is not a finite ordered footprint"),
            );
        }
        if u[0] > 0.0 && u[1] < 1.0 && v[0] > 0.0 && v[1] < 1.0 {
            return (EndpointClass::Interior, Vec::new(), None);
        }
        let mut edges = Vec::new();
        if u[0] <= 0.0 {
            edges.push((0, -1));
        }
        if u[1] >= 1.0 {
            edges.push((0, 1));
        }
        if v[0] <= 0.0 {
            edges.push((1, -1));
        }
        if v[1] >= 1.0 {
            edges.push((1, 1));
        }
        if edges.is_empty() {
            return (
                EndpointClass::Undecidable,
                Vec::new(),
                Some("the accepted enclosure lies outside the face domain"),
            );
        }
        return (EndpointClass::BoundaryAdjacent, edges, None);
    }

    // Legacy chart: no parameter footprint was retained. The certified chart
    // boundary incidences are the only landed endpoint evidence.
    let chart = chain.charts().get(link.chart_index());
    if let Some(chart) = chart {
        if chart.boundary_incidences().len() == 2 {
            let edges = chart
                .boundary_incidences()
                .iter()
                .map(|incidence| (incidence.axis(), incidence.side()))
                .collect();
            return (EndpointClass::BoundaryAdjacent, edges, None);
        }
    }
    (
        EndpointClass::Undecidable,
        Vec::new(),
        Some("the chart carries no parameter enclosure"),
    )
}

/// The target isolation width of the restricted 1D root (parameter units).
/// H-3: a dimensionless width on the unit domain, not a model-space length.
const RESTRICTED_ROOT_TAU: f64 = 1.0e-6; // H-3: restricted-root isolation width, parameter units

/// The subdivision budget of one restricted-root isolation. Deterministic and
/// bounded; an exhausted budget is a typed fallback, never a guess.
const RESTRICTED_ROOT_BUDGET: u32 = 256;

/// The refined evidence of one chain end.
type EndpointIncidence = (
    BoundaryIncidenceClass,
    Option<RestrictedRootCertificate>,
    Option<RestrictionFailure>,
);

/// Refine both ends of one maximal chain to restricted-root certificates where
/// their boundary-adjacent footprints cooperate (TT-1B, theory §10).
fn chain_boundary_incidences(
    leaves: &[LeafSolid],
    pair: &FacePairContact,
    chain: &CertifiedTraceChain,
    chain_indices: &[usize],
    side: ChainSide,
    endpoints: [EndpointClass; 2],
    edges: &[Vec<(u8, i8)>; 2],
) -> (
    [BoundaryIncidenceClass; 2],
    [Option<RestrictedRootCertificate>; 2],
    [Option<RestrictionFailure>; 2],
) {
    let first = refine_endpoint(
        leaves,
        pair,
        chain,
        chain_indices,
        side,
        (0, endpoints[0], &edges[0]),
    );
    let last = refine_endpoint(
        leaves,
        pair,
        chain,
        chain_indices,
        side,
        (1, endpoints[1], &edges[1]),
    );
    ([first.0, last.0], [first.1, last.1], [first.2, last.2])
}

/// Refine one chain end against its candidate boundary edges.
fn refine_endpoint(
    leaves: &[LeafSolid],
    pair: &FacePairContact,
    chain: &CertifiedTraceChain,
    chain_indices: &[usize],
    side: ChainSide,
    end_spec: (usize, EndpointClass, &[(u8, i8)]),
) -> EndpointIncidence {
    let (end, endpoint, edges) = end_spec;
    match endpoint {
        EndpointClass::Interior => (BoundaryIncidenceClass::Interior, None, None),
        EndpointClass::Undecidable => (BoundaryIncidenceClass::Undecidable, None, None),
        EndpointClass::BoundaryAdjacent => {
            refine_boundary_endpoint(leaves, pair, chain, chain_indices, side, end, edges)
        }
    }
}

/// Restrict the 4D system of one boundary-adjacent end to each candidate edge's
/// parameter line and isolate a 1D root.
fn refine_boundary_endpoint(
    leaves: &[LeafSolid],
    pair: &FacePairContact,
    chain: &CertifiedTraceChain,
    chain_indices: &[usize],
    side: ChainSide,
    end: usize,
    edges: &[(u8, i8)],
) -> EndpointIncidence {
    let index = if end == 0 {
        chain_indices.first()
    } else {
        chain_indices.last()
    };
    let Some(link) = index.and_then(|index| chain.links().get(*index)) else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::MissingParameterEnclosure),
        );
    };
    let Some(enclosure) = link.enclosure().copied() else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::MissingParameterEnclosure),
        );
    };
    if !enclosure.iter().all(|interval| {
        interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
    }) {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::DegenerateFootprint),
        );
    }
    let Some(chart) = chain.charts().get(link.chart_index()) else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::MissingParameterEnclosure),
        );
    };
    let (own_face, other_face) = match side {
        ChainSide::Left => (pair.left(), pair.right()),
        ChainSide::Right => (pair.right(), pair.left()),
    };
    let Some(own_leaf) = leaves.get(own_face.leaf()) else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::MissingCarrierPatch),
        );
    };
    let Some(other_leaf) = leaves.get(other_face.leaf()) else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::MissingCarrierPatch),
        );
    };
    let (Ok(own_patch), Ok(other_patch)) = (
        face_local_patch(own_leaf, own_face),
        face_local_patch(other_leaf, other_face),
    ) else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::MissingCarrierPatch),
        );
    };
    let own_offset = match side {
        ChainSide::Left => 0,
        ChainSide::Right => 2,
    };
    let other_offset = match side {
        ChainSide::Left => 2,
        ChainSide::Right => 0,
    };
    let Some(other_u) = enclosure.get(other_offset).copied() else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::DegenerateFootprint),
        );
    };
    let Some(other_v) = enclosure.get(other_offset + 1).copied() else {
        return (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(RestrictionFailure::DegenerateFootprint),
        );
    };
    let other_parameter = [
        0.5 * other_u[0] + 0.5 * other_u[1],
        0.5 * other_v[0] + 0.5 * other_v[1],
    ];

    let mut certificates: Vec<RestrictedRootCertificate> = Vec::new();
    let mut failure: Option<RestrictionFailure> = None;
    for &(edge_axis, edge_side) in edges {
        if edge_axis > 1 {
            continue;
        }
        let free_axis = 1 - edge_axis;
        let Some(footprint) = enclosure.get(own_offset + free_axis as usize).copied() else {
            failure.get_or_insert(RestrictionFailure::DegenerateFootprint);
            continue;
        };
        match restricted_root(
            &own_patch,
            &other_patch,
            edge_axis,
            edge_side,
            chart.projection(),
            footprint,
            other_parameter,
        ) {
            Ok(root) => {
                let mut chain_parameters = enclosure;
                let Some(edge_interval) = chain_parameters.get_mut(own_offset + edge_axis as usize)
                else {
                    failure.get_or_insert(RestrictionFailure::CertificateRejected);
                    continue;
                };
                *edge_interval = {
                    let fixed = if edge_side < 0 { 0.0 } else { 1.0 };
                    [fixed, fixed]
                };
                let Some(free_slot) = chain_parameters.get_mut(own_offset + free_axis as usize)
                else {
                    failure.get_or_insert(RestrictionFailure::CertificateRejected);
                    continue;
                };
                *free_slot = root;
                let Some(edge) =
                    BoundaryEdge::new(own_face.leaf(), own_face.face(), edge_axis, edge_side)
                else {
                    failure.get_or_insert(RestrictionFailure::CertificateRejected);
                    continue;
                };
                match RestrictedRootCertificate::from_parts(edge, root, footprint, chain_parameters)
                {
                    Some(certificate) => certificates.push(certificate),
                    None => {
                        failure.get_or_insert(RestrictionFailure::CertificateRejected);
                    }
                }
            }
            Err(reason) => {
                failure.get_or_insert(reason);
            }
        }
    }

    match certificates.len() {
        0 => (
            BoundaryIncidenceClass::Undecidable,
            None,
            Some(failure.unwrap_or(RestrictionFailure::NoIsolatedRoot)),
        ),
        1 => (BoundaryIncidenceClass::EdgeNamed, certificates.pop(), None),
        _ => (
            BoundaryIncidenceClass::EdgeAmbiguous,
            None,
            Some(RestrictionFailure::MultipleRoots),
        ),
    }
}

/// The exact 1D restriction of the 4D pair system to one face edge line.
///
/// The fixed face is held on its boundary edge, the other face is held at the
/// endpoint footprint's parameter centre, and one world coordinate's residual
/// is written in Bernstein form (the edge row of the rational net, multiplied
/// through by both denominators). The landed isolator then names the isolated
/// root inside the end's own footprint projection.
fn restricted_root(
    own: &super::nary::carrier_bspline::RationalPatch,
    other: &super::nary::carrier_bspline::RationalPatch,
    edge_axis: u8,
    edge_side: i8,
    projection: u8,
    footprint: [f64; 2],
    other_parameter: [f64; 2],
) -> Result<[f64; 2], RestrictionFailure> {
    let (own_numerator, own_denominator) = own
        .edge_homogeneous(edge_axis as usize, edge_side)
        .ok_or(RestrictionFailure::DegenerateRestriction)?;
    let (other_numerator, other_denominator) = other
        .homogeneous_at(other_parameter[0], other_parameter[1])
        .ok_or(RestrictionFailure::MissingCarrierPatch)?;
    let degree = own_denominator.len();
    if degree < 2
        || own_denominator
            .iter()
            .any(|coefficient| !coefficient.is_finite())
    {
        return Err(RestrictionFailure::DegenerateRestriction);
    }
    let centre = 0.5 * footprint[0] + 0.5 * footprint[1];
    let mut order = [0usize, 1, 2, 3];
    let first = projection as usize;
    if first < 3 {
        order.swap(0, first);
    }
    let mut saw_multiple = false;
    for axis in order {
        let mut coefficients = Vec::with_capacity(degree);
        for index in 0..degree {
            let Some(own_value) = own_numerator.get(axis).and_then(|row| row.get(index)) else {
                return Err(RestrictionFailure::DegenerateRestriction);
            };
            let Some(own_weight) = own_denominator.get(index) else {
                return Err(RestrictionFailure::DegenerateRestriction);
            };
            coefficients.push(
                own_value * other_denominator
                    - other_numerator.get(axis).copied().unwrap_or(0.0) * own_weight,
            );
        }
        if coefficients.iter().any(|value| !value.is_finite()) {
            return Err(RestrictionFailure::NonFiniteRoot);
        }
        if coefficients.iter().all(|value| *value == 0.0) {
            continue;
        }
        let mut budget = Budget::new(RESTRICTED_ROOT_BUDGET, 0, 0);
        let Ok(certified) =
            isolate_roots(&coefficients, (0.0, 1.0), RESTRICTED_ROOT_TAU, &mut budget)
        else {
            continue;
        };
        let matching: Vec<[f64; 2]> = certified
            .value
            .iter()
            .map(|interval| [interval.inf(), interval.sup()])
            .filter(|interval| {
                interval.iter().all(|value| value.is_finite())
                    && interval[1] >= footprint[0]
                    && interval[0] <= footprint[1]
                    && interval[0] <= centre
                    && centre <= interval[1]
            })
            .collect();
        match matching.len() {
            0 => {}
            1 => {
                if let Some(root) = matching.first().copied() {
                    return Ok(root);
                }
            }
            _ => {
                saw_multiple = true;
            }
        }
    }
    if saw_multiple {
        Err(RestrictionFailure::MultipleRoots)
    } else {
        Err(RestrictionFailure::NoIsolatedRoot)
    }
}

/// Recompute both faces' world enclosures over the shared accepted boxes and
/// classify their two-sided consistency (TT-1B, theory §13).
fn chain_pairing(
    leaves: &[LeafSolid],
    pair: &FacePairContact,
    chain: &CertifiedTraceChain,
    chain_indices: &[usize],
) -> (PairingAgreement, Option<PairingRecord>) {
    let Some(left_leaf) = leaves.get(pair.left().leaf()) else {
        return (PairingAgreement::NotApplicable, None);
    };
    let Some(right_leaf) = leaves.get(pair.right().leaf()) else {
        return (PairingAgreement::NotApplicable, None);
    };
    let (Ok(left_patch), Ok(right_patch)) = (
        face_local_patch(left_leaf, pair.left()),
        face_local_patch(right_leaf, pair.right()),
    ) else {
        return (PairingAgreement::NotApplicable, None);
    };
    let mut left_hull: Option<[[f64; 3]; 2]> = None;
    let mut right_hull: Option<[[f64; 3]; 2]> = None;
    for index in chain_indices {
        let Some(link) = chain.links().get(*index) else {
            return (PairingAgreement::NotApplicable, None);
        };
        let Some(enclosure) = link.enclosure().copied() else {
            return (PairingAgreement::NotApplicable, None);
        };
        if !enclosure.iter().all(|interval| {
            interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
        }) {
            return (PairingAgreement::NotApplicable, None);
        }
        let Ok(left_box) = left_patch.enclose(
            enclosure[0][0],
            enclosure[0][1],
            enclosure[1][0],
            enclosure[1][1],
        ) else {
            return (PairingAgreement::NotApplicable, None);
        };
        let Ok(right_box) = right_patch.enclose(
            enclosure[2][0],
            enclosure[2][1],
            enclosure[3][0],
            enclosure[3][1],
        ) else {
            return (PairingAgreement::NotApplicable, None);
        };
        if PairingRecord::from_parts(left_box, right_box).is_none() {
            return (PairingAgreement::Disagreed, None);
        }
        left_hull = Some(match left_hull {
            Some(hull) => hull_box(hull, left_box),
            None => left_box,
        });
        right_hull = Some(match right_hull {
            Some(hull) => hull_box(hull, right_box),
            None => right_box,
        });
    }
    let (Some(left), Some(right)) = (left_hull, right_hull) else {
        return (PairingAgreement::NotApplicable, None);
    };
    match PairingRecord::from_parts(left, right) {
        Some(record) => (PairingAgreement::Agreed, Some(record)),
        None => (PairingAgreement::Disagreed, None),
    }
}

/// The axis-aligned hull of two finite ordered world boxes.
fn hull_box(left: [[f64; 3]; 2], right: [[f64; 3]; 2]) -> [[f64; 3]; 2] {
    [
        [
            left[0][0].min(right[0][0]),
            left[0][1].min(right[0][1]),
            left[0][2].min(right[0][2]),
        ],
        [
            left[1][0].max(right[1][0]),
            left[1][1].max(right[1][1]),
            left[1][2].max(right[1][2]),
        ],
    ]
}

#[cfg(test)]
mod tests {
    trait TestExpect<T> {
        fn must(self, msg: &str) -> Result<T, String>;
    }
    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> Result<T, String> {
            self.ok_or_else(|| msg.to_string())
        }
    }
    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> Result<T, String> {
            self.map_err(|err| format!("{msg}: {err:?}"))
        }
    }
    use super::*;
    use crate::boolean::nary::{
        BoundaryIncidence, CarrierClass, ExcludedLeaf, ExhaustivenessTier, FacePairContact,
        FaceRef, IntersectionCover, LeafBoundary, LeafSolid, PairOutcome, RegularChart,
        TraceFailure, UniquenessWitness,
    };

    /// A closed tetrahedron (the smallest audited leaf), used only as the
    /// authored-domain authority.
    fn tetra() -> Result<LeafSolid, String> {
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let faces = vec![
            (vec![0, 2, 1], vec![CarrierClass::Line; 3]),
            (vec![0, 1, 3], vec![CarrierClass::Line; 3]),
            (vec![1, 2, 3], vec![CarrierClass::Line; 3]),
            (vec![2, 0, 3], vec![CarrierClass::Line; 3]),
        ];
        let boundary =
            LeafBoundary::from_parts(vertices, faces).must("the tetrahedron is closed")?;
        Ok(LeafSolid::from_boundary(7, boundary))
    }

    fn witness() -> Result<UniquenessWitness, String> {
        UniquenessWitness::certified([0.0, 0.0, 0.0], [1.0; 3], 0.0)
            .must("a finite witness is certified")
    }

    fn chart(incidences: usize) -> Result<RegularChart, String> {
        let rows = (0..incidences)
            .filter_map(|index| {
                BoundaryIncidence::at((index % 3) as u8, if index % 2 == 0 { -1 } else { 1 })
            })
            .collect();
        RegularChart::from_parts(0, (0.5, 1.5), witness()?, rows).must("the chart admits")
    }

    fn trace_witness() -> TraceFailure {
        TraceFailure::new(
            "R2-contact",
            "cover leaf 0 face 0: a certified trace crosses the cell",
        )
    }

    fn contacts(pairs: Vec<FacePairContact>, face: u32) -> Contacts {
        let excluded = ExcludedLeaf::new(0, face, trace_witness());
        let cover = IntersectionCover::from_parts_with_singular(
            Vec::new(),
            vec![excluded],
            Vec::new(),
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        Contacts::from_parts(pairs, cover)
    }

    fn pair(index: u32, outcome: PairOutcome) -> FacePairContact {
        FacePairContact::new(FaceRef::new(0, 0), FaceRef::new(0, index), outcome)
    }

    fn certified(charts: Vec<RegularChart>) -> CertifiedTraceChain {
        CertifiedTraceChain::from_charts(charts)
    }

    fn chain_with_boxes(
        charts: Vec<RegularChart>,
        boxes: Vec<[[f64; 2]; 4]>,
    ) -> CertifiedTraceChain {
        CertifiedTraceChain::from_accepted(charts, boxes)
    }

    #[test]
    fn one_certified_arc_with_two_boundary_incidences_is_a_simple_arc_candidate(
    ) -> Result<(), String> {
        let leaves = vec![tetra()?];
        let contacts = contacts(
            vec![pair(1, PairOutcome::Certified(certified(vec![chart(2)?])))],
            0,
        );
        let row = census(&leaves, &contacts);
        assert_eq!(row.crossed_face_count(), 1);
        let face = row
            .faces()
            .first()
            .ok_or_else(|| String::from("the crossed face is recorded"))?;
        assert_eq!(face.n_seg_certified(), 1);
        assert_eq!(face.n_seg_unresolved(), 0);
        assert_eq!(face.n_pairs_certified(), 1);
        assert_eq!(face.distinct_pairs(), 1);
        assert!(face.simple_arc_candidate());
        assert_eq!(
            face.simple_arc_evidence(),
            EvidenceClass::CertifiedChartEnclosure
        );
        assert_eq!(
            row.endpoint_class_histogram()
                .get(&EndpointClass::BoundaryAdjacent),
            Some(&2)
        );
        assert_eq!(row.simple_arc_candidates(), 1);
        assert_eq!(row.simple_arc_candidate_fraction(), 1.0);
        Ok(())
    }

    #[test]
    fn a_chart_without_boundary_incidences_keeps_its_endpoints_undecidable() -> Result<(), String> {
        let leaves = vec![tetra()?];
        let contacts = contacts(
            vec![pair(1, PairOutcome::Certified(certified(vec![chart(0)?])))],
            0,
        );
        let row = census(&leaves, &contacts);
        let face = row
            .faces()
            .first()
            .ok_or_else(|| String::from("the crossed face is recorded"))?;
        assert_eq!(face.n_seg_certified(), 1);
        assert!(!face.simple_arc_candidate());
        assert_eq!(face.simple_arc_evidence(), EvidenceClass::Undecidable);
        assert_eq!(
            row.endpoint_class_histogram()
                .get(&EndpointClass::Undecidable),
            Some(&2)
        );
        assert_eq!(row.simple_arc_candidates(), 0);
        Ok(())
    }

    #[test]
    fn a_retained_chain_is_one_segment_with_classified_end_footprints() -> Result<(), String> {
        let leaves = vec![tetra()?];
        let chain = chain_with_boxes(
            vec![chart(0)?, chart(0)?],
            vec![
                [[0.0, 0.005], [0.2, 0.4], [0.1, 0.2], [0.1, 0.2]],
                [[0.004, 0.01], [0.2, 0.4], [0.1, 0.2], [0.1, 0.2]],
            ],
        );
        assert_eq!(chain.maximal_chains().len(), 1);
        let contacts = contacts(vec![pair(1, PairOutcome::Certified(chain))], 0);
        let row = census(&leaves, &contacts);
        let face = row
            .faces()
            .first()
            .ok_or_else(|| String::from("the crossed face is recorded"))?;
        assert_eq!(
            face.n_seg_certified(),
            1,
            "the two adjacent boxes are one maximal chain"
        );
        let segment = face
            .segments()
            .first()
            .ok_or_else(|| String::from("the chain is recorded"))?;
        assert_eq!(
            segment.endpoints(),
            &[EndpointClass::BoundaryAdjacent, EndpointClass::Interior]
        );
        assert_eq!(segment.box_count(), 2);
        assert_eq!(segment.endpoint_edges().first(), Some(&vec![(0, -1)]));
        assert!(segment.endpoint_edges().get(1).is_some_and(Vec::is_empty));
        assert_eq!(
            segment.endpoint_evidence(),
            EvidenceClass::CertifiedChartEnclosure
        );
        assert_eq!(
            row.endpoint_class_histogram()
                .get(&EndpointClass::BoundaryAdjacent),
            Some(&1)
        );
        assert_eq!(
            row.endpoint_class_histogram().get(&EndpointClass::Interior),
            Some(&1)
        );
        assert!(!face.simple_arc_candidate());
        assert!(row.endpoint_reason_histogram().is_empty());
        Ok(())
    }

    #[test]
    fn certified_and_unresolved_contributions_are_counted_distinctly_per_pair() -> Result<(), String>
    {
        let leaves = vec![tetra()?];
        let contacts = contacts(
            vec![
                pair(
                    1,
                    PairOutcome::Certified(certified(vec![chart(2)?, chart(2)?])),
                ),
                pair(
                    2,
                    PairOutcome::Unresolved(TraceFailure::new("R2-contact", "unresolved")),
                ),
                pair(
                    3,
                    PairOutcome::Refused(TraceFailure::new("R2-contact", "refused")),
                ),
            ],
            0,
        );
        let row = census(&leaves, &contacts);
        let face = row
            .faces()
            .first()
            .ok_or_else(|| String::from("the crossed face is recorded"))?;
        assert_eq!(face.n_seg_certified(), 2);
        assert_eq!(face.n_seg_unresolved(), 1);
        assert_eq!(face.n_pairs_certified(), 1);
        assert_eq!(face.n_pairs_unresolved(), 1);
        assert_eq!(face.distinct_pairs(), 2);
        assert!(!face.simple_arc_candidate());
        assert_eq!(row.segment_count_histogram().get(&3), Some(&1));
        assert_eq!(row.certified_segment_count_histogram().get(&2), Some(&1));
        assert_eq!(row.pair_count_histogram().get(&2), Some(&1));
        assert_eq!(row.certified_pair_count_histogram().get(&1), Some(&1));
        assert_eq!(row.n_pairs_certified_total(), 1);
        assert_eq!(row.n_pairs_unresolved_total(), 1);
        assert_eq!(row.simple_arc_candidates(), 0);
        Ok(())
    }

    #[test]
    fn the_census_is_deterministic_and_ignores_non_trace_exclusions() -> Result<(), String> {
        let leaves = vec![tetra()?];
        let mut cover = IntersectionCover::from_parts_with_singular(
            Vec::new(),
            vec![ExcludedLeaf::new(
                0,
                1,
                TraceFailure::new("R2-contact", "cover leaf 0 face 1: carrier failure"),
            )],
            Vec::new(),
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        let pairs = vec![pair(1, PairOutcome::Certified(certified(vec![chart(2)?])))];
        let first = census(&leaves, &Contacts::from_parts(pairs.clone(), cover.clone()));
        let second = census(&leaves, &Contacts::from_parts(pairs, cover.clone()));
        assert_eq!(first, second);
        assert_eq!(
            first.crossed_face_count(),
            0,
            "only trace witnesses are crossed"
        );

        // A witness naming an unauthored face is not a crossed face of the row.
        cover = IntersectionCover::from_parts_with_singular(
            Vec::new(),
            vec![ExcludedLeaf::new(0, 99, trace_witness())],
            Vec::new(),
            Vec::new(),
            ExhaustivenessTier::Incomplete,
        );
        let row = census(&leaves, &Contacts::from_parts(Vec::new(), cover));
        assert_eq!(row.crossed_face_count(), 0);
        Ok(())
    }

    #[test]
    fn the_restricted_root_certificate_rejects_a_root_outside_the_footprint() -> Result<(), String>
    {
        let edge = BoundaryEdge::new(0, 0, 0, -1)
            .ok_or_else(|| String::from("the lower u edge is valid"))?;
        let chain_parameters = [[0.0, 0.001], [0.14, 0.16], [0.1, 0.2], [0.1, 0.2]];
        let accepted =
            RestrictedRootCertificate::from_parts(edge, [0.14, 0.16], [0.1, 0.2], chain_parameters);
        assert!(
            accepted.is_some(),
            "a root interval meeting the footprint projection is admitted"
        );

        let corrupted =
            RestrictedRootCertificate::from_parts(edge, [0.8, 0.9], [0.1, 0.2], chain_parameters);
        assert!(
            corrupted.is_none(),
            "a root interval outside the chart footprint projection is rejected"
        );

        let mut displaced_edge = chain_parameters;
        if let Some(first) = displaced_edge.first_mut() {
            *first = [0.5, 0.6];
        }
        assert!(
            RestrictedRootCertificate::from_parts(edge, [0.14, 0.16], [0.1, 0.2], displaced_edge,)
                .is_none(),
            "a chain edge coordinate that excludes the boundary value is rejected"
        );
        Ok(())
    }

    #[test]
    fn the_pairing_record_rejects_non_overlapping_enclosures() -> Result<(), String> {
        let left = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]];
        let right = [[0.5, 0.5, 0.5], [1.5, 1.5, 1.5]];
        let record = PairingRecord::from_parts(left, right);
        assert!(
            record.is_some(),
            "two overlapping one-sided enclosures agree"
        );
        let record = record.ok_or_else(|| String::from("the overlapping pair is recorded"))?;
        assert_eq!(
            record.shared_enclosure(),
            [[0.5, 0.5, 0.5], [1.0, 1.0, 1.0]]
        );

        let disjoint = PairingRecord::from_parts(left, [[2.0, 2.0, 2.0], [3.0, 3.0, 3.0]]);
        assert!(
            disjoint.is_none(),
            "non-overlapping one-sided enclosures are rejected as corrupted"
        );
        Ok(())
    }

    #[test]
    fn the_new_histograms_account_for_every_endpoint_and_contribution() -> Result<(), String> {
        let leaves = vec![tetra()?];
        let chain = chain_with_boxes(
            vec![chart(0)?, chart(0)?],
            vec![
                [[0.0, 0.005], [0.2, 0.4], [0.1, 0.2], [0.1, 0.2]],
                [[0.004, 0.01], [0.2, 0.4], [0.1, 0.2], [0.1, 0.2]],
            ],
        );
        let contacts = contacts(vec![pair(1, PairOutcome::Certified(chain))], 0);
        let row = census(&leaves, &contacts);
        let total_segments: usize = row.faces().iter().map(|face| face.segments().len()).sum();
        let incidences: usize = row.boundary_incidence_histogram().values().sum();
        assert_eq!(incidences, 2 * total_segments);
        let pairings: usize = row.pairing_agreements().values().sum();
        assert_eq!(pairings, total_segments);
        assert_eq!(
            row.boundary_incidence_histogram()
                .get(&BoundaryIncidenceClass::Undecidable),
            Some(&1),
            "a triangle face has no exact restricted patch, so its boundary end falls back"
        );
        assert_eq!(
            row.boundary_incidence_histogram()
                .get(&BoundaryIncidenceClass::Interior),
            Some(&1),
            "the interior end keeps its footprint class"
        );
        assert_eq!(
            row.pairing_agreements()
                .get(&PairingAgreement::NotApplicable),
            Some(&1)
        );
        assert!(row
            .field_evidence()
            .iter()
            .any(|(field, _)| { *field == "boundary_incidence_histogram" }));
        assert!(row
            .field_evidence()
            .iter()
            .any(|(field, _)| *field == "pairing_agreements"));
        Ok(())
    }
}
