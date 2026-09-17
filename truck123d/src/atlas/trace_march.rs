//! LP-ADM-2H-TRACE-PROJECTION — the certified patch-to-`ChartProjection` trace
//! projection.
//!
//! Stage H of the LP-ADM-2 topology-first chain (addendum section 6, the CT-500
//! composition step). LP-ADM-2C landed the certified stitcher but recorded the
//! honest gap: the landed patch-level candidate SSI is a per-pair verdict plus a
//! fragment-COUNT proxy, so no geometric `PairFragment` reached the stitcher and
//! the real rows stitched zero components. This leaf is the missing projection:
//! it composes the landed certificates into a `ChartProjection` the landed
//! arrangement SSI (`arrangement::run_candidate_ssi`) can consume.
//!
//! # What is projected
//!
//! The contact system is the landed `chart_inclusion::ContactSystem`,
//! `F : R^3 -> R^2`, whose zero set is the one-dimensional contact curve in the
//! parameters `(x, y, t)`. The source projection plane is the operand patch
//! parameters `(x, y)` (spec section 10: the projection from the parameter space
//! to the source coordinates is non-expansive, so the certified 3-D bound
//! carries through the projection unchanged). This leaf:
//!
//! * runs the landed CT-402c projection coverage (`coverage::cover_projection`)
//!   over the pair's common parameter box — a non-total coverage refuses typed
//!   and NO partial trace is fabricated (pre-made judgement 6);
//! * marches each connected chain of certified C1 charts into a
//!   [`ProjectedTrace`] polyline: a chart's marching-coordinate interval is
//!   sampled deterministically, the graph coordinates are the Krawczyk box
//!   midpoints, and the trace's `half_width` is the certified graph/Krawczyk
//!   box bound carried through the projection with outward rounding. A chart
//!   whose certificate does not bound the emitted vertex is impossible here: the
//!   emitted vertex is the certificate's own box (pre-made judgement 3);
//! * assembles the [`ChartProjection`] over the pair's projection rectangle;
//! * runs the landed [`run_candidate_ssi`] over `(marched contact trace, source
//!   patch-boundary trace)` pairs. The certified crossings of the contact curve
//!   with the patch boundary are the patch-seam events the stitcher needs; the
//!   resulting 2B [`PairFragment`] is the real geometric fragment 2C consumes.
//!
//! # Certified endpoint provenance
//!
//! A trace endpoint whose chart box touches the common parameter box's boundary
//! carries [`FragmentEndpoint::on_seam`] with a deterministic, content-derived
//! [`SeamIdentity`] (operand tag, the two patch indices sharing the edge, and
//! the shared parameter edge) supplied by the caller through a [`SeamTable`].
//! Fragments from DIFFERENT candidate pairs certify-join across that boundary
//! ONLY through this identity (2C's `certified_incidence`); a pair-local closed
//! component's endpoints carry `on_curve` with the component's own certified
//! curve identity, so it self-closes; a trace endpoint on no certified face is
//! `bare` and joins nothing.
//!
//! # Determinism
//!
//! Charted boxes chain by marching-coordinate interval adjacency in canonical
//! `(interval, box id)` order; components are numbered by their smallest
//! member; the marched trace identity is the component's first chart id; the
//! assembled graph carries 2C's content fingerprint. Identical input gives
//! identical output (pre-made judgement 5).
//!
//! # Scope
//!
//! This is composition, not new SSI theory (pre-made judgement 1): every
//! geometric fact comes from a landed certificate. The module is additive and
//! inert; nothing runs outside the `LOOK_TRACE` census. The CT-500 registration
//! edit (`atlas/mod.rs`) declares the composed leaves so the production crate
//! can reach them.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::atlas::arrangement::{
    ArrEdge, ArrangementRefusal, CandidateSsiRecord, ChartProjection, Enclosure, FragmentEndpoint,
    IntersectionGraph, PairFragment, PairSsiVerdict, Point2, ProjectedTrace, StitchFragment,
    StitchRefusal, run_candidate_ssi, stitch,
};
use crate::atlas::chart_inclusion::{
    ChartCertificate, ContactBox, ContactSystem, Interval, certify_chart,
};
use crate::atlas::contract::{next_down, next_up};
use crate::atlas::coverage::{
    CoverageBox, CoverageConfig, CoverageCounts, ProjectionRefusal, cover_projection,
};

