//! CT-404-ARRANGEMENT — the certified planar arrangement of the projected
//! contact traces over one chart's projection rectangle.
//!
//! Build-spec Wave 4, arrangement tranche. Normative theory
//! `docs/CONTACT_ATLAS_SPEC.md` (Theorem 16, the R1–R4 seed-classification
//! predicates); the theory gap is `docs/THEORY_GAPS_ADMISSION_CONTACT.md`. The
//! module builds ONE arrangement per chart-projection-rectangle from the
//! projected traces, NOT a global arrangement over the whole parameter domain —
//! seam composition is CT-500 (pre-made judgement 1).
//!
//! WAVE-MODE FLATTENED (owner directive 2026-09-15): the fixtures own their
//! synthetic trace structures, mirroring the frozen CT-000 contracts, rather
//! than consuming CT-402c's landed coverage output. Production substitution and
//! seam composition land at CT-500.
//!
//! # What is built
//!
//! Each [`ProjectedTrace`] is a polyline in the projection plane with a
//! certified tube of half-width `half_width`: the true projected contact curve
//! is certified to lie inside that tube. Its per-segment parameter spans are the
//! frozen [`TraceSpanResidual`] objects.
//!
//! * **Vertices** are the trace corners and the certified pairwise crossings.
//!   A crossing is certified by the CT-400 rank margin at the crossing
//!   parameters (pre-made judgement 2): the two projected tangents are formed
//!   into the `2 x 2` contact Jacobian `[n_a; n_b]` and
//!   [`crate::atlas::margin::ContactJacobian::certify`] must return
//!   `RankMargin::Transversal`. A tangency (rank deficient) refuses
//!   [`ArrangementRefusal::TangentCrossing`]. A point where three or more trace
//!   passes meet — a pencil or a self-crossing — is a junction and refuses
//!   [`ArrangementRefusal::Junction`]; the packet calls this the
//!   `TangentCrossing` / junction class.
//! * **Edges** are the maximal trace pieces between vertices (the tube
//!   segments).
//! * **Faces** are the arrangement cells, recovered by a half-edge traversal
//!   with the face on the left; each bounded face is a counter-clockwise outer
//!   cycle plus clockwise hole cycles, and the single unbounded face closes the
//!   count.
//!
//! # Seed classification (Theorem 16, R1–R4)
//!
//! A face is classified by a single certified interior seed point found by
//! deterministic subdivision of the face's bounding box (finite by the cover's
//! finiteness). Every decision is an outward-rounded interval decision:
//!
//! * **R1 on-face** — the seed is certified to lie on a projected trace (inside
//!   its tube), so it is not an interior point.
//! * **R2 on-edge** — the seed is certified to lie on an arrangement edge.
//! * **R3 near-vertex** — the seed is certified inside a vertex neighborhood.
//! * **R4 interior** — the seed is certified strictly away from every trace,
//!   edge, and vertex; only then is the inside/outside classification taken.
//!
//! A seed that is ambiguous (an interval decision straddles its threshold) is
//! discarded and another candidate is tried. A face whose seeds all refuse
//! refuses [`ArrangementRefusal::SeedUnclassified`] — never a default
//! classification (pre-made judgement 3). The class records, for each closed
//! trace, whether the seed is inside that trace's loop (even-odd ray casting,
//! certified with intervals).
//!
//! # Structural self-check
//!
//! Euler's formula `V - E + F = 1 + components` is recorded in [`EulerCheck`]
//! (pre-made judgement 4). The arrangement is a leaf: it is additive and inert,
//! changes no solver behavior, and the certified boolean funnel is untouched.
//! The CT-000 spine does not declare this Wave-4 leaf, and the packet's
//! `write_allow` covers only this module and its suite, so no module-
//! registration edit is made (the CT-202 / CT-400 precedent); the suite
//! compiles this file directly with `#[path]`.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::atlas::contract::{TraceSpanResidual, next_down, next_up};
use crate::atlas::margin::ContactJacobian;
use crate::atlas::refusal::AtlasRefusal;

/// A point in the chart's projection plane.
pub type Point2 = [f64; 2];

/// The deterministic subdivision budget for one face's seed search.
const SEED_SEARCH_BUDGET: usize = 4096;

/// The smallest search rectangle side worth subdividing.
const SEED_MIN_WIDTH: f64 = 1.0e-12;

/// The tolerance below which two projected points name the same vertex.
const POINT_TOL: f64 = 1.0e-9;

// ---------------------------------------------------------------------------
// Refusals.
// ---------------------------------------------------------------------------

/// Why an arrangement could not be certified.
///
/// `TangentCrossing` and `Junction` are the packet's "junction class": a
/// crossing whose rank margin is not certified, or a point where more than two
/// trace passes meet. `SeedUnclassified` is a face with no certified interior
/// seed. `ArrangementUncertified` is malformed input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArrangementRefusal {
    /// A trace crossing is tangent (rank deficient): its CT-400 margin is not
    /// certified.
    TangentCrossing,
    /// A point carries three or more trace passes, or a self-crossing: not a
    /// simple arrangement vertex.
    Junction,
    /// A face has no certified interior seed.
    SeedUnclassified,
    /// The projection or a trace is malformed (non-finite, degenerate, or
    /// outside its own chart).
    ArrangementUncertified,
}

impl ArrangementRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            ArrangementRefusal::TangentCrossing => "tangent_crossing",
            ArrangementRefusal::Junction => "junction",
            ArrangementRefusal::SeedUnclassified => "seed_unclassified",
            ArrangementRefusal::ArrangementUncertified => "arrangement_uncertified",
        }
    }

    /// Whether this refusal is the packet's junction class (a tangent crossing
    /// or a multi-way junction).
    pub fn is_junction_class(self) -> bool {
        matches!(
            self,
            ArrangementRefusal::TangentCrossing | ArrangementRefusal::Junction
        )
    }

    /// The frozen atlas refusal this cause maps to.
    pub fn atlas_refusal(self) -> AtlasRefusal {
        match self {
            ArrangementRefusal::TangentCrossing | ArrangementRefusal::Junction => {
                AtlasRefusal::TraceAdjacencyUncertified
            }
            ArrangementRefusal::SeedUnclassified | ArrangementRefusal::ArrangementUncertified => {
                AtlasRefusal::ArrangementUncertified
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Input model.
// ---------------------------------------------------------------------------

/// A projected contact trace: a polyline with a certified tube.
///
/// The true projected curve is certified to lie within `half_width` of the
/// polyline. `closed` marks a trace whose last vertex joins the first, so the
/// trace bounds a loop the seed classification can test. `spans` carries the
/// frozen [`TraceSpanResidual`] parameter span of each segment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectedTrace {
    /// The trace's canonical identity.
    pub id: u64,
    /// The projected polyline vertices, in parameter order.
    pub vertices: Vec<Point2>,
    /// Whether the last vertex joins the first (a closed loop).
    pub closed: bool,
    /// The certified tube half-width.
    pub half_width: f64,
    /// The frozen per-segment parameter spans.
    pub spans: Vec<TraceSpanResidual>,
}

impl ProjectedTrace {
    /// Builds a projected trace, deriving the per-segment parameter spans from
    /// the cumulative chord length.
    pub fn new(id: u64, vertices: Vec<Point2>, closed: bool, half_width: f64) -> Self {
        let count = segment_count(vertices.len(), closed);
        let mut spans = Vec::with_capacity(count);
        let mut accumulated = 0.0;
        for index in 0..count {
            let a = vertices[index];
            let b = vertices[(index + 1) % vertices.len()];
            let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            let next = accumulated + length;
            let canonical_id = id
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(index as u64);
            spans.push(TraceSpanResidual::new(accumulated, next, canonical_id, id));
            accumulated = next;
        }
        ProjectedTrace {
            id,
            vertices,
            closed,
            half_width,
            spans,
        }
    }
}

/// The number of polyline segments for `vertex_count` vertices.
fn segment_count(vertex_count: usize, closed: bool) -> usize {
    if vertex_count < 2 {
        return 0;
    }
    if closed {
        vertex_count
    } else {
        vertex_count - 1
    }
}

/// One chart's projection rectangle and its projected traces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartProjection {
    /// The rectangle's lower corner.
    pub lo: Point2,
    /// The rectangle's upper corner.
    pub hi: Point2,
    /// The projected traces.
    pub traces: Vec<ProjectedTrace>,
}

// ---------------------------------------------------------------------------
// Output model.
// ---------------------------------------------------------------------------

/// The classification of a certified interior seed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedClass {
    /// The seed is outside every closed trace loop.
    Outside,
    /// The seed is inside exactly this ascending set of closed trace loops.
    Inside {
        /// The ascending trace identities whose loops contain the seed.
        traces: Vec<u64>,
    },
}

impl SeedClass {
    /// A stable label for reports and histograms.
    pub fn label(&self) -> String {
        match self {
            SeedClass::Outside => "outside".to_string(),
            SeedClass::Inside { traces } => {
                let joined: Vec<String> = traces.iter().map(u64::to_string).collect();
                format!("inside:[{}]", joined.join(","))
            }
        }
    }
}

/// An arrangement vertex: a certified projected point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrVertex {
    /// The projected point.
    pub point: Point2,
}

/// An arrangement edge: a maximal trace piece between two vertices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrEdge {
    /// The tail vertex index.
    pub from: usize,
    /// The head vertex index.
    pub to: usize,
    /// The owning trace identity.
    pub trace: u64,
    /// The owning segment index within the trace.
    pub segment: usize,
}

/// An arrangement face (a cell).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrFace {
    /// The counter-clockwise outer boundary cycle (vertex indices); empty for
    /// the unbounded face.
    pub outer: Vec<usize>,
    /// The clockwise hole cycles (vertex indices); for the unbounded face these
    /// are its boundary cycles.
    pub holes: Vec<Vec<usize>>,
    /// The certified interior seed.
    pub seed: Point2,
    /// The certified seed classification.
    pub class: SeedClass,
    /// Whether this is the single unbounded face.
    pub unbounded: bool,
}

/// The recorded Euler structural self-check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EulerCheck {
    /// The vertex count `V`.
    pub vertices: usize,
    /// The edge count `E`.
    pub edges: usize,
    /// The face count `F` (including the unbounded face).
    pub faces: usize,
    /// The connected-component count `c` of the arrangement graph.
    pub components: usize,
    /// Whether `V - E + F == 1 + c`.
    pub satisfied: bool,
}

/// The certified planar arrangement over one projection rectangle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    /// The arrangement vertices.
    pub vertices: Vec<ArrVertex>,
    /// The arrangement edges.
    pub edges: Vec<ArrEdge>,
    /// The arrangement faces (bounded faces then the unbounded face).
    pub faces: Vec<ArrFace>,
    /// The Euler structural self-check.
    pub euler: EulerCheck,
}

