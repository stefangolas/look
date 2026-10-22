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
//!   the touched edges are recorded. (The PS-1 restricted-root 1D refinement to
//!   an exact edge plus isolated root is not carried yet.)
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

use super::nary::{CertifiedTraceChain, Contacts, LeafSolid, PairOutcome, TraceLink};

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

/// One landed trace contribution touching a crossed face.
///
/// A certified segment is one maximal chain of accepted parameter boxes from a
/// certified broadphase pair. An unresolved contribution is one `Unresolved`
/// pair; it carries no landed enclosure, so its endpoints stay undecidable with
/// that reason recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SegmentCensus {
    pair_index: usize,
    certified: bool,
    endpoints: [EndpointClass; 2],
    endpoint_edges: [Vec<(u8, i8)>; 2],
    endpoint_reasons: [Option<&'static str>; 2],
    endpoint_evidence: EvidenceClass,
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

    /// The number of accepted parameter boxes in this maximal chain.
    pub const fn box_count(&self) -> usize {
        self.box_count
    }
}

/// The census of one trace-crossed face.
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TraceCensus {
    faces: Vec<FaceTraceCensus>,
    segment_count_histogram: BTreeMap<usize, usize>,
    certified_segment_count_histogram: BTreeMap<usize, usize>,
    pair_count_histogram: BTreeMap<usize, usize>,
    certified_pair_count_histogram: BTreeMap<usize, usize>,
    endpoint_class_histogram: BTreeMap<EndpointClass, usize>,
    endpoint_reason_histogram: BTreeMap<&'static str, usize>,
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
                        segments.push(SegmentCensus {
                            pair_index,
                            certified: true,
                            endpoints,
                            endpoint_edges: edges,
                            endpoint_reasons: reasons,
                            endpoint_evidence,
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
) -> (
    [EndpointClass; 2],
    [Vec<(u8, i8)>; 2],
    [Option<&'static str>; 2],
    EvidenceClass,
) {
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

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod tests {
    use super::*;
    use crate::boolean::nary::{
        BoundaryIncidence, CarrierClass, ExcludedLeaf, ExhaustivenessTier, FacePairContact,
        FaceRef, IntersectionCover, LeafBoundary, LeafSolid, PairOutcome, RegularChart,
        TraceFailure, UniquenessWitness,
    };

    /// A closed tetrahedron (the smallest audited leaf), used only as the
    /// authored-domain authority.
    fn tetra() -> LeafSolid {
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
            LeafBoundary::from_parts(vertices, faces).expect("the tetrahedron is closed");
        LeafSolid::from_boundary(7, boundary)
    }

    fn witness() -> UniquenessWitness {
        UniquenessWitness::certified([0.0, 0.0, 0.0], [1.0; 3], 0.0)
            .expect("a finite witness is certified")
    }

    fn chart(incidences: usize) -> RegularChart {
        let rows = (0..incidences)
            .filter_map(|index| {
                BoundaryIncidence::at((index % 3) as u8, if index % 2 == 0 { -1 } else { 1 })
            })
            .collect();
        RegularChart::from_parts(0, (0.5, 1.5), witness(), rows).expect("the chart admits")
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
    fn one_certified_arc_with_two_boundary_incidences_is_a_simple_arc_candidate() {
        let leaves = vec![tetra()];
        let contacts = contacts(
            vec![pair(1, PairOutcome::Certified(certified(vec![chart(2)])))],
            0,
        );
        let row = census(&leaves, &contacts);
        assert_eq!(row.crossed_face_count(), 1);
        let Some(face) = row.faces().first() else {
            panic!("the crossed face is recorded");
        };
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
    }

    #[test]
    fn a_chart_without_boundary_incidences_keeps_its_endpoints_undecidable() {
        let leaves = vec![tetra()];
        let contacts = contacts(
            vec![pair(1, PairOutcome::Certified(certified(vec![chart(0)])))],
            0,
        );
        let row = census(&leaves, &contacts);
        let Some(face) = row.faces().first() else {
            panic!("the crossed face is recorded");
        };
        assert_eq!(face.n_seg_certified(), 1);
        assert!(!face.simple_arc_candidate());
        assert_eq!(face.simple_arc_evidence(), EvidenceClass::Undecidable);
        assert_eq!(
            row.endpoint_class_histogram()
                .get(&EndpointClass::Undecidable),
            Some(&2)
        );
        assert_eq!(row.simple_arc_candidates(), 0);
    }

    #[test]
    fn a_retained_chain_is_one_segment_with_classified_end_footprints() {
        let leaves = vec![tetra()];
        let chain = chain_with_boxes(
            vec![chart(0), chart(0)],
            vec![
                [[0.0, 0.005], [0.2, 0.4], [0.1, 0.2], [0.1, 0.2]],
                [[0.004, 0.01], [0.2, 0.4], [0.1, 0.2], [0.1, 0.2]],
            ],
        );
        assert_eq!(chain.maximal_chains().len(), 1);
        let contacts = contacts(vec![pair(1, PairOutcome::Certified(chain))], 0);
        let row = census(&leaves, &contacts);
        let Some(face) = row.faces().first() else {
            panic!("the crossed face is recorded");
        };
        assert_eq!(
            face.n_seg_certified(),
            1,
            "the two adjacent boxes are one maximal chain"
        );
        let Some(segment) = face.segments().first() else {
            panic!("the chain is recorded");
        };
        assert_eq!(
            segment.endpoints(),
            &[EndpointClass::BoundaryAdjacent, EndpointClass::Interior]
        );
        assert_eq!(segment.box_count(), 2);
        assert_eq!(segment.endpoint_edges()[0], vec![(0, -1)]);
        assert!(segment.endpoint_edges()[1].is_empty());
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
    }

    #[test]
    fn certified_and_unresolved_contributions_are_counted_distinctly_per_pair() {
        let leaves = vec![tetra()];
        let contacts = contacts(
            vec![
                pair(
                    1,
                    PairOutcome::Certified(certified(vec![chart(2), chart(2)])),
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
        let Some(face) = row.faces().first() else {
            panic!("the crossed face is recorded");
        };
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
    }

    #[test]
    fn the_census_is_deterministic_and_ignores_non_trace_exclusions() {
        let leaves = vec![tetra()];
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
        let pairs = vec![pair(1, PairOutcome::Certified(certified(vec![chart(2)])))];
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
    }
}