/// The two source projection axes `(u, v)`: the operand patch parameters.
pub const PROJECTION_AXES: [usize; 2] = [0, 1];

/// The canonical identity of the source patch-boundary trace.
pub const BOUNDARY_TRACE_ID: u64 = 0x424F_554E_4441_5259;

/// The marching configuration: the CT-402c coverage floor plus the
/// deterministic number of sub-intervals one certified chart is marched into.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MarchConfig {
    /// The CT-402c coverage configuration (the MIN_BOX floor).
    pub coverage: CoverageConfig,
    /// The number of marching sub-intervals per certified chart. Must be at
    /// least one; a chart with `n` sub-intervals emits `n + 1` samples.
    pub march_steps: usize,
}

impl MarchConfig {
    /// Builds a marching configuration with the given MIN_BOX floor and step
    /// count.
    pub fn new(min_width: f64, march_steps: usize) -> Self {
        MarchConfig {
            coverage: CoverageConfig::new(min_width),
            march_steps,
        }
    }
}

/// A face of the common parameter box: an axis and a low/high side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BoundaryFace {
    /// The parameter axis (`0 = x`, `1 = y`, `2 = t`).
    pub axis: usize,
    /// The side: `0` low, `1` high.
    pub side: u8,
}

/// The deterministic, content-derived identity of a certified patch seam: the
/// operand tag, the two patch indices that share the edge, and the shared
/// parameter edge index. The stitcher compares the derived [`SeamIdentity::id`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SeamIdentity {
    /// The operand tag.
    pub operand: u64,
    /// The patch index the trace lies on.
    pub patch: u64,
    /// The adjacent patch index sharing the boundary edge.
    pub neighbor: u64,
    /// The shared parameter edge index.
    pub edge: u64,
}

impl SeamIdentity {
    /// Builds a certified seam identity.
    pub fn new(operand: u64, patch: u64, neighbor: u64, edge: u64) -> Self {
        SeamIdentity {
            operand,
            patch,
            neighbor,
            edge,
        }
    }

    /// The deterministic content-derived seam id the stitcher compares.
    pub fn id(self) -> u64 {
        let mut bytes = Vec::with_capacity(32);
        for value in [self.operand, self.patch, self.neighbor, self.edge] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        fnv1a64(&bytes)
    }
}

/// The caller-supplied map from a common-parameter-box boundary face to the
/// certified seam identity of the shared patch edge. A face with no entry emits
/// a `bare` endpoint, never a guessed seam.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SeamTable {
    faces: Vec<(BoundaryFace, SeamIdentity)>,
}

impl SeamTable {
    /// An empty seam table.
    pub fn new() -> Self {
        SeamTable { faces: Vec::new() }
    }

    /// Records the certified seam identity of a boundary face. The last
    /// insertion for a face wins; lookup is canonical.
    pub fn insert(&mut self, face: BoundaryFace, seam: SeamIdentity) {
        self.faces.retain(|(existing, _)| *existing != face);
        self.faces.push((face, seam));
        self.faces.sort_by_key(|(face, _)| *face);
    }

    /// The certified seam identity of a boundary face, if recorded.
    pub fn lookup(&self, face: BoundaryFace) -> Option<SeamIdentity> {
        self.faces
            .iter()
            .find(|(existing, _)| *existing == face)
            .map(|(_, seam)| *seam)
    }

    /// The content-derived seam id of a boundary face, if recorded.
    pub fn seam_id(&self, face: BoundaryFace) -> Option<u64> {
        self.lookup(face).map(SeamIdentity::id)
    }
}