impl Arrangement {
    /// The seed-class histogram, ordered by class.
    pub fn seed_histogram(&self) -> Vec<(SeedClass, usize)> {
        let mut histogram: Vec<(SeedClass, usize)> = Vec::new();
        for face in &self.faces {
            match histogram.iter_mut().find(|(class, _)| *class == face.class) {
                Some((_, count)) => *count += 1,
                None => histogram.push((face.class.clone(), 1)),
            }
        }
        histogram.sort_by(|left, right| left.0.cmp(&right.0));
        histogram
    }

    /// The per-face `(vertices, edges, faces, components, satisfied)` table.
    pub fn euler_table(&self) -> (usize, usize, usize, usize, bool) {
        (
            self.euler.vertices,
            self.euler.edges,
            self.euler.faces,
            self.euler.components,
            self.euler.satisfied,
        )
    }

    /// A deterministic content fingerprint of the whole arrangement.
    pub fn fingerprint(&self) -> u64 {
        let mut bytes = Vec::new();
        for vertex in &self.vertices {
            push_point(&mut bytes, vertex.point);
        }
        for edge in &self.edges {
            push_u64(&mut bytes, edge.from as u64);
            push_u64(&mut bytes, edge.to as u64);
            push_u64(&mut bytes, edge.trace);
            push_u64(&mut bytes, edge.segment as u64);
        }
        for face in &self.faces {
            for &index in &face.outer {
                push_u64(&mut bytes, index as u64);
            }
            push_u64(&mut bytes, u64::MAX);
            for hole in &face.holes {
                for &index in hole {
                    push_u64(&mut bytes, index as u64);
                }
                push_u64(&mut bytes, u64::MAX);
            }
            push_point(&mut bytes, face.seed);
            match &face.class {
                SeedClass::Outside => push_u64(&mut bytes, 0),
                SeedClass::Inside { traces } => {
                    push_u64(&mut bytes, 1);
                    for trace in traces {
                        push_u64(&mut bytes, *trace);
                    }
                }
            }
            push_u64(&mut bytes, u64::from(face.unbounded));
        }
        push_u64(&mut bytes, self.euler.vertices as u64);
        push_u64(&mut bytes, self.euler.edges as u64);
        push_u64(&mut bytes, self.euler.faces as u64);
        push_u64(&mut bytes, self.euler.components as u64);
        fnv1a64(&bytes)
    }
}

fn push_point(bytes: &mut Vec<u8>, point: Point2) {
    push_u64(bytes, point[0].to_bits());
    push_u64(bytes, point[1].to_bits());
}

fn push_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

// ---------------------------------------------------------------------------
// Internal segment model.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct Segment {
    trace: u64,
    trace_index: usize,
    seg_index: usize,
    seg_count: usize,
    closed: bool,
    a: Point2,
    b: Point2,
    half_width: f64,
}

/// One certified crossing point and the segments passing through it.
#[derive(Debug, Clone)]
struct CrossingGroup {
    point: Point2,
    segments: Vec<usize>,
}

/// The outcome of a segment-segment intersection.
enum Hit {
    None,
    Point(Point2),
    Overlap,
}

// ---------------------------------------------------------------------------
// Public entry point.
// ---------------------------------------------------------------------------

/// Builds the certified planar arrangement over one chart projection rectangle.
pub fn build(projection: &ChartProjection) -> Result<Arrangement, ArrangementRefusal> {
    validate(projection)?;
    let segments = collect_segments(projection);
    if segments.is_empty() {
        return Err(ArrangementRefusal::ArrangementUncertified);
    }
    let crossings = detect_crossings(&segments)?;

    // Canonical vertex set: segment endpoints plus crossing points.
    let mut candidates: Vec<Point2> = Vec::new();
    for segment in &segments {
        candidates.push(segment.a);
        candidates.push(segment.b);
    }
    for crossing in &crossings {
        candidates.push(crossing.point);
    }
    let points = canonical_points(&mut candidates, POINT_TOL);
    let vertices: Vec<ArrVertex> = points.iter().map(|&point| ArrVertex { point }).collect();

    // Split every segment at its crossing points into edges.
    let edges = build_edges(&segments, &crossings, &points);

    // Half-edge face traversal.
    let face_cycles = traverse_faces(&edges, &points);
    let faces = build_faces(&face_cycles, &points, projection, &segments)?;

    // Connected components of the arrangement graph.
    let components = count_components(points.len(), &edges);

    let vertex_count = vertices.len();
    let edge_count = edges.len();
    let face_count = faces.len();
    let satisfied = vertex_count + face_count == 1 + components + edge_count;
    Ok(Arrangement {
        vertices,
        edges,
        faces,
        euler: EulerCheck {
            vertices: vertex_count,
            edges: edge_count,
            faces: face_count,
            components,
            satisfied,
        },
    })
}

// ---------------------------------------------------------------------------
// LP-ADM-2B — independent certified SSI over the candidate pairs.
//
// `certify_pair` runs the certified CT-404 crossing/transversality machinery
// over ONE candidate pair of projected traces and records the verdict and the
// certified fragment. `run_candidate_ssi` runs it independently over an
// ordered candidate set; each pair's verdict is a pure function of that pair,
// so the output order is the candidate order regardless of any scheduling
// (addendum section 12 P1 independence).
// ---------------------------------------------------------------------------

/// The certified verdict of one candidate pair's SSI (LP-ADM-2B judgement 2):
/// a certified exclusion, a certified transversal fragment, or the typed
/// refusal naming the unsupported degenerate regime. No pair is dropped.
#[derive(Debug, Clone, PartialEq)]
pub enum PairSsiVerdict {
    /// The pair is certified disjoint: no certified crossing exists.
    Disjoint,
    /// The pair meets transversally; the certified fragment is attached.
    TransversalIntersection {
        /// The certified intersection fragment.
        fragment: PairFragment,
    },
    /// The pair is an unsupported degenerate regime (a tangency, a junction, a
    /// face without a certified interior seed, or malformed input).
    Refused(ArrangementRefusal),
}

/// The certified intersection fragment of one transversal candidate pair: the
/// certified crossing points and the pair's trace edges split at them. This is
/// the raw material LP-ADM-2C's stitcher consumes.
#[derive(Debug, Clone, PartialEq)]
pub struct PairFragment {
    /// The certified crossing points, in canonical order.
    pub crossings: Vec<Point2>,
    /// The pair's arrangement edges (both traces split at the crossings).
    pub edges: Vec<ArrEdge>,
    /// The canonical vertex points the edges index.
    pub vertices: Vec<Point2>,
    /// A deterministic content fingerprint of the fragment.
    pub fingerprint: u64,
}

impl PairFragment {
    /// The number of certified crossings.
    pub fn crossing_count(&self) -> usize {
        self.crossings.len()
    }

    /// Builds the fragment of a certified crossing set over the built
    /// arrangement: the crossings, the arrangement edges, and the canonical
    /// vertex points, with a deterministic content fingerprint.
    fn from_arrangement(crossings: &[CrossingGroup], arrangement: &Arrangement) -> PairFragment {
        let mut bytes = Vec::new();
        for crossing in crossings {
            push_point(&mut bytes, crossing.point);
        }
        for edge in &arrangement.edges {
            push_u64(&mut bytes, edge.from as u64);
            push_u64(&mut bytes, edge.to as u64);
            push_u64(&mut bytes, edge.trace);
            push_u64(&mut bytes, edge.segment as u64);
        }
        PairFragment {
            crossings: crossings.iter().map(|crossing| crossing.point).collect(),
            edges: arrangement.edges.clone(),
            vertices: arrangement
                .vertices
                .iter()
                .map(|vertex| vertex.point)
                .collect(),
            fingerprint: fnv1a64(&bytes),
        }
    }
}

/// One candidate pair's SSI record: the input order index (the stable id), the
/// certified verdict, and the per-pair wall time in microseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct CandidateSsiRecord {
    /// The candidate's position in the input order (the stable id).
    pub index: usize,
    /// The certified verdict.
    pub verdict: PairSsiVerdict,
    /// The per-pair wall time in microseconds.
    pub micros: u64,
}

/// Runs the certified SSI independently over each candidate pair, preserving
/// the candidate order. The output ordering is deterministic; the per-pair
/// wall times are measurement only and never enter a verdict.
pub fn run_candidate_ssi(pairs: &[(ProjectedTrace, ProjectedTrace)]) -> Vec<CandidateSsiRecord> {
    pairs
        .iter()
        .enumerate()
        .map(|(index, (left, right))| {
            let start = std::time::Instant::now();
            let verdict = certify_pair(left, right);
            let micros = start.elapsed().as_micros() as u64;
            CandidateSsiRecord {
                index,
                verdict,
                micros,
            }
        })
        .collect()
}

/// The certified SSI of one candidate pair of projected traces (LP-ADM-2B).
/// The certified crossing detection runs first: an empty crossing set is the
/// certified `Disjoint` exclusion. A non-empty set is re-certified through the
/// full arrangement, and the resulting edges are the certified fragment; a
/// crossing set the arrangement cannot certify is a typed refusal.
pub fn certify_pair(left: &ProjectedTrace, right: &ProjectedTrace) -> PairSsiVerdict {
    let projection = pair_projection(left, right);
    if validate(&projection).is_err() {
        return PairSsiVerdict::Refused(ArrangementRefusal::ArrangementUncertified);
    }
    let segments = collect_segments(&projection);
    if segments.is_empty() {
        return PairSsiVerdict::Refused(ArrangementRefusal::ArrangementUncertified);
    }
    let crossings = match detect_crossings(&segments) {
        Ok(crossings) => crossings,
        Err(refusal) => return PairSsiVerdict::Refused(refusal),
    };
    if crossings.is_empty() {
        return PairSsiVerdict::Disjoint;
    }
    match build(&projection) {
        Ok(arrangement) => PairSsiVerdict::TransversalIntersection {
            fragment: PairFragment::from_arrangement(&crossings, &arrangement),
        },
        Err(refusal) => PairSsiVerdict::Refused(refusal),
    }
}

/// The projection rectangle of a trace pair: the hull of both traces' vertices.
fn pair_projection(left: &ProjectedTrace, right: &ProjectedTrace) -> ChartProjection {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for trace in [left, right] {
        for point in &trace.vertices {
            for axis in 0..2 {
                lo[axis] = lo[axis].min(point[axis]);
                hi[axis] = hi[axis].max(point[axis]);
            }
        }
    }
    ChartProjection {
        lo,
        hi,
        traces: vec![left.clone(), right.clone()],
    }
}