/// Why the trace projection refused.
#[derive(Debug, Clone, PartialEq)]
pub enum MarchRefusal {
    /// The CT-402c projection coverage refused: no partial trace is fabricated
    /// from a refused coverage (pre-made judgement 6).
    Coverage(ProjectionRefusal),
    /// No certified C1 chart leaf covers the contact curve.
    NoChart,
    /// The certified charts select different marching coordinates, so the
    /// source-plane projection is ill-defined. The march refuses rather than
    /// guessing (house rule).
    MixedMarching,
    /// A certified chart's marching interval is malformed (non-finite or
    /// inverted).
    MalformedChart,
    /// The marched projection is degenerate: every emitted vertex coincides, so
    /// the contact curve does not vary in the source plane.
    DegenerateProjection,
    /// The landed arrangement SSI refused the candidate pair.
    Arrangement(ArrangementRefusal),
    /// The landed certified stitcher refused.
    Stitch(StitchRefusal),
}

impl MarchRefusal {
    /// The stable machine slug of this refusal.
    pub fn code(&self) -> &'static str {
        match self {
            MarchRefusal::Coverage(_) => "projection_incomplete",
            MarchRefusal::NoChart => "no_chart",
            MarchRefusal::MixedMarching => "mixed_marching",
            MarchRefusal::MalformedChart => "malformed_chart",
            MarchRefusal::DegenerateProjection => "degenerate_projection",
            MarchRefusal::Arrangement(_) => "arrangement_uncertified",
            MarchRefusal::Stitch(_) => "stitch_refused",
        }
    }
}

/// One marched certified trace plus its certified endpoint provenance.
#[derive(Debug, Clone, PartialEq)]
pub struct MarchedTrace {
    /// The projected polyline with its certified tube.
    pub trace: ProjectedTrace,
    /// The certified evidence at the trace's start port.
    pub start: FragmentEndpoint,
    /// The certified evidence at the trace's end port.
    pub end: FragmentEndpoint,
    /// The marching coordinate axis (`0..3`) of the chart chain.
    pub marching: usize,
    /// The certified marching-coordinate interval the trace spans. This is the
    /// parametric interval a cross-leaf join carries as its incidence evidence.
    pub parameter: [f64; 2],
}

/// The certified projection of one contact system's coverage into the source
/// plane: the marched traces and the assembled chart projection.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceProjection {
    /// The assembled projection the landed arrangement SSI consumes.
    pub projection: ChartProjection,
    /// The marched traces with their endpoint provenance, in canonical order.
    pub traces: Vec<MarchedTrace>,
    /// The CT-402c leaf-class histogram the coverage produced.
    pub counts: CoverageCounts,
}

/// One candidate patch pair's certified projection SSI: the landed per-pair
/// records (each carrying a real `PairFragment`), the certified stitcher
/// fragments with endpoint provenance, and the coverage histogram.
#[derive(Debug, Clone, PartialEq)]
pub struct PairSsi {
    /// The landed per-pair SSI records, in canonical trace order.
    pub records: Vec<CandidateSsiRecord>,
    /// The stitcher-ready fragments (real 2B geometry plus provenance).
    pub fragments: Vec<StitchFragment>,
    /// The CT-402c leaf-class histogram of the pair's coverage.
    pub counts: CoverageCounts,
    /// The marched contact-trace count.
    pub traces: usize,
    /// The marched traces (with their certified marching intervals), in
    /// canonical trace order. `records[i]` and `marched[i]` correspond.
    pub marched: Vec<MarchedTrace>,
}

/// Marches the certified C1 charts of a total projection coverage into
/// [`ProjectedTrace`] polylines.
///
/// A non-total coverage refuses [`MarchRefusal::Coverage`] and no trace is
/// emitted. The charts must share one marching coordinate; otherwise the source
/// projection is ill-defined and the march refuses
/// [`MarchRefusal::MixedMarching`].
pub fn march_projection(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<TraceProjection, MarchRefusal> {
    march_projection_with_boundary(system, seed, root, root, config, seams)
}

/// Marches the certified C1 charts of a total projection coverage into
/// [`ProjectedTrace`] polylines, with the endpoint seam provenance taken against
/// an enclosing `provenance_root`.
///
/// The coverage is built over `root` (the working box). Endpoint provenance is
/// resolved against `provenance_root`: a leaf of a larger pair box passes the
/// enclosing pair root so only the pair's outer faces can be certified seams,
/// while internal leaf faces stay bare for the pair-level parametric incidence
/// (LP-ADM-2I r2). `march_projection` is the `provenance_root == root` case.
pub fn march_projection_with_boundary(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    provenance_root: ContactBox,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<TraceProjection, MarchRefusal> {
    if config.march_steps == 0 {
        return Err(MarchRefusal::MalformedChart);
    }
    let coverage =
        cover_projection(system, seed, root, config.coverage).map_err(MarchRefusal::Coverage)?;
    let charts: Vec<&CoverageBox> = coverage.charts().collect();
    if charts.is_empty() {
        return Err(MarchRefusal::NoChart);
    }

    // One marching coordinate for the whole projection: the source plane is
    // fixed, so a chart that marches along a different axis cannot be projected
    // into it without guessing.
    let marching = charts[0]
        .certificate()
        .ok_or(MarchRefusal::MalformedChart)?
        .marching;
    for chart in &charts {
        let certificate = chart.certificate().ok_or(MarchRefusal::MalformedChart)?;
        if certificate.marching != marching {
            return Err(MarchRefusal::MixedMarching);
        }
        let interval = certificate.domain[marching];
        if !interval[0].is_finite() || !interval[1].is_finite() || interval[0] > interval[1] {
            return Err(MarchRefusal::MalformedChart);
        }
    }

    // Chain the charts by marching-coordinate interval adjacency in canonical
    // (interval, box id) order. Consecutive unioning is sufficient: the sort is
    // by interval start, so an overlap can only skip an intermediate chart when
    // the intermediate chart already overlaps both (house rule).
    let count = charts.len();
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|&left, &right| compare_charts(charts[left], charts[right], marching));
    let mut parent: Vec<usize> = (0..count).collect();
    for window in order.windows(2) {
        let (left, right) = (window[0], window[1]);
        let a = charts[left].certificate().expect("chart certificate");
        let b = charts[right].certificate().expect("chart certificate");
        if intervals_touch(a.domain[marching], b.domain[marching])
            && boxes_touch(projected_box(a), projected_box(b))
        {
            uf_union(&mut parent, left, right);
        }
    }

    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); count];
    for index in 0..count {
        let root_index = uf_find(&mut parent, index);
        buckets[root_index].push(index);
    }

    let mut traces: Vec<MarchedTrace> = Vec::new();
    for bucket in buckets.into_iter().filter(|bucket| !bucket.is_empty()) {
        traces.push(build_trace(
            system,
            &bucket,
            &charts,
            provenance_root,
            marching,
            config.march_steps,
            seams,
        )?);
    }
    if traces.is_empty() {
        return Err(MarchRefusal::NoChart);
    }
    if traces
        .iter()
        .all(|marched| degenerate(&marched.trace.vertices))
    {
        return Err(MarchRefusal::DegenerateProjection);
    }

    let projection = ChartProjection {
        lo: [root[PROJECTION_AXES[0]][0], root[PROJECTION_AXES[1]][0]],
        hi: [root[PROJECTION_AXES[0]][1], root[PROJECTION_AXES[1]][1]],
        traces: traces.iter().map(|marched| marched.trace.clone()).collect(),
    };
    Ok(TraceProjection {
        projection,
        traces,
        counts: coverage.counts(),
    })
}