// ---------------------------------------------------------------------------
// LP-ADM-2C — certified intersection-segment joins (`G_Gamma`).
//
// Stage C of the LP-ADM-2 topology-first chain (addendum section 6): stitch the
// per-pair SSI fragments of stage B (LP-ADM-2B) into certified intersection-
// curve components. The input is 2B's real candidate-fragment stream: each
// [`StitchFragment`] wraps a 2B [`PairFragment`] — the certified crossings and
// split trace edges `certify_pair` / `run_candidate_ssi` produce — plus the
// certified incidence evidence at its two endpoint ports.
//
// A join is admitted only on certified evidence (pre-made judgement 1):
// construction provenance (a shared certified patch seam) or a certified
// parametric identity (a shared curve with overlapping parameter intervals),
// AND interval endpoint evidence (the two ports' certified position enclosures
// overlap). Two ports whose enclosures overlap but which carry no shared
// certified evidence are a proximity-only join candidate: the stitcher refuses
// typed rather than guess. A port already joined refuses as a junction.
//
// `G_Gamma`'s vertices are the certified endpoints, patch-seam crossings, and
// closed-loop stitching points; its edges are the certified intersection-curve
// segments (the 2B fragment edges). This stage produces only the stitched graph
// and its census (segment, component, closed-loop counts) — no cut graph,
// regions, or flux (pre-made judgement 3). Determinism (judgement 4): the joins
// are emitted in canonical port order, components are numbered by their smallest
// fragment index, and the graph has a deterministic content fingerprint
// independent of scheduling.
// ---------------------------------------------------------------------------

/// A certified endpoint enclosure in the chart's projection plane: one
/// outward-rounded interval per axis. The true endpoint is certified to lie
/// inside the box.
pub type Enclosure = [[f64; 2]; 2];

/// A certified parametric identity: a shared curve identity and the endpoint's
/// certified parameter interval on it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ParametricIncidence {
    /// The certified shared curve identity.
    pub curve: u64,
    /// The endpoint's certified parameter interval on that curve.
    pub parameter: [f64; 2],
}

/// One end of a 2B fragment: its certified position enclosure and its certified
/// incidence evidence.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FragmentEndpoint {
    /// The certified position enclosure of the endpoint.
    pub enclosure: Enclosure,
    /// The certified patch-seam identity the endpoint lies on, when known
    /// (construction provenance).
    pub seam: Option<u64>,
    /// The certified parametric identity the endpoint carries, when known.
    pub parametric: Option<ParametricIncidence>,
}

impl FragmentEndpoint {
    /// An endpoint with only a certified position enclosure (no incidence
    /// evidence): a proximity-only candidate when it meets another endpoint.
    pub fn bare(enclosure: Enclosure) -> Self {
        FragmentEndpoint {
            enclosure,
            seam: None,
            parametric: None,
        }
    }

    /// An endpoint certified to lie on patch seam `seam`.
    pub fn on_seam(enclosure: Enclosure, seam: u64) -> Self {
        FragmentEndpoint {
            enclosure,
            seam: Some(seam),
            parametric: None,
        }
    }

    /// An endpoint with a certified parametric identity `curve` on the
    /// parameter interval `parameter`.
    pub fn on_curve(enclosure: Enclosure, curve: u64, parameter: [f64; 2]) -> Self {
        FragmentEndpoint {
            enclosure,
            seam: None,
            parametric: Some(ParametricIncidence { curve, parameter }),
        }
    }
}

/// One certified stage-B fragment plus the certified incidence evidence at its
/// two endpoint ports. The geometry is 2B's [`PairFragment`], consumed
/// unchanged; the endpoint evidence is the certified construction provenance
/// (seam) or parametric identity the caller supplies.
#[derive(Debug, Clone, PartialEq)]
pub struct StitchFragment {
    /// The 2B certified fragment (crossings, split trace edges, vertices).
    pub fragment: PairFragment,
    /// The certified evidence at the start port.
    pub start: FragmentEndpoint,
    /// The certified evidence at the end port.
    pub end: FragmentEndpoint,
}

impl StitchFragment {
    /// Consumes one 2B [`CandidateSsiRecord`]: the certified fragment of a
    /// `TransversalIntersection` record plus the caller's certified endpoint
    /// evidence. A `Disjoint` or `Refused` record carries no fragment and yields
    /// `None`.
    pub fn from_record(
        record: &CandidateSsiRecord,
        start: FragmentEndpoint,
        end: FragmentEndpoint,
    ) -> Option<Self> {
        match &record.verdict {
            PairSsiVerdict::TransversalIntersection { fragment } => Some(StitchFragment {
                fragment: fragment.clone(),
                start,
                end,
            }),
            PairSsiVerdict::Disjoint | PairSsiVerdict::Refused(_) => None,
        }
    }
}

/// Why the certified stitcher refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StitchRefusal {
    /// A fragment is malformed: no certified edges, an edge endpoint outside the
    /// vertex list, a non-finite coordinate, or an inverted or non-finite
    /// enclosure or parameter interval.
    MalformedFragment,
    /// Two certified-coincident endpoints carry no shared certified parametric
    /// or seam-incidence evidence: a proximity-only join candidate. The
    /// stitcher refuses rather than guess.
    ProximityOnlyJoin,
    /// Three or more certified-incident endpoints meet at one point: a junction,
    /// unsupported by the admitted transversal regime.
    Junction,
}

impl StitchRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            StitchRefusal::MalformedFragment => "malformed_fragment",
            StitchRefusal::ProximityOnlyJoin => "proximity_only_join",
            StitchRefusal::Junction => "junction",
        }
    }
}

/// One certified join between two fragment endpoint ports.
///
/// Fragment `i` owns port `2 * i` (its start) and port `2 * i + 1` (its end).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Join {
    /// The lower port index.
    pub a: usize,
    /// The higher port index.
    pub b: usize,
}

/// One stitched intersection-curve component of `G_Gamma`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StitchedComponent {
    /// The stable component id: the canonical position, ordered by the
    /// component's smallest fragment index.
    pub id: usize,
    /// The member fragment indices, ascending.
    pub fragments: Vec<usize>,
    /// Whether the component is a closed loop (no free endpoint).
    pub closed: bool,
}

/// The stitched intersection graph `G_Gamma`.
#[derive(Debug, Clone, PartialEq)]
pub struct IntersectionGraph {
    /// The input fragments, in canonical input order.
    pub fragments: Vec<StitchFragment>,
    /// The certified joins, in canonical port order.
    pub joins: Vec<Join>,
    /// The stitched components, ordered by smallest fragment index.
    pub components: Vec<StitchedComponent>,
}

impl IntersectionGraph {
    /// The certified intersection-segment count: the 2B fragment edges.
    pub fn segment_count(&self) -> usize {
        self.fragments
            .iter()
            .map(|fragment| fragment.fragment.edges.len())
            .sum()
    }

    /// The stitched component count.
    pub fn component_count(&self) -> usize {
        self.components.len()
    }

    /// The closed-loop component count.
    pub fn closed_loop_count(&self) -> usize {
        self.components
            .iter()
            .filter(|component| component.closed)
            .count()
    }

    /// The addendum section-18 second-block census.
    pub fn census(&self) -> StitchCensus {
        StitchCensus {
            fragments: self.fragments.len(),
            segments: self.segment_count(),
            joins: self.joins.len(),
            components: self.component_count(),
            closed_loops: self.closed_loop_count(),
            fingerprint: self.fingerprint(),
        }
    }

    /// A deterministic content fingerprint of the stitched graph.
    pub fn fingerprint(&self) -> u64 {
        let mut bytes = Vec::new();
        for fragment in &self.fragments {
            for point in &fragment.fragment.crossings {
                push_point(&mut bytes, *point);
            }
            push_u64(&mut bytes, u64::MAX);
            for point in &fragment.fragment.vertices {
                push_point(&mut bytes, *point);
            }
            push_u64(&mut bytes, u64::MAX);
            for edge in &fragment.fragment.edges {
                push_u64(&mut bytes, edge.from as u64);
                push_u64(&mut bytes, edge.to as u64);
                push_u64(&mut bytes, edge.trace);
                push_u64(&mut bytes, edge.segment as u64);
            }
            push_endpoint(&mut bytes, &fragment.start);
            push_endpoint(&mut bytes, &fragment.end);
        }
        for join in &self.joins {
            push_u64(&mut bytes, join.a as u64);
            push_u64(&mut bytes, join.b as u64);
        }
        for component in &self.components {
            push_u64(&mut bytes, component.id as u64);
            for &fragment in &component.fragments {
                push_u64(&mut bytes, fragment as u64);
            }
            push_u64(&mut bytes, u64::from(component.closed));
        }
        fnv1a64(&bytes)
    }
}

/// The addendum section-18 second-block census of the stitched graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StitchCensus {
    /// The fragment count.
    pub fragments: usize,
    /// The certified intersection-segment count (2B fragment edges).
    pub segments: usize,
    /// The certified join count.
    pub joins: usize,
    /// The stitched component count.
    pub components: usize,
    /// The closed-loop component count.
    pub closed_loops: usize,
    /// The deterministic content fingerprint of the graph.
    pub fingerprint: u64,
}