/// Builds the source patch-boundary trace: the closed rectangle of the pair's
/// projection rectangle. The landed SSI pairs each marched contact trace with
/// it to certify the patch-seam crossings.
pub fn patch_boundary(root: ContactBox) -> ProjectedTrace {
    let lo = [root[PROJECTION_AXES[0]][0], root[PROJECTION_AXES[1]][0]];
    let hi = [root[PROJECTION_AXES[0]][1], root[PROJECTION_AXES[1]][1]];
    ProjectedTrace::new(
        BOUNDARY_TRACE_ID,
        vec![
            [lo[0], lo[1]],
            [hi[0], lo[1]],
            [hi[0], hi[1]],
            [lo[0], hi[1]],
        ],
        true,
        0.0,
    )
}

/// Projects one candidate patch pair and runs the landed SSI over its marched
/// contact traces against the source patch boundary, attaching certified
/// endpoint provenance to each real fragment.
pub fn project_pair(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairSsi, MarchRefusal> {
    let projection = march_projection(system, seed, root, config, seams)?;
    let boundary = patch_boundary(root);
    assemble_pair(projection, boundary)
}

/// Projects one leaf box of a candidate patch pair: the coverage is built over
/// `leaf_root` and the boundary SSI runs against the leaf rectangle, while the
/// endpoint seam provenance is resolved against the enclosing `pair_root` (so an
/// internal leaf face stays `bare` and is available to the pair-level
/// cross-leaf parametric incidence, LP-ADM-2I r2). The landed 2H
/// [`project_pair`] is the `leaf_root == pair_root` case.
pub fn project_leaf(
    system: &impl ContactSystem,
    seed: [f64; 3],
    leaf_root: ContactBox,
    pair_root: ContactBox,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<PairSsi, MarchRefusal> {
    let projection =
        march_projection_with_boundary(system, seed, leaf_root, pair_root, config, seams)?;
    let boundary = patch_boundary(leaf_root);
    assemble_pair(projection, boundary)
}

/// Assembles the landed per-pair SSI over a marched projection and its boundary
/// trace.
pub(crate) fn assemble_pair(
    projection: TraceProjection,
    boundary: ProjectedTrace,
) -> Result<PairSsi, MarchRefusal> {
    let mut pairs: Vec<(ProjectedTrace, ProjectedTrace)> =
        Vec::with_capacity(projection.traces.len());
    for marched in &projection.traces {
        pairs.push((marched.trace.clone(), boundary.clone()));
    }
    let records = run_candidate_ssi(&pairs);

    let mut fragments: Vec<StitchFragment> = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let marched = &projection.traces[index];
        match &record.verdict {
            PairSsiVerdict::TransversalIntersection { .. } => {
                if let Some(fragment) =
                    StitchFragment::from_record(record, marched.start, marched.end)
                {
                    fragments.push(fragment);
                }
            }
            PairSsiVerdict::Disjoint => {
                // A pair-local closed component never meets the boundary: its
                // own certified segments are the fragment and its on_curve
                // endpoints self-close it.
                if marched.trace.closed {
                    fragments.push(self_closing_fragment(marched));
                }
            }
            PairSsiVerdict::Refused(refusal) => {
                return Err(MarchRefusal::Arrangement(*refusal));
            }
        }
    }
    let traces = projection.traces.len();
    Ok(PairSsi {
        records,
        fragments,
        counts: projection.counts,
        traces,
        marched: projection.traces,
    })
}

/// Stitches the certified fragments of a set of candidate pairs into the
/// intersection graph `G_Gamma` through 2C's certified incidence rule.
pub fn stitch_pairs(pairs: &[PairSsi]) -> Result<IntersectionGraph, MarchRefusal> {
    let mut fragments: Vec<StitchFragment> = Vec::new();
    for pair in pairs {
        fragments.extend(pair.fragments.iter().cloned());
    }
    stitch(&fragments).map_err(MarchRefusal::Stitch)
}

/// The per-pair march census: the coverage leaf histogram, the marched trace
/// and stitched component counts, and the march wall time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarchCensus {
    /// Certified C1 chart leaves.
    pub charted: usize,
    /// Certified C0 exclusion leaves.
    pub excluded: usize,
    /// Certified isolated junction leaves.
    pub junction: usize,
    /// `ProjectionIncomplete` refusal leaves.
    pub refused: usize,
    /// The marched contact-trace count.
    pub traces: usize,
    /// The certified stitched fragment count.
    pub fragments: usize,
    /// The stitched component count.
    pub components: usize,
    /// The closed-loop component count.
    pub closed_loops: usize,
    /// The deterministic content fingerprint of the stitched graph.
    pub fingerprint: u64,
    /// The march wall time in microseconds (measurement only).
    pub march_micros: u64,
}

/// Runs the projection and the stitcher over one candidate pair and records the
/// census. A typed refusal propagates unchanged.
pub fn march_census(
    system: &impl ContactSystem,
    seed: [f64; 3],
    root: ContactBox,
    config: MarchConfig,
    seams: &SeamTable,
) -> Result<MarchCensus, MarchRefusal> {
    let started = Instant::now();
    let pair = project_pair(system, seed, root, config, seams)?;
    let graph = stitch_pairs(std::slice::from_ref(&pair))?;
    let census = graph.census();
    Ok(MarchCensus {
        charted: pair.counts.chart,
        excluded: pair.counts.excluded,
        junction: pair.counts.junction,
        refused: pair.counts.refused,
        traces: pair.traces,
        fragments: census.fragments,
        components: census.components,
        closed_loops: census.closed_loops,
        fingerprint: census.fingerprint,
        march_micros: started.elapsed().as_micros() as u64,
    })
}

// ---------------------------------------------------------------------------
// Marching internals.
// ---------------------------------------------------------------------------

/// The canonical chart order: ascending marching interval start, then ascending
/// interval end, then ascending box id.
fn compare_charts(left: &CoverageBox, right: &CoverageBox, marching: usize) -> std::cmp::Ordering {
    let a = left.certificate().expect("chart certificate");
    let b = right.certificate().expect("chart certificate");
    a.domain[marching][0]
        .total_cmp(&b.domain[marching][0])
        .then_with(|| a.domain[marching][1].total_cmp(&b.domain[marching][1]))
        .then_with(|| left.id.cmp(&right.id))
}