/// Stitches certified stage-B fragments into the intersection graph `G_Gamma`.
///
/// Deterministic: the joins are found by a first-axis sweep and emitted in
/// canonical port order, the components are numbered by their smallest fragment
/// index, and the output depends only on the input fragments (never on
/// scheduling). A proximity-only join candidate refuses typed; a multi-way
/// meeting refuses as a junction.
pub fn stitch(fragments: &[StitchFragment]) -> Result<IntersectionGraph, StitchRefusal> {
    validate_stitch_fragments(fragments)?;

    let port_count = fragments.len() * 2;
    let mut enclosures: Vec<Enclosure> = Vec::with_capacity(port_count);
    let mut seams: Vec<Option<u64>> = Vec::with_capacity(port_count);
    let mut curves: Vec<Option<ParametricIncidence>> = Vec::with_capacity(port_count);
    for fragment in fragments {
        enclosures.push(fragment.start.enclosure);
        seams.push(fragment.start.seam);
        curves.push(fragment.start.parametric);
        enclosures.push(fragment.end.enclosure);
        seams.push(fragment.end.seam);
        curves.push(fragment.end.parametric);
    }

    // Deterministic sweep on the first axis: two enclosures can only overlap if
    // their x-intervals overlap, so each port is compared only against the
    // active set (ports whose x-enclosure has not yet passed). This is
    // output-sensitive for sparse certified endpoints; the worst case stays
    // quadratic. The pair is always formed with the lower port index first, and
    // the join list is sorted canonically, so the output is independent of the
    // sweep order.
    let mut order: Vec<usize> = (0..port_count).collect();
    order.sort_by(|&left, &right| {
        enclosures[left][0][0]
            .partial_cmp(&enclosures[right][0][0])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(left.cmp(&right))
    });
    let mut joined: Vec<Option<usize>> = vec![None; port_count];
    let mut joins: Vec<Join> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    for &current in &order {
        let current_lo = enclosures[current][0][0];
        active.retain(|&other| enclosures[other][0][1] >= current_lo);
        for &other in &active {
            let (a, b) = if other < current {
                (other, current)
            } else {
                (current, other)
            };
            if !enclosures_overlap(&enclosures[a], &enclosures[b]) {
                continue;
            }
            if !certified_incidence(seams[a], curves[a], seams[b], curves[b]) {
                return Err(StitchRefusal::ProximityOnlyJoin);
            }
            if joined[a].is_some() || joined[b].is_some() {
                return Err(StitchRefusal::Junction);
            }
            joined[a] = Some(b);
            joined[b] = Some(a);
            joins.push(Join { a, b });
        }
        active.push(current);
    }
    joins.sort_unstable();

    // Union the fragments across joins; union-by-min gives each component the
    // smallest fragment index as its root.
    let mut parent: Vec<usize> = (0..fragments.len()).collect();
    for join in &joins {
        uf_union(&mut parent, join.a / 2, join.b / 2);
    }

    // Bucket by root; iterating roots ascending orders the components by their
    // smallest member and yields the stable component ids.
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); fragments.len()];
    for index in 0..fragments.len() {
        let root = uf_find(&mut parent, index);
        buckets[root].push(index);
    }
    let mut components: Vec<StitchedComponent> = Vec::new();
    for bucket in buckets.into_iter().filter(|bucket| !bucket.is_empty()) {
        let closed = bucket
            .iter()
            .all(|&fragment| joined[2 * fragment].is_some() && joined[2 * fragment + 1].is_some());
        components.push(StitchedComponent {
            id: components.len(),
            fragments: bucket,
            closed,
        });
    }

    Ok(IntersectionGraph {
        fragments: fragments.to_vec(),
        joins,
        components,
    })
}

fn validate_stitch_fragments(fragments: &[StitchFragment]) -> Result<(), StitchRefusal> {
    for fragment in fragments {
        let pair = &fragment.fragment;
        if pair.edges.is_empty() {
            return Err(StitchRefusal::MalformedFragment);
        }
        if pair
            .vertices
            .iter()
            .chain(pair.crossings.iter())
            .any(|point| !point[0].is_finite() || !point[1].is_finite())
        {
            return Err(StitchRefusal::MalformedFragment);
        }
        for edge in &pair.edges {
            if edge.from >= pair.vertices.len() || edge.to >= pair.vertices.len() {
                return Err(StitchRefusal::MalformedFragment);
            }
        }
        for endpoint in [&fragment.start, &fragment.end] {
            if !enclosure_finite(&endpoint.enclosure) {
                return Err(StitchRefusal::MalformedFragment);
            }
            if let Some(parametric) = endpoint.parametric {
                if !parametric.parameter[0].is_finite()
                    || !parametric.parameter[1].is_finite()
                    || parametric.parameter[0] > parametric.parameter[1]
                {
                    return Err(StitchRefusal::MalformedFragment);
                }
            }
        }
    }
    Ok(())
}

/// The certified incidence test: a shared patch seam, or a shared curve with
/// overlapping parameter intervals.
fn certified_incidence(
    seam_a: Option<u64>,
    curve_a: Option<ParametricIncidence>,
    seam_b: Option<u64>,
    curve_b: Option<ParametricIncidence>,
) -> bool {
    if let (Some(a), Some(b)) = (seam_a, seam_b) {
        if a == b {
            return true;
        }
    }
    if let (Some(a), Some(b)) = (curve_a, curve_b) {
        if a.curve == b.curve && intervals_overlap(a.parameter, b.parameter) {
            return true;
        }
    }
    false
}

fn enclosures_overlap(a: &Enclosure, b: &Enclosure) -> bool {
    (0..2).all(|axis| a[axis][0] <= b[axis][1] && b[axis][0] <= a[axis][1])
}

fn enclosure_finite(enclosure: &Enclosure) -> bool {
    (0..2).all(|axis| {
        enclosure[axis][0].is_finite()
            && enclosure[axis][1].is_finite()
            && enclosure[axis][0] <= enclosure[axis][1]
    })
}

fn intervals_overlap(a: [f64; 2], b: [f64; 2]) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

fn uf_find(parent: &mut [usize], mut node: usize) -> usize {
    let mut root = node;
    while parent[root] != root {
        root = parent[root];
    }
    while parent[node] != root {
        let next = parent[node];
        parent[node] = root;
        node = next;
    }
    root
}

fn uf_union(parent: &mut [usize], a: usize, b: usize) {
    let root_a = uf_find(parent, a);
    let root_b = uf_find(parent, b);
    if root_a == root_b {
        return;
    }
    if root_a < root_b {
        parent[root_b] = root_a;
    } else {
        parent[root_a] = root_b;
    }
}

fn push_endpoint(bytes: &mut Vec<u8>, endpoint: &FragmentEndpoint) {
    for axis in &endpoint.enclosure {
        push_u64(bytes, axis[0].to_bits());
        push_u64(bytes, axis[1].to_bits());
    }
    push_u64(bytes, endpoint.seam.unwrap_or(u64::MAX));
    match endpoint.parametric {
        Some(parametric) => {
            push_u64(bytes, parametric.curve);
            push_u64(bytes, parametric.parameter[0].to_bits());
            push_u64(bytes, parametric.parameter[1].to_bits());
        }
        None => {
            push_u64(bytes, u64::MAX);
            push_u64(bytes, 0);
            push_u64(bytes, 0);
        }
    }
}

// ---------------------------------------------------------------------------
// LP-ADM-2D — surface cut graph and flood-fill connected regions.
//
// Stages D+E of the LP-ADM-2 topology-first chain (addendum sections 23-25):
// embed the stitched intersection graph `G_Gamma` (stage C) into each operand's
// patch-adjacency graph, cut the crossed adjacency edges and patch interiors,
// and flood-fill the connected components of each boundary minus `Gamma`.
//
// The representation is the addendum's section-23 object: whole patches plus
// local cut subdomains plus adjacency. A patch crossed by `Gamma` is a disk cut
// by certified, non-crossing chords into local cut subdomains; the patch
// boundary is the cyclic list of certified seam arcs, each shared with exactly
// one neighbour. Flood-filling the subdomains across the uncut seam arcs yields
// the connected components of `dA \ Gamma` (Theorem TPC-1). The fill is
// conservative: an adjacency is cut only where the certified intersection
// evidence crosses it, never by proximity or tolerance. An ambiguous local cut
// (crossing chords, or a stitched fragment whose certified seam incidence does
// not name a unique patch) refuses typed and hands the region back to the
// cellwise funnel (section 25's hybrid fallback). Determinism: the region ids
// are canonical and content-derived, independent of any traversal order.
// ---------------------------------------------------------------------------

/// One patch of an operand boundary with `Gamma` embedded (section 23): the
/// patch's cyclic certified seam-arc boundary (interior on the left) and the
/// certified non-crossing `Gamma` chords across it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutPatch {
    /// The cyclic certified seam-arc identities bounding the patch, with the
    /// patch interior on the left.
    pub boundary: Vec<u64>,
    /// The `Gamma` chords: each connects two boundary positions (indices into
    /// `boundary`). Chords are pairwise non-crossing.
    pub chords: Vec<(usize, usize)>,
}

impl CutPatch {
    /// A whole (uncut) patch: a cyclic seam boundary with no `Gamma` chord.
    pub fn whole(boundary: Vec<u64>) -> Self {
        CutPatch {
            boundary,
            chords: Vec::new(),
        }
    }
}

/// One operand's surface cut complex (section 23): the patches with `Gamma`
/// embedded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutComplex {
    /// The patches.
    pub patches: Vec<CutPatch>,
}

/// One operand's patch-adjacency graph before `Gamma`: each patch's cyclic
/// certified seam boundary (the landed `BoundaryRowProvenance` port order).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchAdjacency {
    /// The per-patch cyclic seam boundaries.
    pub patches: Vec<Vec<u64>>,
}

/// Why the surface cut graph could not be certified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutRefusal {
    /// A patch boundary or chord set is malformed: fewer than three boundary
    /// arcs, a chord index out of range or duplicating a boundary arc, or a
    /// seam arc not shared by exactly two patches.
    MalformedComplex,
    /// A local cut is ambiguous: two `Gamma` chords cross, or a stitched
    /// fragment's certified seam incidence does not name a unique patch. The
    /// region hands back to the cellwise funnel (section 25).
    AmbiguousCut,
}

impl CutRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(self) -> &'static str {
        match self {
            CutRefusal::MalformedComplex => "malformed_complex",
            CutRefusal::AmbiguousCut => "ambiguous_cut",
        }
    }

    /// Whether this refusal hands the region back to the cellwise funnel
    /// (addendum section 25's hybrid fallback).
    pub fn falls_back_to_cellwise(self) -> bool {
        matches!(self, CutRefusal::AmbiguousCut)
    }
}

/// One connected component of an operand boundary minus `Gamma` (a region of
/// the section-23 representation): the member cells `(patch, local subdomain)`,
/// ascending.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoundaryRegion {
    /// The stable region id: the canonical position, ordered by the region's
    /// smallest cell.
    pub id: usize,
    /// The member cells `(patch index, local subdomain index)`, ascending.
    pub cells: Vec<(usize, usize)>,
}

/// The flood-filled regions of one operand boundary minus `Gamma`.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryRegions {
    /// The regions, ordered by smallest cell.
    pub regions: Vec<BoundaryRegion>,
    /// The number of local cut subdomains the fill visited (the fill cost).
    pub cells: usize,
    /// The number of `Gamma` chords (the cut-edge count).
    pub cut_edges: usize,
    /// The number of whole patches (the cellwise funnel's patch count).
    pub patches: usize,
}

impl BoundaryRegions {
    /// The connected-region count `r` (or `s`).
    pub fn region_count(&self) -> usize {
        self.regions.len()
    }