/// Builds one marched trace from a connected chain of certified charts.
fn build_trace(
    system: &impl ContactSystem,
    members: &[usize],
    charts: &[&CoverageBox],
    root: ContactBox,
    marching: usize,
    steps: usize,
    seams: &SeamTable,
) -> Result<MarchedTrace, MarchRefusal> {
    let mut order = members.to_vec();
    order.sort_by(|&left, &right| compare_charts(charts[left], charts[right], marching));

    let first = charts[order[0]]
        .certificate()
        .ok_or(MarchRefusal::MalformedChart)?;
    let last = charts[*order.last().expect("non-empty chain")]
        .certificate()
        .ok_or(MarchRefusal::MalformedChart)?;

    let mut vertices: Vec<Point2> = Vec::new();
    let mut half_width = 0.0_f64;
    for &index in &order {
        let chart = charts[index]
            .certificate()
            .ok_or(MarchRefusal::MalformedChart)?;
        let interval = chart.domain[marching];
        for step in 0..=steps {
            let fraction = step as f64 / steps as f64;
            let sample = interval[0] + (interval[1] - interval[0]) * fraction;
            let point = full_point(chart, sample);
            let projected = [point[PROJECTION_AXES[0]], point[PROJECTION_AXES[1]]];
            if vertices.last() != Some(&projected) {
                vertices.push(projected);
            }
        }
        // The certified tube radius is the graph-coordinate uncertainty carried
        // through the (non-expansive) projection. The marching coordinate is an
        // exact sample, so it contributes no perpendicular uncertainty.
        for axis in PROJECTION_AXES {
            if axis == marching {
                continue;
            }
            let graph = graph_position(chart, axis);
            let krawczyk = chart.krawczyk_box[graph];
            let center = midpoint(krawczyk);
            half_width = half_width.max((center - krawczyk[0]).max(krawczyk[1] - center));
        }
    }
    if vertices.len() < 2 {
        return Err(MarchRefusal::DegenerateProjection);
    }
    let half_width = next_up(half_width);
    let closed = close_points(vertices[0], *vertices.last().expect("non-empty"));
    let start_sample = first.domain[marching][0];
    let end_sample = last.domain[marching][1];
    let mut start = endpoint(system, first, start_sample, root, seams, true);
    let mut end = endpoint(system, last, end_sample, root, seams, false);
    if closed {
        // A pair-local closed component carries no boundary face: its two ports
        // share the component's own certified curve identity so the stitcher
        // self-closes it through 2C's within-pair parametric incidence.
        let curve = charts[order[0]].id;
        start = FragmentEndpoint::on_curve(start.enclosure, curve, [0.0, 1.0]);
        end = FragmentEndpoint::on_curve(end.enclosure, curve, [0.0, 1.0]);
    }
    let id = charts[order[0]].id;
    let trace = ProjectedTrace::new(id, vertices, closed, half_width);
    Ok(MarchedTrace {
        trace,
        start,
        end,
        marching,
        parameter: [start_sample, end_sample],
    })
}

/// The full 3-D nominal point of a chart sample: the marching coordinate is the
/// sample, each graph coordinate is its Krawczyk box midpoint.
fn full_point(chart: &ChartCertificate, sample: f64) -> [f64; 3] {
    let mut point = [0.0_f64; 3];
    for axis in 0..3 {
        point[axis] = if axis == chart.marching {
            sample
        } else {
            midpoint(chart.krawczyk_box[graph_position(chart, axis)])
        };
    }
    point
}

/// The certified 2-D endpoint enclosure in the source plane: each graph axis is
/// its certified Krawczyk interval (tightened at the endpoint when a local
/// certificate exists), each marching axis is the exact sample. The projection
/// is non-expansive, so this bounds the projected endpoint.
fn endpoint_enclosure(
    chart: &ChartCertificate,
    sample: f64,
    tight: Option<[Interval; 2]>,
) -> Enclosure {
    let mut enclosure = [[0.0_f64; 2]; 2];
    for (slot, axis) in PROJECTION_AXES.iter().enumerate() {
        enclosure[slot] = if *axis == chart.marching {
            [sample, sample]
        } else {
            let position = graph_position(chart, *axis);
            match tight {
                Some(box_) => box_[position],
                None => chart.krawczyk_box[position],
            }
        };
        enclosure[slot] = [next_down(enclosure[slot][0]), next_up(enclosure[slot][1])];
    }
    enclosure
}

/// A locally tightened Krawczyk enclosure of the graph at one marching sample:
/// the chart's graph box re-certified over the degenerate marching interval. The
/// result is used only when it keeps the chart's marching coordinate; otherwise
/// the caller falls back to the chart's own (coarser) certified box.
fn endpoint_krawczyk(
    system: &impl ContactSystem,
    chart: &ChartCertificate,
    sample: f64,
) -> Option<[Interval; 2]> {
    let mut domain = chart.domain;
    domain[chart.marching] = [sample, sample];
    let seed = full_point(chart, sample);
    match certify_chart(system, seed, domain) {
        Ok(certificate) if certificate.marching == chart.marching => Some(certificate.krawczyk_box),
        _ => None,
    }
}