    /// Whether every region is monochromatic under the per-cell classifier
    /// `class`: the TPC-1 membership-constancy shape.
    pub fn is_monochromatic<F: Fn(usize, usize) -> u64>(&self, class: F) -> bool {
        self.regions.iter().all(|region| {
            let first = class(region.cells[0].0, region.cells[0].1);
            region
                .cells
                .iter()
                .all(|&(patch, cell)| class(patch, cell) == first)
        })
    }

    /// A deterministic content fingerprint of the decomposition.
    pub fn fingerprint(&self) -> u64 {
        let mut bytes = Vec::new();
        for region in &self.regions {
            push_u64(&mut bytes, region.id as u64);
            for &(patch, cell) in &region.cells {
                push_u64(&mut bytes, patch as u64);
                push_u64(&mut bytes, cell as u64);
            }
            push_u64(&mut bytes, u64::MAX);
        }
        fnv1a64(&bytes)
    }
}

/// The `r + s` region decomposition of both operands (addendum sections 8/18):
/// the R count the membership amortization rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct RegionDecomposition {
    /// The regions of operand A's boundary minus `Gamma`.
    pub a: BoundaryRegions,
    /// The regions of operand B's boundary minus `Gamma`.
    pub b: BoundaryRegions,
    /// The component count `r` of `dA \ Gamma`.
    pub r: usize,
    /// The component count `s` of `dB \ Gamma`.
    pub s: usize,
    /// The measured `R = r + s`.
    pub r_plus_s: usize,
    /// The cellwise cell count the funnel would visit (the whole-patch count).
    pub cellwise_cells: usize,
}

/// Flood-fills the connected components of one operand boundary minus `Gamma`
/// (addendum stage E). The fill is conservative and refuses typed on an
/// ambiguous cut; every returned component receives one membership witness
/// later (stage F).
pub fn cut_regions(complex: &CutComplex) -> Result<BoundaryRegions, CutRefusal> {
    // The certified seam-arc multiplicity: every seam arc is shared by exactly
    // two patch boundary occurrences.
    let mut occurrences: BTreeMap<u64, Vec<(usize, usize)>> = BTreeMap::new();
    for (patch_index, patch) in complex.patches.iter().enumerate() {
        if patch.boundary.len() < 3 {
            return Err(CutRefusal::MalformedComplex);
        }
        for (position, seam) in patch.boundary.iter().enumerate() {
            occurrences
                .entry(*seam)
                .or_default()
                .push((patch_index, position));
        }
    }
    for positions in occurrences.values() {
        if positions.len() != 2 {
            return Err(CutRefusal::MalformedComplex);
        }
    }

    // The local cut subdomains: the faces of each patch's chord subdivision.
    // `boundary_faces[i]` is the subdomain touching the left of boundary arc
    // `i`.
    let mut boundary_faces: Vec<Vec<usize>> = Vec::with_capacity(complex.patches.len());
    let mut subdomain_counts: Vec<usize> = Vec::with_capacity(complex.patches.len());
    let mut offsets: Vec<usize> = Vec::with_capacity(complex.patches.len());
    let mut node_count = 0usize;
    for patch in &complex.patches {
        let (faces, count) = patch_subdomains(patch)?;
        offsets.push(node_count);
        boundary_faces.push(faces);
        subdomain_counts.push(count);
        node_count += count;
    }

    // Flood fill: union the subdomains that meet across each shared seam arc.
    let mut parent: Vec<usize> = (0..node_count).collect();
    for positions in occurrences.values() {
        let (patch_a, position_a) = positions[0];
        let (patch_b, position_b) = positions[1];
        let node_a = offsets[patch_a] + boundary_faces[patch_a][position_a];
        let node_b = offsets[patch_b] + boundary_faces[patch_b][position_b];
        uf_union(&mut parent, node_a, node_b);
    }

    // Canonical components: bucket the cells by root, then order the regions by
    // their smallest `(patch, subdomain)` cell.
    let mut buckets: Vec<Vec<(usize, usize)>> = vec![Vec::new(); node_count];
    for patch_index in 0..complex.patches.len() {
        for subdomain in 0..subdomain_counts[patch_index] {
            let node = offsets[patch_index] + subdomain;
            let root = uf_find(&mut parent, node);
            buckets[root].push((patch_index, subdomain));
        }
    }
    let mut components: Vec<Vec<(usize, usize)>> = buckets
        .into_iter()
        .filter(|cells| !cells.is_empty())
        .collect();
    components.sort_by(|left, right| left[0].cmp(&right[0]));
    let regions: Vec<BoundaryRegion> = components
        .into_iter()
        .enumerate()
        .map(|(id, cells)| BoundaryRegion { id, cells })
        .collect();

    let cut_edges = complex.patches.iter().map(|patch| patch.chords.len()).sum();
    Ok(BoundaryRegions {
        regions,
        cells: node_count,
        cut_edges,
        patches: complex.patches.len(),
    })
}

/// Flood-fills both operands and records the `R = r + s` decomposition
/// (addendum sections 8/18).
pub fn cut_region_decomposition(
    a: &CutComplex,
    b: &CutComplex,
) -> Result<RegionDecomposition, CutRefusal> {
    let regions_a = cut_regions(a)?;
    let regions_b = cut_regions(b)?;
    let r = regions_a.region_count();
    let s = regions_b.region_count();
    let cellwise_cells = regions_a.patches + regions_b.patches;
    Ok(RegionDecomposition {
        r,
        s,
        r_plus_s: r + s,
        cellwise_cells,
        a: regions_a,
        b: regions_b,
    })
}

/// Embeds the stitched intersection graph `G_Gamma` (stage C) into an operand's
/// patch-adjacency graph, producing the surface cut complex (stage D). Each
/// stitched fragment carries certified seam incidence at its two ports; the arc
/// lies in the unique patch adjacent to both seams. A fragment with uncertified
/// or non-unique incidence refuses typed.
pub fn embed_intersection_graph(
    adjacency: &PatchAdjacency,
    gamma: &IntersectionGraph,
) -> Result<CutComplex, CutRefusal> {
    let mut patches: Vec<CutPatch> = adjacency
        .patches
        .iter()
        .map(|boundary| CutPatch::whole(boundary.clone()))
        .collect();
    for fragment in &gamma.fragments {
        let (Some(start_seam), Some(end_seam)) = (fragment.start.seam, fragment.end.seam) else {
            return Err(CutRefusal::AmbiguousCut);
        };
        let mut patch_index: Option<usize> = None;
        for (index, patch) in patches.iter().enumerate() {
            if patch.boundary.contains(&start_seam) && patch.boundary.contains(&end_seam) {
                if patch_index.is_some() {
                    return Err(CutRefusal::AmbiguousCut);
                }
                patch_index = Some(index);
            }
        }
        let Some(index) = patch_index else {
            return Err(CutRefusal::AmbiguousCut);
        };
        let start_position = patches[index]
            .boundary
            .iter()
            .position(|seam| *seam == start_seam)
            .ok_or(CutRefusal::AmbiguousCut)?;
        let end_position = patches[index]
            .boundary
            .iter()
            .position(|seam| *seam == end_seam)
            .ok_or(CutRefusal::AmbiguousCut)?;
        if start_position == end_position {
            return Err(CutRefusal::AmbiguousCut);
        }
        patches[index].chords.push((start_position, end_position));
    }
    Ok(CutComplex { patches })
}

/// The local cut subdomains of one patch: the faces of the disk cut by the
/// certified non-crossing `Gamma` chords. Returns the subdomain touching the
/// left of each boundary arc and the subdomain count (the exterior excluded).
fn patch_subdomains(patch: &CutPatch) -> Result<(Vec<usize>, usize), CutRefusal> {
    let count = patch.boundary.len();
    if count < 3 {
        return Err(CutRefusal::MalformedComplex);
    }

    // The undirected edges: the `count` boundary arcs plus the chords. A chord
    // that duplicates a boundary arc or another chord is malformed.
    let mut neighbors: Vec<Vec<usize>> = vec![Vec::new(); count];
    for position in 0..count {
        let next = (position + 1) % count;
        neighbors[position].push(next);
        neighbors[next].push(position);
    }
    for &(a, b) in &patch.chords {
        if a >= count || b >= count || a == b || neighbors[a].contains(&b) {
            return Err(CutRefusal::MalformedComplex);
        }
        neighbors[a].push(b);
        neighbors[b].push(a);
    }

    // Crossing chords are an ambiguous local cut (section 25 fallback).
    for first in 0..patch.chords.len() {
        for second in (first + 1)..patch.chords.len() {
            let (a, b) = ordered_chord(patch.chords[first]);
            let (c, d) = ordered_chord(patch.chords[second]);
            if (a < c && c < b && b < d) || (c < a && a < d && d < b) {
                return Err(CutRefusal::AmbiguousCut);
            }
        }
    }

    // The counter-clockwise neighbour order at each boundary vertex: `next`,
    // then the chords by their counter-clockwise distance, then `prev`.
    for vertex in 0..count {
        let next = (vertex + 1) % count;
        let prev = (vertex + count - 1) % count;
        let mut chords: Vec<usize> = neighbors[vertex]
            .iter()
            .copied()
            .filter(|&other| other != next && other != prev)
            .collect();
        chords.sort_by_key(|&other| (other + count - vertex - 1) % count);
        let mut ordered = Vec::with_capacity(neighbors[vertex].len());
        ordered.push(next);
        ordered.extend(chords);
        ordered.push(prev);
        neighbors[vertex] = ordered;
    }

    // The directed half-edges and their left-face cycles.
    let mut from: Vec<usize> = Vec::new();
    let mut to: Vec<usize> = Vec::new();
    let mut index_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for vertex in 0..count {
        for &other in &neighbors[vertex] {
            index_of.insert((vertex, other), from.len());
            from.push(vertex);
            to.push(other);
        }
    }
    let mut face_of = vec![usize::MAX; from.len()];
    let mut faces = 0usize;
    for start in 0..from.len() {
        if face_of[start] != usize::MAX {
            continue;
        }
        let mut current = start;
        loop {
            face_of[current] = faces;
            let tail = to[current];
            let head = from[current];
            let list = &neighbors[tail];
            let position = list
                .iter()
                .position(|&other| other == head)
                .ok_or(CutRefusal::MalformedComplex)?;
            let predecessor = list[(position + list.len() - 1) % list.len()];
            current = index_of[&(tail, predecessor)];
            if current == start {
                break;
            }
        }
        faces += 1;
    }

    // The exterior face (the left of the reversed first boundary arc) is not a
    // subdomain; the remaining faces are the local cut subdomains.
    let exterior = face_of[index_of[&(1usize, 0usize)]];
    let mut face_node = vec![usize::MAX; faces];
    let mut subdomains = 0usize;
    for face in 0..faces {
        if face == exterior {
            continue;
        }
        face_node[face] = subdomains;
        subdomains += 1;
    }
    let mut boundary_faces = Vec::with_capacity(count);
    for position in 0..count {
        let next = (position + 1) % count;
        let face = face_of[index_of[&(position, next)]];
        boundary_faces.push(face_node[face]);
    }
    Ok((boundary_faces, subdomains))
}

/// The endpoints of one chord in ascending order.
fn ordered_chord(chord: (usize, usize)) -> (usize, usize) {
    if chord.0 < chord.1 {
        chord
    } else {
        (chord.1, chord.0)
    }
}

// ---------------------------------------------------------------------------
// Validation and segment collection.
// ---------------------------------------------------------------------------

fn validate(projection: &ChartProjection) -> Result<(), ArrangementRefusal> {
    if !projection.lo[0].is_finite()
        || !projection.lo[1].is_finite()
        || !projection.hi[0].is_finite()
        || !projection.hi[1].is_finite()
        || projection.lo[0] > projection.hi[0]
        || projection.lo[1] > projection.hi[1]
    {
        return Err(ArrangementRefusal::ArrangementUncertified);
    }
    for trace in &projection.traces {
        if !trace.half_width.is_finite() || trace.half_width < 0.0 {
            return Err(ArrangementRefusal::ArrangementUncertified);
        }
        if trace.vertices.len() < 2 {
            return Err(ArrangementRefusal::ArrangementUncertified);
        }
        if trace
            .vertices
            .iter()
            .any(|point| !point[0].is_finite() || !point[1].is_finite())
        {
            return Err(ArrangementRefusal::ArrangementUncertified);
        }
        if trace.spans.len() != segment_count(trace.vertices.len(), trace.closed) {
            return Err(ArrangementRefusal::ArrangementUncertified);
        }
    }
    Ok(())
}

fn collect_segments(projection: &ChartProjection) -> Vec<Segment> {
    let mut segments = Vec::new();
    for (trace_index, trace) in projection.traces.iter().enumerate() {
        let count = segment_count(trace.vertices.len(), trace.closed);
        for seg_index in 0..count {
            let a = trace.vertices[seg_index];
            let b = trace.vertices[(seg_index + 1) % trace.vertices.len()];
            if a == b {
                continue;
            }
            segments.push(Segment {
                trace: trace.id,
                trace_index,
                seg_index,
                seg_count: count,
                closed: trace.closed,
                a,
                b,
                half_width: trace.half_width,
            });
        }
    }
    segments
}

// ---------------------------------------------------------------------------
// Crossing detection and certification.
// ---------------------------------------------------------------------------

fn detect_crossings(segments: &[Segment]) -> Result<Vec<CrossingGroup>, ArrangementRefusal> {
    let mut raw: Vec<(Point2, usize, usize)> = Vec::new();
    for i in 0..segments.len() {
        for j in (i + 1)..segments.len() {
            let first = &segments[i];
            let second = &segments[j];
            if first.trace_index == second.trace_index && same_trace_adjacent(first, second) {
                continue;
            }
            match intersect(first, second) {
                Hit::None => {}
                Hit::Overlap => return Err(ArrangementRefusal::TangentCrossing),
                Hit::Point(point) => {
                    let tangent_first = sub(first.b, first.a);
                    let tangent_second = sub(second.b, second.a);
                    if !crossing_is_transversal(tangent_first, tangent_second) {
                        return Err(ArrangementRefusal::TangentCrossing);
                    }
                    raw.push((point, i, j));
                }
            }
        }
    }

    // Group by certified point (canonical, tolerance-merged).
    let mut groups: Vec<CrossingGroup> = Vec::new();
    for (point, first, second) in raw {
        let mut found = None;
        for (index, group) in groups.iter_mut().enumerate() {
            if close_points(group.point, point) {
                found = Some(index);
                break;
            }
        }
        match found {
            Some(index) => {
                let group = &mut groups[index];
                if !group.segments.contains(&first) {
                    group.segments.push(first);
                }
                if !group.segments.contains(&second) {
                    group.segments.push(second);
                }
            }
            None => groups.push(CrossingGroup {
                point,
                segments: vec![first, second],
            }),
        }
    }

    // A junction: three or more passes at one point, or a self-crossing.
    for group in &mut groups {
        group.segments.sort_unstable();
        group.segments.dedup();
        if group.segments.len() > 2 {
            return Err(ArrangementRefusal::Junction);
        }
        if group.segments.len() == 2 {
            let first = &segments[group.segments[0]];
            let second = &segments[group.segments[1]];
            if first.trace_index == second.trace_index {
                return Err(ArrangementRefusal::Junction);
            }
        }
    }

    // Canonical group order by point.
    groups.sort_by(|left, right| compare_points(left.point, right.point));
    Ok(groups)
}

/// Whether two segments of one trace share an endpoint (adjacent around the
/// polyline).
fn same_trace_adjacent(first: &Segment, second: &Segment) -> bool {
    let a = first.seg_index;
    let b = second.seg_index;
    if first.closed {
        let count = first.seg_count;
        (a + 1) % count == b || (b + 1) % count == a
    } else {
        a + 1 == b || b + 1 == a
    }
}

/// The `2 x 2` contact Jacobian of two projected tangents, certified by the
/// CT-400 rank margin. The rows are the unit trace normals `perp(tangent)`:
/// transversality is scale invariant, and normalizing keeps the Gershgorin
/// bound from degrading with the segment length (the device's rows are the
/// residual gradients).
fn crossing_is_transversal(first: Point2, second: Point2) -> bool {
    let Some(normal_first) = unit_normal(first) else {
        return false;
    };
    let Some(normal_second) = unit_normal(second) else {
        return false;
    };
    // The device takes the two normal rows as its two columns so its `JᵀJ`
    // branch is the Gram of the normals `[[1, cos], [cos, 1]]`; its Gershgorin
    // bound `1 - |cos|` then certifies transversality exactly (the row-Gram and
    // the column-Gram share the nonzero spectrum, but only this orientation
    // keeps the Gershgorin enclosure from collapsing to zero at 45 degrees).
    let column_first = vec![
        point_residual(normal_first[0], 1),
        point_residual(normal_first[1], 2),
    ];
    let column_second = vec![
        point_residual(normal_second[0], 3),
        point_residual(normal_second[1], 4),
    ];
    ContactJacobian::from_residual_columns(&[column_first, column_second])
        .certify()
        .is_transversal()
}

fn point_residual(value: f64, id: u64) -> TraceSpanResidual {
    TraceSpanResidual::new(value, value, id, 0)
}

/// The intersection of two segments, if any.
fn intersect(first: &Segment, second: &Segment) -> Hit {
    let da = sub(first.b, first.a);
    let db = sub(second.b, second.a);
    let denominator = cross2(da, db);
    let offset = sub(second.a, first.a);
    if denominator == 0.0 {
        if cross2(offset, da) == 0.0 {
            // Collinear: any overlap or touch is a tangency.
            let length_squared = dot2(da, da);
            if length_squared == 0.0 {
                return Hit::None;
            }
            let t0 = dot2(sub(second.a, first.a), da) / length_squared;
            let t1 = dot2(sub(second.b, first.a), da) / length_squared;
            let (low, high) = (t0.min(t1), t0.max(t1));
            if high < 0.0 || low > 1.0 {
                return Hit::None;
            }
            return Hit::Overlap;
        }
        return Hit::None;
    }
    let t = cross2(offset, db) / denominator;
    let s = cross2(offset, da) / denominator;
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&s) {
        return Hit::None;
    }
    Hit::Point(add(first.a, scale(da, t)))
}

// ---------------------------------------------------------------------------
// Vertex canonicalization and edge construction.
// ---------------------------------------------------------------------------

fn canonical_points(points: &mut Vec<Point2>, tolerance: f64) -> Vec<Point2> {
    points.sort_by(|left, right| compare_points(*left, *right));
    let mut out: Vec<Point2> = Vec::new();
    for point in points.iter() {
        if let Some(last) = out.last() {
            if (last[0] - point[0]).abs() <= tolerance && (last[1] - point[1]).abs() <= tolerance {
                continue;
            }
        }
        out.push(*point);
    }
    out
}

fn vertex_index(points: &[Point2], point: Point2) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, candidate) in points.iter().enumerate() {
        let dx = candidate[0] - point[0];
        let dy = candidate[1] - point[1];
        let distance = dx * dx + dy * dy;
        if distance <= POINT_TOL * POINT_TOL {
            match best {
                Some((_, best_distance)) if best_distance <= distance => {}
                _ => best = Some((index, distance)),
            }
        }
    }
    best.map(|(index, _)| index)
}