/// The certified endpoint provenance of a chart sample: `on_seam` when the
/// chart box touches a boundary face with a recorded seam, `bare` otherwise.
fn endpoint(
    system: &impl ContactSystem,
    chart: &ChartCertificate,
    sample: f64,
    root: ContactBox,
    seams: &SeamTable,
    start: bool,
) -> FragmentEndpoint {
    let tight = endpoint_krawczyk(system, chart, sample);
    let enclosure = endpoint_enclosure(chart, sample, tight);
    match endpoint_face(chart, sample, root, start) {
        Some(face) => match seams.seam_id(face) {
            Some(seam) => FragmentEndpoint::on_seam(enclosure, seam),
            None => FragmentEndpoint::bare(enclosure),
        },
        None => FragmentEndpoint::bare(enclosure),
    }
}

/// The boundary face a chart endpoint touches, if any. The marching axis is
/// touched exactly when the chart's interval reaches the root edge; a graph
/// axis is touched when the certified Krawczyk box reaches the root edge.
fn endpoint_face(
    chart: &ChartCertificate,
    sample: f64,
    root: ContactBox,
    start: bool,
) -> Option<BoundaryFace> {
    let marching = chart.marching;
    let root_edge = if start {
        root[marching][0]
    } else {
        root[marching][1]
    };
    if sample == root_edge {
        return Some(BoundaryFace {
            axis: marching,
            side: u8::from(!start),
        });
    }
    for axis in PROJECTION_AXES {
        if axis == marching {
            continue;
        }
        let krawczyk = chart.krawczyk_box[graph_position(chart, axis)];
        if start && krawczyk[0] <= root[axis][0] {
            return Some(BoundaryFace { axis, side: 0 });
        }
        if !start && krawczyk[1] >= root[axis][1] {
            return Some(BoundaryFace { axis, side: 1 });
        }
    }
    None
}

/// Wraps a closed marched trace's own certified segments as a self-closing
/// stitcher fragment.
fn self_closing_fragment(marched: &MarchedTrace) -> StitchFragment {
    let trace = &marched.trace;
    let edges: Vec<ArrEdge> = (0..trace.vertices.len())
        .map(|index| ArrEdge {
            from: index,
            to: (index + 1) % trace.vertices.len(),
            trace: trace.id,
            segment: index,
        })
        .collect();
    let fragment = PairFragment {
        crossings: Vec::new(),
        edges,
        vertices: trace.vertices.clone(),
        fingerprint: 0,
    };
    StitchFragment {
        fragment,
        start: marched.start,
        end: marched.end,
    }
}

/// The graph-axis slot (`0` or `1`) of a non-marching axis.
fn graph_position(chart: &ChartCertificate, axis: usize) -> usize {
    if chart.graph_axes[0] == axis { 0 } else { 1 }
}

/// The source-plane box a chart's certified geometry occupies.
fn projected_box(chart: &ChartCertificate) -> [Interval; 2] {
    let mut box_ = [[0.0_f64; 2]; 2];
    for (slot, axis) in PROJECTION_AXES.iter().enumerate() {
        box_[slot] = if *axis == chart.marching {
            chart.domain[*axis]
        } else {
            chart.krawczyk_box[graph_position(chart, *axis)]
        };
    }
    box_
}

fn intervals_touch(a: Interval, b: Interval) -> bool {
    a[0] <= b[1] && b[0] <= a[1]
}

fn boxes_touch(a: [Interval; 2], b: [Interval; 2]) -> bool {
    (0..2).all(|axis| intervals_touch(a[axis], b[axis]))
}

fn midpoint(interval: Interval) -> f64 {
    0.5 * interval[0] + 0.5 * interval[1]
}

fn close_points(a: Point2, b: Point2) -> bool {
    const POINT_TOL: f64 = 1.0e-9;
    (a[0] - b[0]).abs() <= POINT_TOL && (a[1] - b[1]).abs() <= POINT_TOL
}

fn degenerate(vertices: &[Point2]) -> bool {
    let Some(first) = vertices.first() else {
        return true;
    };
    vertices.iter().all(|point| close_points(*point, *first))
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

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}