fn build_edges(
    segments: &[Segment],
    crossings: &[CrossingGroup],
    points: &[Point2],
) -> Vec<ArrEdge> {
    let mut edges = Vec::new();
    for (seg_index, segment) in segments.iter().enumerate() {
        let mut splits: Vec<(f64, usize)> = Vec::new();
        for endpoint in [segment.a, segment.b] {
            if let Some(index) = vertex_index(points, endpoint) {
                let parameter = if endpoint == segment.a { 0.0 } else { 1.0 };
                splits.push((parameter, index));
            }
        }
        for crossing in crossings {
            if crossing.segments.contains(&seg_index) {
                if let Some(index) = vertex_index(points, crossing.point) {
                    let parameter = segment_parameter(segment, crossing.point);
                    splits.push((parameter, index));
                }
            }
        }
        splits.sort_by(|left, right| {
            left.0
                .partial_cmp(&right.0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        splits.dedup_by_key(|entry| entry.1);
        for window in splits.windows(2) {
            let (_, from) = window[0];
            let (_, to) = window[1];
            if from == to {
                continue;
            }
            edges.push(ArrEdge {
                from,
                to,
                trace: segment.trace,
                segment: segment.seg_index,
            });
        }
    }
    edges
}

/// The parameter of `point` along `segment`, in `[0, 1]`.
fn segment_parameter(segment: &Segment, point: Point2) -> f64 {
    let direction = sub(segment.b, segment.a);
    let length_squared = dot2(direction, direction);
    if length_squared == 0.0 {
        return 0.0;
    }
    dot2(sub(point, segment.a), direction) / length_squared
}

// ---------------------------------------------------------------------------
// Half-edge face traversal.
// ---------------------------------------------------------------------------

struct HalfEdge {
    from: usize,
    to: usize,
    twin: usize,
    next: usize,
}

fn traverse_faces(edges: &[ArrEdge], points: &[Point2]) -> Vec<Vec<usize>> {
    if edges.is_empty() {
        return Vec::new();
    }
    let mut half_edges: Vec<HalfEdge> = Vec::with_capacity(edges.len() * 2);
    for edge in edges {
        let index = half_edges.len();
        half_edges.push(HalfEdge {
            from: edge.from,
            to: edge.to,
            twin: index + 1,
            next: usize::MAX,
        });
        half_edges.push(HalfEdge {
            from: edge.to,
            to: edge.from,
            twin: index,
            next: usize::MAX,
        });
    }

    // Sort the outgoing half-edges at each vertex by counter-clockwise angle.
    let vertex_count = points.len();
    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    for (index, half_edge) in half_edges.iter().enumerate() {
        outgoing[half_edge.from].push(index);
    }
    for list in &mut outgoing {
        list.sort_by(|left, right| {
            let angle_left = half_edge_angle(&half_edges[*left], points);
            let angle_right = half_edge_angle(&half_edges[*right], points);
            angle_left
                .partial_cmp(&angle_right)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(left.cmp(right))
        });
    }

    // `next(h)` is the clockwise neighbour of `twin(h)` at its tail: the face
    // lies to the left of every half-edge.
    for index in 0..half_edges.len() {
        let tail = half_edges[index].to;
        let twin = half_edges[index].twin;
        let list = &outgoing[tail];
        let position = list
            .iter()
            .position(|&candidate| candidate == twin)
            .unwrap_or(0);
        let previous = if position == 0 {
            list.len() - 1
        } else {
            position - 1
        };
        half_edges[index].next = list[previous];
    }

    let mut visited = vec![false; half_edges.len()];
    let mut cycles = Vec::new();
    for start in 0..half_edges.len() {
        if visited[start] {
            continue;
        }
        let mut cycle = Vec::new();
        let mut current = start;
        loop {
            visited[current] = true;
            cycle.push(half_edges[current].from);
            current = half_edges[current].next;
            if current == start {
                break;
            }
        }
        cycles.push(cycle);
    }
    cycles
}

fn half_edge_angle(half_edge: &HalfEdge, points: &[Point2]) -> f64 {
    let from = points[half_edge.from];
    let to = points[half_edge.to];
    (to[1] - from[1]).atan2(to[0] - from[0])
}

fn polygon_area(cycle: &[usize], points: &[Point2]) -> f64 {
    let mut area = 0.0;
    let count = cycle.len();
    for index in 0..count {
        let current = points[cycle[index]];
        let next = points[cycle[(index + 1) % count]];
        area += current[0] * next[1] - next[0] * current[1];
    }
    0.5 * area
}

// ---------------------------------------------------------------------------
// Face assembly, seed discovery, and classification.
// ---------------------------------------------------------------------------

struct CycleInfo {
    vertices: Vec<usize>,
    area: f64,
    ccw: bool,
}

fn build_faces(
    cycles: &[Vec<usize>],
    points: &[Point2],
    projection: &ChartProjection,
    segments: &[Segment],
) -> Result<Vec<ArrFace>, ArrangementRefusal> {
    let infos: Vec<CycleInfo> = cycles
        .iter()
        .map(|cycle| {
            let area = polygon_area(cycle, points);
            CycleInfo {
                vertices: cycle.clone(),
                area,
                ccw: area > 0.0,
            }
        })
        .collect();

    // The bounded faces are the counter-clockwise cycles; each clockwise cycle
    // is either a hole of the smallest strictly larger counter-clockwise cycle
    // that contains it, or a boundary cycle of the unbounded face.
    let mut holes: Vec<Vec<usize>> = vec![Vec::new(); infos.len()];
    let mut unbounded_cycles: Vec<usize> = Vec::new();
    for (index, info) in infos.iter().enumerate() {
        if info.ccw {
            continue;
        }
        let representative = cycle_centroid(&info.vertices, points);
        let mut container: Option<usize> = None;
        for (other_index, other) in infos.iter().enumerate() {
            if !other.ccw {
                continue;
            }
            if other.area <= info.area.abs() {
                continue;
            }
            let polygon: Vec<Point2> = other.vertices.iter().map(|&v| points[v]).collect();
            if point_in_polygon(representative, &polygon) {
                match container {
                    Some(current) if infos[current].area <= other.area => {}
                    _ => container = Some(other_index),
                }
            }
        }
        match container {
            Some(face_index) => holes[face_index].push(index),
            None => unbounded_cycles.push(index),
        }
    }

    // Process bounded faces in canonical order.
    let mut bounded: Vec<usize> = (0..infos.len()).filter(|&index| infos[index].ccw).collect();
    bounded.sort_by_key(|&index| infos[index].vertices.iter().copied().min().unwrap_or(0));

    let mut faces = Vec::new();
    for face_index in bounded {
        let outer = &infos[face_index].vertices;
        let face_holes: Vec<Vec<usize>> = holes[face_index]
            .iter()
            .map(|&hole_index| infos[hole_index].vertices.clone())
            .collect();
        let (seed, class) = find_bounded_seed(outer, &face_holes, points, projection, segments)?;
        faces.push(ArrFace {
            outer: outer.clone(),
            holes: face_holes,
            seed,
            class,
            unbounded: false,
        });
    }

    // The single unbounded face.
    let unbounded_boundaries: Vec<Vec<usize>> = unbounded_cycles
        .iter()
        .map(|&index| infos[index].vertices.clone())
        .collect();
    let (seed, class) = find_unbounded_seed(points, projection, segments)?;
    faces.push(ArrFace {
        outer: Vec::new(),
        holes: unbounded_boundaries,
        seed,
        class,
        unbounded: true,
    });

    Ok(faces)
}

fn cycle_centroid(cycle: &[usize], points: &[Point2]) -> Point2 {
    if cycle.is_empty() {
        return [0.0, 0.0];
    }
    let mut sum = [0.0, 0.0];
    for &index in cycle {
        sum[0] += points[index][0];
        sum[1] += points[index][1];
    }
    let count = cycle.len() as f64;
    [sum[0] / count, sum[1] / count]
}

fn find_bounded_seed(
    outer: &[usize],
    holes: &[Vec<usize>],
    points: &[Point2],
    projection: &ChartProjection,
    segments: &[Segment],
) -> Result<(Point2, SeedClass), ArrangementRefusal> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for &index in outer {
        let point = points[index];
        lo[0] = lo[0].min(point[0]);
        lo[1] = lo[1].min(point[1]);
        hi[0] = hi[0].max(point[0]);
        hi[1] = hi[1].max(point[1]);
    }

    let mut queue: VecDeque<(Point2, Point2)> = VecDeque::new();
    queue.push_back((lo, hi));
    let mut budget = SEED_SEARCH_BUDGET;
    while let Some((rect_lo, rect_hi)) = queue.pop_front() {
        if budget == 0 {
            break;
        }
        budget -= 1;
        let center = [
            0.5 * (rect_lo[0] + rect_hi[0]),
            0.5 * (rect_lo[1] + rect_hi[1]),
        ];
        if inside_face(center, outer, holes, points) {
            if let Some(class) = evaluate_seed(center, points, projection, segments) {
                return Ok((center, class));
            }
        }
        let width = rect_hi[0] - rect_lo[0];
        let height = rect_hi[1] - rect_lo[1];
        if width <= SEED_MIN_WIDTH && height <= SEED_MIN_WIDTH {
            continue;
        }
        let middle = [
            0.5 * (rect_lo[0] + rect_hi[0]),
            0.5 * (rect_lo[1] + rect_hi[1]),
        ];
        queue.push_back(([rect_lo[0], rect_lo[1]], [middle[0], middle[1]]));
        queue.push_back(([middle[0], rect_lo[1]], [rect_hi[0], middle[1]]));
        queue.push_back(([rect_lo[0], middle[1]], [middle[0], rect_hi[1]]));
        queue.push_back(([middle[0], middle[1]], [rect_hi[0], rect_hi[1]]));
    }
    Err(ArrangementRefusal::SeedUnclassified)
}

fn find_unbounded_seed(
    points: &[Point2],
    projection: &ChartProjection,
    segments: &[Segment],
) -> Result<(Point2, SeedClass), ArrangementRefusal> {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for point in points {
        lo[0] = lo[0].min(point[0]);
        lo[1] = lo[1].min(point[1]);
        hi[0] = hi[0].max(point[0]);
        hi[1] = hi[1].max(point[1]);
    }
    let candidates = [
        [lo[0] - 1.0, lo[1] - 1.0],
        [hi[0] + 1.0, lo[1] - 1.0],
        [lo[0] - 1.0, hi[1] + 1.0],
        [hi[0] + 1.0, hi[1] + 1.0],
    ];
    for candidate in candidates {
        if let Some(class) = evaluate_seed(candidate, points, projection, segments) {
            return Ok((candidate, class));
        }
    }
    Err(ArrangementRefusal::SeedUnclassified)
}

/// The Theorem 16 R1–R4 predicates: a seed is certified interior only when it
/// is strictly away from every trace (R1/R2), edge, and vertex (R3).
fn evaluate_seed(
    seed: Point2,
    points: &[Point2],
    projection: &ChartProjection,
    segments: &[Segment],
) -> Option<SeedClass> {
    // R1 on-face and R2 on-edge: the certified distance to every tube segment.
    for segment in segments {
        match decide_distance(
            point_segment_distance(seed, segment.a, segment.b),
            segment.half_width,
        ) {
            Decision::Off => {}
            Decision::On | Decision::Ambiguous => return None,
        }
    }

    // R3 near-vertex: the certified distance to every arrangement vertex.
    let vertex_radius = segments
        .iter()
        .map(|segment| segment.half_width)
        .fold(0.0_f64, f64::max);
    for point in points {
        match decide_distance(point_distance_interval(seed, *point), vertex_radius) {
            Decision::Off => {}
            Decision::On | Decision::Ambiguous => return None,
        }
    }

    // R4 interior: certified strictly inside; classify by even-odd ray casting.
    let mut traces = Vec::new();
    for trace in &projection.traces {
        if !trace.closed {
            continue;
        }
        match loop_contains(seed, &trace.vertices) {
            Ok(true) => traces.push(trace.id),
            Ok(false) => {}
            Err(()) => return None,
        }
    }
    traces.sort_unstable();
    traces.dedup();
    if traces.is_empty() {
        Some(SeedClass::Outside)
    } else {
        Some(SeedClass::Inside { traces })
    }
}

/// The certified inside/outside test for a face, using the face-on-the-left
/// orientation of the boundary cycles.
fn inside_face(seed: Point2, outer: &[usize], holes: &[Vec<usize>], points: &[Point2]) -> bool {
    let mut cycles: Vec<&[usize]> = Vec::with_capacity(holes.len() + 1);
    cycles.push(outer);
    for hole in holes {
        cycles.push(hole);
    }
    for cycle in cycles {
        let count = cycle.len();
        for index in 0..count {
            let a = points[cycle[index]];
            let b = points[cycle[(index + 1) % count]];
            let edge = [iv_sub(iv(b[0]), iv(a[0])), iv_sub(iv(b[1]), iv(a[1]))];
            let offset = [iv_sub(iv(seed[0]), iv(a[0])), iv_sub(iv(seed[1]), iv(a[1]))];
            let cross = iv_sub(iv_mul(edge[0], offset[1]), iv_mul(edge[1], offset[0]));
            if !(cross[0] > 0.0) {
                return false;
            }
        }
    }
    true
}

/// The certified even-odd membership of `seed` in a closed polyline loop.
fn loop_contains(seed: Point2, vertices: &[Point2]) -> Result<bool, ()> {
    let count = vertices.len();
    if count < 3 {
        return Ok(false);
    }
    let mut inside = false;
    for index in 0..count {
        let a = vertices[index];
        let b = vertices[(index + 1) % count];
        let y_min = a[1].min(b[1]);
        let y_max = a[1].max(b[1]);
        if !(y_min < seed[1] && seed[1] < y_max) {
            if y_min == seed[1] || y_max == seed[1] {
                return Err(());
            }
            continue;
        }
        let dy = iv_sub(iv(b[1]), iv(a[1]));
        let numerator = iv_sub(iv(seed[1]), iv(a[1]));
        let parameter = iv_div(numerator, dy).ok_or(())?;
        let dx = iv_sub(iv(b[0]), iv(a[0]));
        let intersection = iv_add(iv(a[0]), iv_mul(parameter, dx));
        if intersection[0] > seed[0] {
            inside = !inside;
        } else if intersection[1] < seed[0] {
            // The crossing is to the left: no parity change.
        } else {
            return Err(());
        }
    }
    Ok(inside)
}

fn point_in_polygon(point: Point2, polygon: &[Point2]) -> bool {
    let count = polygon.len();
    if count < 3 {
        return false;
    }
    let mut inside = false;
    let mut previous = count - 1;
    for index in 0..count {
        let a = polygon[index];
        let b = polygon[previous];
        if (a[1] > point[1]) != (b[1] > point[1]) {
            let x = a[0] + (point[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if x > point[0] {
                inside = !inside;
            }
        }
        previous = index;
    }
    inside
}

// ---------------------------------------------------------------------------
// Connected components.
// ---------------------------------------------------------------------------

fn count_components(vertex_count: usize, edges: &[ArrEdge]) -> usize {
    let mut parent: Vec<usize> = (0..vertex_count).collect();
    fn find(parent: &mut [usize], mut node: usize) -> usize {
        let mut root = node;
        while parent[root] != root {
            root = parent[root];
        }
        while parent[node] != root {
            let next = parent[node];
            parent[node] = root;
            node = next;
        }
        root
    }
    for edge in edges {
        let root_from = find(&mut parent, edge.from);
        let root_to = find(&mut parent, edge.to);
        if root_from != root_to {
            let (keep, drop) = if root_from < root_to {
                (root_from, root_to)
            } else {
                (root_to, root_from)
            };
            parent[drop] = keep;
        }
    }
    (0..vertex_count)
        .filter(|&node| find(&mut parent, node) == node)
        .count()
}

// ---------------------------------------------------------------------------
// Exact 2D vector helpers.
// ---------------------------------------------------------------------------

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

/// The unit normal `perp(tangent)`, or `None` for a degenerate tangent.
fn unit_normal(tangent: Point2) -> Option<Point2> {
    let length = dot2(tangent, tangent).sqrt();
    if length == 0.0 || !length.is_finite() {
        return None;
    }
    Some([-tangent[1] / length, tangent[0] / length])
}

fn close_points(a: Point2, b: Point2) -> bool {
    (a[0] - b[0]).abs() <= POINT_TOL && (a[1] - b[1]).abs() <= POINT_TOL
}

fn compare_points(a: Point2, b: Point2) -> std::cmp::Ordering {
    a[0].partial_cmp(&b[0])
        .unwrap_or(std::cmp::Ordering::Equal)
        .then_with(|| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal))
}

// ---------------------------------------------------------------------------
// Outward-rounded interval primitives.
// ---------------------------------------------------------------------------

fn iv(value: f64) -> [f64; 2] {
    [value, value]
}

fn iv_add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let low = a[0] + b[0];
    let high = a[1] + b[1];
    if !low.is_finite() || !high.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(low), next_up(high)]
}

fn iv_sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let low = a[0] - b[1];
    let high = a[1] - b[0];
    if !low.is_finite() || !high.is_finite() {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    [next_down(low), next_up(high)]
}

fn iv_mul(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
    if products.iter().any(|product| !product.is_finite()) {
        return [f64::NEG_INFINITY, f64::INFINITY];
    }
    let low = products.iter().copied().fold(f64::INFINITY, f64::min);
    let high = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    [next_down(low), next_up(high)]
}

fn iv_div(a: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    if b[0] <= 0.0 && b[1] >= 0.0 {
        return None;
    }
    let quotients = [a[0] / b[0], a[0] / b[1], a[1] / b[0], a[1] / b[1]];
    let low = quotients.iter().copied().fold(f64::INFINITY, f64::min);
    let high = quotients.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some([next_down(low), next_up(high)])
}

type Interval2 = [[f64; 2]; 2];

fn iv2_sub(a: Interval2, b: Interval2) -> Interval2 {
    [iv_sub(a[0], b[0]), iv_sub(a[1], b[1])]
}

fn iv2_scale(a: Interval2, factor: [f64; 2]) -> Interval2 {
    [iv_mul(a[0], factor), iv_mul(a[1], factor)]
}

fn iv2_dot(a: Interval2, b: Interval2) -> [f64; 2] {
    iv_add(iv_mul(a[0], b[0]), iv_mul(a[1], b[1]))
}

/// The certified distance interval from a point to a segment.
fn point_segment_distance(point: Point2, a: Point2, b: Point2) -> [f64; 2] {
    let ab: Interval2 = [iv_sub(iv(b[0]), iv(a[0])), iv_sub(iv(b[1]), iv(a[1]))];
    let denominator = iv2_dot(ab, ab);
    if denominator[0] <= 0.0 {
        return point_distance_interval(point, a);
    }
    let ap: Interval2 = [
        iv_sub(iv(point[0]), iv(a[0])),
        iv_sub(iv(point[1]), iv(a[1])),
    ];
    let numerator = iv2_dot(ap, ab);
    let Some(parameter) = iv_div(numerator, denominator) else {
        return point_distance_interval(point, a);
    };
    let low = parameter[0].clamp(0.0, 1.0);
    let high = parameter[1].clamp(0.0, 1.0);
    let parameter = [low.min(high), low.max(high)];
    let closest = iv2_add(iv2_scale(ab, parameter), [iv(a[0]), iv(a[1])]);
    let diff = iv2_sub([iv(point[0]), iv(point[1])], closest);
    let squared = iv2_dot(diff, diff);
    [squared[0].max(0.0).sqrt(), squared[1].max(0.0).sqrt()]
}

fn iv2_add(a: Interval2, b: Interval2) -> Interval2 {
    [iv_add(a[0], b[0]), iv_add(a[1], b[1])]
}

/// The certified distance interval from a point to a point.
fn point_distance_interval(point: Point2, other: Point2) -> [f64; 2] {
    let dx = iv_sub(iv(point[0]), iv(other[0]));
    let dy = iv_sub(iv(point[1]), iv(other[1]));
    let squared = iv_add(iv_mul(dx, dx), iv_mul(dy, dy));
    [squared[0].max(0.0).sqrt(), squared[1].max(0.0).sqrt()]
}

/// The three-way outward-rounded distance decision.
enum Decision {
    /// Certified within the threshold.
    On,
    /// Certified beyond the threshold.
    Off,
    /// The interval straddles the threshold.
    Ambiguous,
}

fn decide_distance(distance: [f64; 2], threshold: f64) -> Decision {
    if distance[1] <= threshold {
        Decision::On
    } else if distance[0] > threshold {
        Decision::Off
    } else {
        Decision::Ambiguous
    }
}

// ---------------------------------------------------------------------------
// TOPO-ATLAS-A3 -- the projected arrangement of certified regular arcs
// (contact-atlas Part VI; Theorem 14's region-boundary obligation).
//
// A certified regular arc box projects to a certified tube in the admission
// patch's parameter plane; collecting the projected arcs and running the landed
// arrangement machinery ([`build`], the ArrVertex/ArrEdge/ArrFace model and its
// [`EulerCheck`]) certifies the face structure of `D_p \ Gamma_p`'s enclosure.
// The result is a leaf: it is additive and inert, changes no solver behavior,
// and the certified boolean funnel is untouched (Theorem 19 composition). A
// successful build whose Euler check holds reports the bounded-face count as the
// packet's `arrangement_faces_certified` counter; a failed Euler check refuses
// typed rather than publishing a face count.
// ---------------------------------------------------------------------------

/// TOPO-ATLAS-A3: the certified projected arrangement of the regular arcs: the
/// landed [`Arrangement`] plus its certified bounded-face count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArcArrangement {
    /// The certified planar arrangement over the projection rectangle.
    pub arrangement: Arrangement,
    /// The bounded arrangement faces certified (the packet's
    /// `arrangement_faces_certified` counter).
    pub faces_certified: usize,
    /// Whether the arrangement's Euler structural self-check holds.
    pub euler_satisfied: bool,
}

impl ArcArrangement {
    /// The arrangement's Euler table `(V, E, F, c, satisfied)`.
    pub fn euler_table(&self) -> (usize, usize, usize, usize, bool) {
        self.arrangement.euler_table()
    }
}

/// TOPO-ATLAS-A3: certifies the projected arrangement of the certified regular
/// arcs. Runs the landed [`build`]; a failed Euler self-check refuses
/// [`ArrangementRefusal::ArrangementUncertified`] rather than publishing faces.
/// The bounded (non-unbounded) faces are the certified `D_p \ Gamma_p` cells.
pub fn certify_arc_arrangement(
    projection: &ChartProjection,
) -> Result<ArcArrangement, ArrangementRefusal> {
    let arrangement = build(projection)?;
    if !arrangement.euler.satisfied {
        return Err(ArrangementRefusal::ArrangementUncertified);
    }
    let faces_certified = arrangement
        .faces
        .iter()
        .filter(|face| !face.unbounded)
        .count();
    Ok(ArcArrangement {
        arrangement,
        faces_certified,
        euler_satisfied: true,
    })
}
