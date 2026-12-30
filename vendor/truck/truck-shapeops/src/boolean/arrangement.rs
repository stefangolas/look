//! TT-4 — the certified face arrangement: the adopted engine.
//!
//! # E0 provenance
//!
//! This module is the production home of the oracle-side arrangement
//! machinery named by TT-4:
//!
//! * the [`build`] planar arrangement (projected traces with certified tubes
//!   to faces and the Euler check), moved from
//!   `truck123d/src/atlas/arrangement.rs::build` with its private geometry
//!   helpers unaltered;
//! * [`trace_tube`] (the tube flux bound), moved from
//!   `truck123d/src/atlas/trace_tube.rs` with every body unaltered;
//! * [`trace_march`] (the projected trace marcher), whose coverage-derived
//!   input is replaced at the seam by the landed
//!   [`CertifiedTraceChain`](super::nary::CertifiedTraceChain) /
//!   [`GraphCell`](super::nary::GraphCell) data, as the packet requires;
//! * [`partition`] — the A2 driver: a finite, closed-cell cover of one face
//!   pair's `[0, 1]^4` domain with exactly one [`LeafKind`] per leaf, every
//!   Graph leaf admitted by `check_graph`, every Exclude leaf admitted by
//!   `check_exclude`, and the whole cover admitted by `check_partition`.
//!
//! The oracle keeps its differential value: the atlas modules retain their
//! originals for everything that did not move (the SSI stitch, the cut
//! complex, the coverage input). The types that crossed the crate seam carry
//! local freezes of the two tiny atlas support types they used
//! ([`TraceSpanResidual`] and the interval helpers); no geometry, tolerance or
//! acceptance decision was changed by the move.
//!
//! # Projection boundary (A3)
//!
//! Cells are certified in the PAIR domain. The face-domain projection claims
//! belong to A3 and are deliberately not made here; [`build_face`] records the
//! face-domain outcome it can certify (Euler and the union measure) without
//! asserting a projection theorem.

#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

use std::collections::VecDeque;

/// The next representable `f64` above `x` (the atlas contract's outward
/// rounding, frozen here so the moved bodies do not borrow the oracle crate).
pub fn next_up(x: f64) -> f64 {
    x.next_up()
}

/// The next representable `f64` below `x`.
pub fn next_down(x: f64) -> f64 {
    x.next_down()
}

/// A frozen local mirror of the atlas contract's trace-span residual: the
/// refined support interval, its deterministic identity and its trace.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceSpanResidual {
    /// The refined support interval `[lo, hi]`, `lo <= hi`.
    pub phi: [f64; 2],
    /// Deterministic identity of this residual.
    pub canonical_id: u64,
    /// The trace this span belongs to.
    pub trace: u64,
}

impl TraceSpanResidual {
    /// Builds a trace-span residual over `[lo, hi]`.
    pub fn new(lo: f64, hi: f64, canonical_id: u64, trace: u64) -> Self {
        TraceSpanResidual {
            phi: [lo, hi],
            canonical_id,
            trace,
        }
    }
}

/// The frozen refusal vocabulary the moved arrangement maps onto. Only the
/// two variants the arrangement used are carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasRefusal {
    /// Trace adjacency (or crossing transversality) is uncertified.
    TraceAdjacencyUncertified,
    /// The arrangement itself is uncertified.
    ArrangementUncertified,
}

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, PartialEq)]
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
            let (Some(&a), Some(&b)) = (
                vertices.get(index),
                vertices.get((index + 1) % vertices.len()),
            ) else {
                continue;
            };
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
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, PartialEq)]
pub struct ArrVertex {
    /// The projected point.
    pub point: Point2,
}

/// An arrangement edge: a maximal trace piece between two vertices.
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq)]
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

/// `(vertices, edges, faces, components, satisfied)` Euler summary row.
pub type EulerTable = (usize, usize, usize, usize, bool);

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
    pub fn euler_table(&self) -> EulerTable {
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
            let (Some(&a), Some(&b)) = (
                trace.vertices.get(seg_index),
                trace.vertices.get((seg_index + 1) % trace.vertices.len()),
            ) else {
                continue;
            };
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
    for (i, first) in segments.iter().enumerate() {
        for (offset, second) in segments.iter().skip(i + 1).enumerate() {
            let j = i + 1 + offset;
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
        match found.and_then(|index| groups.get_mut(index)) {
            Some(group) => {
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
        if let [i0, i1] = group.segments.as_slice() {
            if let (Some(first), Some(second)) = (segments.get(*i0), segments.get(*i1)) {
                if first.trace_index == second.trace_index {
                    return Err(ArrangementRefusal::Junction);
                }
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
    // The local freeze of the CT-400 rank margin: the two unit-normal rows form
    // the Gram `[[1, cos], [cos, 1]]`; the outward-rounded Gershgorin bound
    // `lambda_min >= min(diag) - |cos|` certifies transversality when positive.
    let diagonal_first = iv_add(
        iv_mul(iv(normal_first[0]), iv(normal_first[0])),
        iv_mul(iv(normal_first[1]), iv(normal_first[1])),
    );
    let diagonal_second = iv_add(
        iv_mul(iv(normal_second[0]), iv(normal_second[0])),
        iv_mul(iv(normal_second[1]), iv(normal_second[1])),
    );
    let off = iv_add(
        iv_mul(iv(normal_first[0]), iv(normal_second[0])),
        iv_mul(iv(normal_first[1]), iv(normal_second[1])),
    );
    let radius = off[0].abs().max(off[1].abs());
    let lower = diagonal_first[0].min(diagonal_second[0]) - radius;
    lower > 0.0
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

fn canonical_points(points: &mut [Point2], tolerance: f64) -> Vec<Point2> {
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
            let &[(_, from), (_, to)] = window else {
                continue;
            };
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
        if let Some(slot) = outgoing.get_mut(half_edge.from) {
            slot.push(index);
        }
    }
    for list in &mut outgoing {
        list.sort_by(|left, right| {
            let angle_left = half_edges
                .get(*left)
                .map_or(0.0, |edge| half_edge_angle(edge, points));
            let angle_right = half_edges
                .get(*right)
                .map_or(0.0, |edge| half_edge_angle(edge, points));
            angle_left
                .partial_cmp(&angle_right)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(left.cmp(right))
        });
    }

    // `next(h)` is the clockwise neighbour of `twin(h)` at its tail: the face
    // lies to the left of every half-edge.
    for half_edge in &mut half_edges {
        let Some(list) = outgoing.get(half_edge.to) else {
            continue;
        };
        let position = list
            .iter()
            .position(|&candidate| candidate == half_edge.twin)
            .unwrap_or(0);
        let previous = if position == 0 {
            list.len() - 1
        } else {
            position - 1
        };
        half_edge.next = list.get(previous).copied().unwrap_or(usize::MAX);
    }

    let mut visited = vec![false; half_edges.len()];
    let mut cycles = Vec::new();
    while let Some(start) = visited.iter().position(|&flag| !flag) {
        let mut cycle = Vec::new();
        let mut current = start;
        while let Some(slot) = visited.get_mut(current) {
            *slot = true;
            let Some(edge) = half_edges.get(current) else {
                break;
            };
            cycle.push(edge.from);
            current = edge.next;
            if current == start {
                break;
            }
        }
        cycles.push(cycle);
    }
    cycles
}

fn half_edge_angle(half_edge: &HalfEdge, points: &[Point2]) -> f64 {
    let (Some(&from), Some(&to)) = (points.get(half_edge.from), points.get(half_edge.to)) else {
        return 0.0;
    };
    (to[1] - from[1]).atan2(to[0] - from[0])
}

fn polygon_area(cycle: &[usize], points: &[Point2]) -> f64 {
    let mut area = 0.0;
    let count = cycle.len();
    for index in 0..count {
        let (Some(&current), Some(&next)) = (
            cycle.get(index).and_then(|&v| points.get(v)),
            cycle.get((index + 1) % count).and_then(|&v| points.get(v)),
        ) else {
            continue;
        };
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
            let polygon: Vec<Point2> = other
                .vertices
                .iter()
                .filter_map(|&v| points.get(v).copied())
                .collect();
            if point_in_polygon(representative, &polygon) {
                match container {
                    Some(current)
                        if infos.get(current).is_some_and(|cur| cur.area <= other.area) => {}
                    _ => container = Some(other_index),
                }
            }
        }
        match container {
            Some(face_index) => {
                if let Some(slot) = holes.get_mut(face_index) {
                    slot.push(index);
                }
            }
            None => unbounded_cycles.push(index),
        }
    }

    // Process bounded faces in canonical order.
    let mut bounded: Vec<usize> = infos
        .iter()
        .enumerate()
        .filter_map(|(index, info)| info.ccw.then_some(index))
        .collect();
    bounded.sort_by_key(|&index| {
        infos
            .get(index)
            .and_then(|info| info.vertices.iter().copied().min())
            .unwrap_or(0)
    });

    let mut faces = Vec::new();
    for face_index in bounded {
        let Some(outer) = infos.get(face_index).map(|info| &info.vertices) else {
            continue;
        };
        let face_holes: Vec<Vec<usize>> = holes
            .get(face_index)
            .into_iter()
            .flatten()
            .filter_map(|&hole_index| infos.get(hole_index).map(|info| info.vertices.clone()))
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
        .filter_map(|&index| infos.get(index).map(|info| info.vertices.clone()))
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
        let Some(point) = points.get(index) else {
            continue;
        };
        sum[0] += point[0];
        sum[1] += point[1];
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
        let Some(&point) = points.get(index) else {
            continue;
        };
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
            let (Some(&a), Some(&b)) = (
                cycle.get(index).and_then(|&v| points.get(v)),
                cycle.get((index + 1) % count).and_then(|&v| points.get(v)),
            ) else {
                continue;
            };
            let edge = [iv_sub(iv(b[0]), iv(a[0])), iv_sub(iv(b[1]), iv(a[1]))];
            let offset = [iv_sub(iv(seed[0]), iv(a[0])), iv_sub(iv(seed[1]), iv(a[1]))];
            let cross = iv_sub(iv_mul(edge[0], offset[1]), iv_mul(edge[1], offset[0]));
            if cross[0].is_nan() || cross[0] <= 0.0 {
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
        let (Some(&a), Some(&b)) = (vertices.get(index), vertices.get((index + 1) % count)) else {
            continue;
        };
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
    for (index, &a) in polygon.iter().enumerate() {
        let Some(&b) = polygon.get(previous) else {
            previous = index;
            continue;
        };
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
        while let Some(&next) = parent.get(root) {
            if next == root {
                break;
            }
            root = next;
        }
        while let Some(&next) = parent.get(node) {
            if next == root {
                break;
            }
            if let Some(slot) = parent.get_mut(node) {
                *slot = root;
            }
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
            if let Some(slot) = parent.get_mut(drop) {
                *slot = keep;
            }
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
#[derive(Debug, Clone, PartialEq)]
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
    pub fn euler_table(&self) -> EulerTable {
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

/// CT-403C-TUBE-FLUX-BOUND: the E0-moved tube flux bound.
///
/// The two support types are local freezes of the atlas CT-403b vocabulary
/// (`TubeRadius`, `ChartApproximant`); every body below is the moved oracle
/// body, unaltered.
pub mod trace_tube {
    use super::{next_down, next_up};

    /// A frozen local mirror of the CT-403b certified tube radius field over a
    /// knot-free span.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct TubeRadius {
        /// The knot-free chart-parameter span `[lo, hi]`.
        pub span: [f64; 2],
        /// The range of the radius field over the span, `[min, max]`.
        pub interval: [f64; 2],
    }

    impl TubeRadius {
        /// The smallest certified radius over the span.
        pub fn min(self) -> f64 {
            self.interval[0]
        }

        /// The largest certified radius over the span.
        pub fn max(self) -> f64 {
            self.interval[1]
        }

        /// Whether the radius field range is the exact degenerate interval.
        pub fn is_exact_zero(self) -> bool {
            self.interval[0] == 0.0 && self.interval[1] == 0.0
        }

        /// Whether `radius` lies in the certified radius range.
        pub fn contains(self, radius: f64) -> bool {
            self.interval[0] <= radius && radius <= self.interval[1]
        }
    }

    /// A frozen local mirror of the CT-403b order-k Taylor approximant: the
    /// anchor, the span and the Taylor coefficient list.
    #[derive(Debug, Clone, PartialEq)]
    pub struct ChartApproximant<const ORDER: usize> {
        /// The chart's marching coordinate (`0 = x`, `1 = y`, `2 = t`).
        pub marching: usize,
        /// The identity of the spline segment this span lies in.
        pub segment: usize,
        /// The knot-free chart-parameter span `[lo, hi]`.
        pub span: [f64; 2],
        /// The sub-interval midpoint `m` at which the polynomial is anchored.
        pub midpoint: f64,
        /// The Taylor coefficients `c^{(j)}(m) / j!`.
        pub coefficients: [[f64; 3]; ORDER],
        /// The certified Euclidean curvature bound.
        pub curvature: f64,
        /// The certified tube radius field over the span.
        pub radius: TubeRadius,
    }

    /// The outward-rounded atlas interval sum, frozen locally.
    fn interval_add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        [(a[0] + b[0]).next_down(), (a[1] + b[1]).next_up()]
    }

    /// A closed interval `[lo, hi]`, `lo <= hi`.
    pub type Interval = [f64; 2];

    /// An interval triple: one interval per coordinate.
    pub type Vec3 = [Interval; 3];

    /// The rational upper bound `355/113 > pi`, so the geometric area factor stays
    /// an exact, outward-rounded f64 envelope.
    fn pi_upper() -> f64 {
        355.0 / 113.0
    }

    // ---------------------------------------------------------------------------
    // Refusals.
    // ---------------------------------------------------------------------------

    /// Why a tube flux bound could not be certified for a sub-interval.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum TubeFluxRefusal {
        /// The sub-interval span is non-finite or reversed.
        DegenerateSpan,
        /// An input enclosure carries a non-finite endpoint; nothing is certified.
        NonFiniteEnclosure,
        /// The radius envelope is negative or not a finite length.
        NegativeRadius,
        /// The selector diameter is outside `[0, 2]`.
        SelectorDiameterUncertified,
        /// The approximant has no derivative to build a surface element from.
        InsufficientOrder,
        /// The certified bound exceeds the caller's residual budget: the scheduler
        /// must subdivide or refuse, never silently absorb it.
        TubeBudgetExceeded {
            /// The certified bound `w_i`.
            bound: f64,
            /// The caller's residual budget.
            budget: f64,
        },
    }

    impl TubeFluxRefusal {
        /// The stable machine slug of this refusal.
        pub fn code(self) -> &'static str {
            match self {
                TubeFluxRefusal::DegenerateSpan => "degenerate_span",
                TubeFluxRefusal::NonFiniteEnclosure => "non_finite_enclosure",
                TubeFluxRefusal::NegativeRadius => "negative_radius",
                TubeFluxRefusal::SelectorDiameterUncertified => "selector_diameter_uncertified",
                TubeFluxRefusal::InsufficientOrder => "insufficient_order",
                TubeFluxRefusal::TubeBudgetExceeded { .. } => "tube_budget_exceeded",
            }
        }
    }

    // ---------------------------------------------------------------------------
    // The input model.
    // ---------------------------------------------------------------------------

    /// The certified outward-normal enclosure of a patch over one chart
    /// sub-interval (the CT-000 residual model's normal evidence).
    ///
    /// `normal` is the per-axis interval enclosure of the outward unit normal
    /// `n_hat`. It is the input to the flux-density enclosure; the module never
    /// re-derives the normal.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct NormalEnclosure {
        /// The per-axis enclosure of the outward unit normal.
        pub normal: Vec3,
    }

    impl NormalEnclosure {
        /// The degenerate enclosure `[n, n]` of a point normal.
        pub fn point(normal: [f64; 3]) -> NormalEnclosure {
            NormalEnclosure {
                normal: [
                    [normal[0], normal[0]],
                    [normal[1], normal[1]],
                    [normal[2], normal[2]],
                ],
            }
        }

        /// Whether every endpoint is finite.
        fn is_finite(self) -> bool {
            self.normal
                .iter()
                .all(|axis| axis[0].is_finite() && axis[1].is_finite())
        }
    }

    /// The certified surface element (arc-length density) along the tube over one
    /// chart sub-interval.
    ///
    /// `midpoint` is the nominal `|c_tilde'(m)|` at the sub-interval midpoint;
    /// `derivative` is a certified upper bound on `|c_tilde''|` over the span;
    /// `enclosure` is the resulting interval enclosure of `|c_tilde'(t)|`. The
    /// midpoint rule with the derivative remainder turns these into the certified
    /// arc-length upper bound.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct SurfaceElement {
        /// The nominal surface element `|c_tilde'(m)|` at the midpoint.
        pub midpoint: f64,
        /// A certified upper bound on `|c_tilde''|` over the span.
        pub derivative: f64,
        /// The certified enclosure of `|c_tilde'(t)|` over the span.
        pub enclosure: Interval,
    }

    impl SurfaceElement {
        /// The degenerate zero surface element (no certified length).
        pub fn zero() -> SurfaceElement {
            SurfaceElement {
                midpoint: 0.0,
                derivative: 0.0,
                enclosure: [0.0, 0.0],
            }
        }

        /// Whether the surface element is the exact degenerate `[0, 0]`.
        pub fn is_exact_zero(self) -> bool {
            self.midpoint == 0.0 && self.derivative == 0.0 && self.enclosure == [0.0, 0.0]
        }

        /// Whether every entry is finite.
        fn is_finite(self) -> bool {
            self.midpoint.is_finite()
                && self.derivative.is_finite()
                && self.enclosure[0].is_finite()
                && self.enclosure[1].is_finite()
        }
    }

    /// The certified inputs of one chart sub-interval's tube flux bound.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct TubeFluxSpan {
        /// The knot-free chart-parameter span `[lo, hi]`.
        pub span: [f64; 2],
        /// The CT-403b certified tube radius field.
        pub radius: TubeRadius,
        /// The enclosure of the ambient flux field `Phi_ambient` over the span.
        pub ambient_flux: Vec3,
        /// The patch's certified outward-normal enclosure.
        pub normal: NormalEnclosure,
        /// The certified surface element along the tube.
        pub surface_element: SurfaceElement,
        /// The selector diameter `S_i` in `[0, 2]`.
        pub selector_diameter: f64,
    }

    impl TubeFluxSpan {
        /// The outward-rounded enclosure of `|Phi_ambient . n_hat|` over the span.
        ///
        /// The dot product is interval-evaluated; the magnitude enclosure's largest
        /// endpoint is the flux supremum `M_i`.
        pub fn flux_density_interval(self) -> Interval {
            let mut accumulator = [0.0, 0.0];
            for (&flux, &normal) in self.ambient_flux.iter().zip(self.normal.normal.iter()) {
                let product = interval_mul(flux, normal);
                accumulator = interval_add(accumulator, product);
            }
            abs_interval(accumulator)
        }

        /// The certified flux supremum `M_i`.
        pub fn flux_density_upper(self) -> f64 {
            self.flux_density_interval()[1]
        }

        /// Whether every input endpoint is finite.
        fn is_finite(self) -> bool {
            self.span[0].is_finite()
                && self.span[1].is_finite()
                && self.radius.span[0].is_finite()
                && self.radius.span[1].is_finite()
                && self.radius.interval[0].is_finite()
                && self.radius.interval[1].is_finite()
                && self
                    .ambient_flux
                    .iter()
                    .all(|axis| axis[0].is_finite() && axis[1].is_finite())
                && self.normal.is_finite()
                && self.surface_element.is_finite()
                && self.selector_diameter.is_finite()
        }
    }

    // ---------------------------------------------------------------------------
    // The output model.
    // ---------------------------------------------------------------------------

    /// The certified tube flux bound of one chart sub-interval.
    ///
    /// `bound` is `[0, w_i]`: the bound is one-sided by construction. The
    /// components are reported separately so the consumer can see the strip and
    /// cap shares and the budget headroom.
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct TubeFluxBound {
        /// The sub-interval span.
        pub span: [f64; 2],
        /// The tube half-width `rho_i` (the radius envelope's upper endpoint).
        pub radius: f64,
        /// The flux supremum `M_i >= sup |Phi_ambient . n_hat|`.
        pub flux_density: f64,
        /// The certified nominal arc length `L_i`.
        pub arc_length: f64,
        /// The strip term `2 L_i rho_i`.
        pub strip: f64,
        /// The cap term `pi rho_i^2`.
        pub cap: f64,
        /// The tube area `2 L_i rho_i + pi rho_i^2`.
        pub tube_area: f64,
        /// The selector diameter `S_i`.
        pub selector_diameter: f64,
        /// The certified bound interval `[0, w_i]`.
        pub bound: [f64; 2],
        /// The caller's residual budget.
        pub budget: f64,
        /// The remaining budget `budget - w_i` (`>= 0` on success).
        pub headroom: f64,
    }

    impl TubeFluxBound {
        /// The upper endpoint `w_i` of the certified bound.
        pub fn upper(self) -> f64 {
            self.bound[1]
        }

        /// Whether the certified bound is the exact degenerate `[0, 0]`.
        pub fn is_exact_zero(self) -> bool {
            self.bound[0] == 0.0 && self.bound[1] == 0.0
        }

        /// Whether `value` lies in the certified bound interval.
        pub fn contains(self, value: f64) -> bool {
            self.bound[0] <= value && value <= self.bound[1]
        }
    }

    // ---------------------------------------------------------------------------
    // The entry points.
    // ---------------------------------------------------------------------------

    /// Bounds the flux contribution of the region one certified tube could cover
    /// over a single chart sub-interval (spec eq. 12).
    ///
    /// Returns `[0, w_i]` with
    /// `w_i = S_i M_i (2 L_i rho_i + pi rho_i^2)`, all factors outward-rounded. A
    /// bound exceeding `budget` refuses
    /// [`TubeFluxRefusal::TubeBudgetExceeded`] with the bound and budget attached.
    /// Nothing is silently clamped.
    pub fn bound_span(input: &TubeFluxSpan, budget: f64) -> Result<TubeFluxBound, TubeFluxRefusal> {
        if !input.is_finite() || budget.is_nan() {
            return Err(TubeFluxRefusal::NonFiniteEnclosure);
        }
        if input.span[0] > input.span[1] {
            return Err(TubeFluxRefusal::DegenerateSpan);
        }
        if !(input.radius.interval[0] >= 0.0 && input.radius.interval[1] >= 0.0) {
            return Err(TubeFluxRefusal::NegativeRadius);
        }
        if !(0.0..=2.0).contains(&input.selector_diameter) {
            return Err(TubeFluxRefusal::SelectorDiameterUncertified);
        }

        let width = input.span[1] - input.span[0];
        let rho = input.radius.max();
        let flux_density = input.flux_density_upper();
        let surface = input.surface_element;

        // The certified nominal arc length by midpoint quadrature with the
        // derivative remainder: L <= |c'(m)| h + sup|c''| h^2 / 4.
        let arc_length = midpoint_quadrature(surface.midpoint, surface.derivative, width);
        let strip = scale_nonneg(2.0, multiply_nonneg(arc_length, rho));
        let cap = multiply_nonneg(pi_upper(), multiply_nonneg(rho, rho));
        let tube_area = add_nonneg(strip, cap);
        let upper = multiply_nonneg(
            input.selector_diameter,
            multiply_nonneg(flux_density, tube_area),
        );

        if upper > budget {
            return Err(TubeFluxRefusal::TubeBudgetExceeded {
                bound: upper,
                budget,
            });
        }

        Ok(TubeFluxBound {
            span: input.span,
            radius: rho,
            flux_density,
            arc_length,
            strip,
            cap,
            tube_area,
            selector_diameter: input.selector_diameter,
            bound: [0.0, upper],
            budget,
            headroom: budget - upper,
        })
    }

    /// Bounds the tube flux over every sub-interval in order.
    ///
    /// The first sub-interval whose bound exceeds `budget` refuses
    /// [`TubeFluxRefusal::TubeBudgetExceeded`] (pre-made judgement 3); the caller
    /// subdivides that sub-interval and retries. The returned bounds are ascending.
    pub fn bound_spans(
        inputs: &[TubeFluxSpan],
        budget: f64,
    ) -> Result<Vec<TubeFluxBound>, TubeFluxRefusal> {
        inputs
            .iter()
            .map(|input| bound_span(input, budget))
            .collect()
    }

    /// Builds the certified [`SurfaceElement`] of a CT-403b approximant.
    ///
    /// The nominal speed at the midpoint is `|T_k'(m)| = |coefficients[1]|` (the
    /// order-1 Taylor coefficient); the derivative remainder is the certified
    /// per-axis sup of `T_k''` over the span, obtained from the higher Taylor
    /// coefficients — the derivative enclosure's information as carried by the
    /// approximant. `ORDER < 2` has no derivative and refuses
    /// [`TubeFluxRefusal::InsufficientOrder`].
    pub fn surface_element<const ORDER: usize>(
        approximant: &ChartApproximant<ORDER>,
    ) -> Result<SurfaceElement, TubeFluxRefusal> {
        if ORDER < 2 {
            return Err(TubeFluxRefusal::InsufficientOrder);
        }
        let half = (approximant.midpoint - approximant.span[0])
            .max(approximant.span[1] - approximant.midpoint);
        let mut per_axis = [0.0; 3];
        for (order, coeffs) in approximant.coefficients.iter().enumerate().skip(2) {
            let factor = (order * (order - 1)) as f64 * half.powi(order as i32 - 2);
            for (acc, &coeff) in per_axis.iter_mut().zip(coeffs.iter()) {
                *acc += coeff.abs() * factor;
            }
        }
        let derivative = euclidean_upper(per_axis);
        let Some(&first_coeff) = approximant.coefficients.get(1) else {
            return Err(TubeFluxRefusal::InsufficientOrder);
        };
        let speed = euclidean_norm(first_coeff);
        let spread = if derivative == 0.0 {
            0.0
        } else {
            next_up(derivative * half)
        };
        let enclosure = [(speed - spread).max(0.0), speed + spread];
        Ok(SurfaceElement {
            midpoint: speed,
            derivative,
            enclosure,
        })
    }

    // ---------------------------------------------------------------------------
    // Outward-rounded helpers. An exact zero stays exactly zero.
    // ---------------------------------------------------------------------------

    /// The outward-rounded interval product `a * b`.
    fn interval_mul(a: Interval, b: Interval) -> Interval {
        let products = [a[0] * b[0], a[0] * b[1], a[1] * b[0], a[1] * b[1]];
        let lo = products.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = products.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        [next_down(lo), next_up(hi)]
    }

    /// The outward-rounded interval enclosure of `|a|`.
    fn abs_interval(a: Interval) -> Interval {
        if a[0] >= 0.0 {
            a
        } else if a[1] <= 0.0 {
            [-a[1], -a[0]]
        } else {
            [0.0, a[0].abs().max(a[1].abs())]
        }
    }

    /// The outward-rounded product of two non-negative factors; exactly zero when
    /// either factor is zero.
    fn multiply_nonneg(a: f64, b: f64) -> f64 {
        if a == 0.0 || b == 0.0 {
            0.0
        } else {
            next_up(a * b)
        }
    }

    /// The outward-rounded scaling of a non-negative value; exactly zero at zero.
    fn scale_nonneg(factor: f64, value: f64) -> f64 {
        multiply_nonneg(factor, value)
    }

    /// The outward-rounded sum of two non-negative values; exactly zero at zero.
    fn add_nonneg(a: f64, b: f64) -> f64 {
        if a == 0.0 {
            return b;
        }
        if b == 0.0 {
            return a;
        }
        next_up(a + b)
    }

    /// The certified midpoint-rule upper bound of `integral |c'(t)| dt` over a span
    /// of width `width`, with the derivative remainder from `|c''| <= derivative`:
    /// `|c'(m)| width + derivative width^2 / 4`.
    fn midpoint_quadrature(midpoint: f64, derivative: f64, width: f64) -> f64 {
        let linear = multiply_nonneg(midpoint, width);
        let remainder = if derivative == 0.0 || width == 0.0 {
            0.0
        } else {
            next_up(derivative * width * width / 4.0)
        };
        add_nonneg(linear, remainder)
    }

    /// The Euclidean norm of a point vector.
    fn euclidean_norm(value: [f64; 3]) -> f64 {
        (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt()
    }

    /// An outward-rounded upper bound on the Euclidean norm of a non-negative
    /// component vector. A zero component contributes exactly zero, so an all-zero
    /// input yields exactly zero.
    fn euclidean_upper(components: [f64; 3]) -> f64 {
        let mut sum = 0.0f64;
        for component in components {
            if component == 0.0 {
                continue;
            }
            let square = next_up(component * component);
            sum = if sum == 0.0 {
                square
            } else {
                next_up(sum + square)
            };
        }
        if sum == 0.0 {
            0.0
        } else {
            next_up(sum.sqrt())
        }
    }
}

/// The projected trace marcher.
///
/// This is the E0-moved composition body of the atlas `trace_march` leaf over
/// the landed chain types: the chart envelopes are read from
/// [`GraphCell::chart_box`](super::nary::GraphCell::chart_box) (or a sample
/// link's retained enclosure), never re-derived from geometry. The coverage
/// traversal that the oracle entry point owned stays in the oracle; this
/// adapter consumes the certified chain directly, as the packet requires.
pub mod trace_march {
    use super::super::nary::{CertifiedTraceChain, ChainCell};
    use super::{ChartProjection, Point2, ProjectedTrace};

    /// The two source projection axes `(u, v)`: the operand patch parameters.
    pub const PROJECTION_AXES: [usize; 2] = [0, 1];

    /// The canonical identity of the source patch-boundary trace.
    pub const BOUNDARY_TRACE_ID: u64 = 0x424F_554E_4441_5259;

    /// Why the chain-driven march refused.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum MarchRefusal {
        /// No chain cell carried a certified parameter enclosure.
        NoChart,
        /// A cell enclosure is non-finite or inverted.
        MalformedChart,
        /// Every emitted projected vertex coincides.
        DegenerateProjection,
        /// The requested projection axes are not two distinct parameters.
        InvalidAxes,
    }

    impl MarchRefusal {
        /// The stable machine slug of this refusal.
        pub const fn code(self) -> &'static str {
            match self {
                MarchRefusal::NoChart => "no_chart",
                MarchRefusal::MalformedChart => "malformed_chart",
                MarchRefusal::DegenerateProjection => "degenerate_projection",
                MarchRefusal::InvalidAxes => "invalid_axes",
            }
        }
    }

    /// One marched trace with its chain provenance.
    #[derive(Debug, Clone, PartialEq)]
    pub struct MarchedTrace {
        /// The projected polyline with its certified tube.
        pub trace: ProjectedTrace,
        /// The certified chart index of the first cell in the run.
        pub chart_index: usize,
        /// The primary parameter interval the run spans.
        pub parameter: [f64; 2],
        /// Whether every cell in the run upgraded to an exact graph cell.
        pub certified: bool,
    }

    fn midpoint(interval: [f64; 2]) -> f64 {
        0.5 * interval[0] + 0.5 * interval[1]
    }

    fn cell_box(chain: &CertifiedTraceChain, cell: &ChainCell) -> Option<[[f64; 2]; 4]> {
        match cell {
            ChainCell::Graph(graph) => Some(graph.chart_box()),
            ChainCell::Sample(sample) => chain
                .links()
                .get(sample.chart_index())
                .and_then(|link| link.enclosure())
                .copied(),
        }
    }

    /// Marches the certified chain cells into projected traces.
    ///
    /// Each maximal chain run (the landed adjacency relation) becomes one
    /// polyline: the projected interval midpoints, ordered by the primary
    /// parameter. The certified tube half-width is the largest projected
    /// interval half-width over the run. Charts without an enclosure are
    /// skipped, never guessed.
    pub fn project_chain(
        chain: &CertifiedTraceChain,
        axes: [usize; 2],
    ) -> Result<ChartProjection, MarchRefusal> {
        let [axis0, axis1] = axes;
        if axis0 == axis1 || axis0 >= 4 || axis1 >= 4 {
            return Err(MarchRefusal::InvalidAxes);
        }
        let mut marched: Vec<MarchedTrace> = Vec::new();
        for run in chain.maximal_chains() {
            let mut samples: Vec<(Point2, usize, bool, [f64; 2])> = Vec::new();
            let mut half_width = 0.0_f64;
            for &link_index in &run {
                let Some(cell) = chain.cells().get(link_index) else {
                    continue;
                };
                let Some(box_) = cell_box(chain, cell) else {
                    continue;
                };
                if !box_.iter().copied().all(|interval| {
                    interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
                }) {
                    return Err(MarchRefusal::MalformedChart);
                }
                let (Some(&iv0), Some(&iv1)) = (box_.get(axis0), box_.get(axis1)) else {
                    return Err(MarchRefusal::InvalidAxes);
                };
                let point = [midpoint(iv0), midpoint(iv1)];
                for iv in [iv0, iv1] {
                    let width = iv[1] - iv[0];
                    half_width = half_width.max(0.5 * width);
                }
                let certified = matches!(cell, ChainCell::Graph(_));
                samples.push((point, cell.chart_index(), certified, iv0));
            }
            if samples.len() < 2 {
                continue;
            }
            samples.sort_by(|left, right| {
                left.0[0]
                    .total_cmp(&right.0[0])
                    .then_with(|| left.0[1].total_cmp(&right.0[1]))
                    .then_with(|| left.1.cmp(&right.1))
            });
            let mut vertices: Vec<Point2> = Vec::new();
            for (point, _, _, _) in &samples {
                if vertices.last() != Some(point) {
                    vertices.push(*point);
                }
            }
            if vertices.len() < 2 {
                continue;
            }
            let (Some(&first), Some(&last)) = (vertices.first(), vertices.last()) else {
                continue;
            };
            let closed =
                (first[0] - last[0]).abs() <= 1.0e-9 && (first[1] - last[1]).abs() <= 1.0e-9;
            let Some(&(_, chart_index, _, parameter)) = samples.first() else {
                continue;
            };
            marched.push(MarchedTrace {
                trace: ProjectedTrace::new(
                    chart_index as u64,
                    vertices,
                    closed,
                    half_width.next_up(),
                ),
                chart_index,
                parameter,
                certified: samples.iter().all(|sample| sample.2),
            });
        }
        if marched.is_empty() {
            return Err(MarchRefusal::NoChart);
        }
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for trace in &marched {
            for point in &trace.trace.vertices {
                lo[0] = lo[0].min(point[0]);
                lo[1] = lo[1].min(point[1]);
                hi[0] = hi[0].max(point[0]);
                hi[1] = hi[1].max(point[1]);
            }
        }
        let degenerate_axis = |lo_v: f64, hi_v: f64| lo_v.is_nan() || hi_v.is_nan() || lo_v >= hi_v;
        if degenerate_axis(lo[0], hi[0]) && degenerate_axis(lo[1], hi[1]) {
            return Err(MarchRefusal::DegenerateProjection);
        }
        Ok(ChartProjection {
            lo,
            hi,
            traces: marched.iter().map(|trace| trace.trace.clone()).collect(),
        })
    }
}

/// The A2 partition driver.
///
/// One call partitions the closed `[0, 1]^4` (or caller-supplied) pair domain
/// into a finite closed-cell cover whose every leaf carries exactly one
/// [`LeafKind`]. Exclude cells come from caller-supplied
/// [`NonzeroWitness`](super::cert_check::NonzeroWitness) records through the
/// landed `check_exclude`; Graph cells come from the chain's
/// [`GraphCell`](super::nary::GraphCell)s through the landed `check_graph`;
/// the residue is typed-unresolved ([`LeafKind::TypedU`]) and is reported, not
/// guessed. The whole cover is admitted by the landed `check_partition`.
pub mod partition {
    use super::super::cert_check::{
        check_exclude, check_graph, check_partition, CertFailure, GraphProof, NonzeroWitness,
        PartitionLeaf, PartitionWitness,
    };
    use super::super::nary::{CertifiedTraceChain, ChainCell, GraphCell, LeafKind};

    /// The certified partition of one face pair's domain.
    #[derive(Debug, Clone, PartialEq)]
    pub struct PartitionOutcome {
        witness: PartitionWitness,
        graph_leaves: usize,
        exclude_leaves: usize,
        typed_u_leaves: usize,
        residues: Vec<[[f64; 2]; 4]>,
    }

    impl PartitionOutcome {
        /// The checked A2 cover.
        pub const fn witness(&self) -> &PartitionWitness {
            &self.witness
        }

        /// The exact Graph leaves.
        pub const fn graph_leaves(&self) -> usize {
            self.graph_leaves
        }

        /// The excluded leaves.
        pub const fn exclude_leaves(&self) -> usize {
            self.exclude_leaves
        }

        /// The typed-unresolved leaves.
        pub const fn typed_u_leaves(&self) -> usize {
            self.typed_u_leaves
        }

        /// The typed-unresolved residue cells.
        pub fn residues(&self) -> &[[[f64; 2]; 4]] {
            &self.residues
        }
    }

    /// Why the partition driver refused.
    #[derive(Debug, Clone, PartialEq)]
    pub enum PartitionRefusal {
        /// The requested domain is not a finite ordered box.
        EmptyDomain,
        /// A graph cell names a chart that is not in the chain.
        MissingChart(usize),
        /// The residual complement exceeded the deterministic leaf budget; the
        /// cover is honestly refused instead of hanging on a dense domain.
        DenseDomain(usize),
        /// A producer record or the finished cover failed its landed checker.
        Checker(CertFailure),
    }

    impl PartitionRefusal {
        /// The stable machine slug.
        pub const fn code(&self) -> &'static str {
            match self {
                PartitionRefusal::EmptyDomain => "empty_domain",
                PartitionRefusal::MissingChart(_) => "missing_chart",
                PartitionRefusal::DenseDomain(_) => "dense_domain",
                PartitionRefusal::Checker(_) => "checker_rejected",
            }
        }
    }

    /// The deterministic leaf budget of the residual complement.
    const MAX_PIECES: usize = 65_536;

    fn priority(kind: LeafKind) -> u8 {
        match kind {
            LeafKind::TypedU => 0,
            LeafKind::Graph => 1,
            LeafKind::Exclude => 2,
        }
    }

    pub(super) fn ordered_box(cell: [[f64; 2]; 4]) -> bool {
        cell.iter().copied().all(|interval| {
            interval[0].is_finite() && interval[1].is_finite() && interval[0] <= interval[1]
        })
    }

    pub(super) fn clip(cell: [[f64; 2]; 4], domain: [[f64; 2]; 4]) -> Option<[[f64; 2]; 4]> {
        let mut out = [[0.0, 0.0]; 4];
        for (slot, (&c, &d)) in out.iter_mut().zip(cell.iter().zip(domain.iter())) {
            let lo = c[0].max(d[0]);
            let hi = c[1].min(d[1]);
            if lo > hi {
                return None;
            }
            *slot = [lo, hi];
        }
        Some(out)
    }

    pub(super) fn covers(outer: [[f64; 2]; 4], inner: [[f64; 2]; 4]) -> bool {
        outer
            .iter()
            .zip(inner.iter())
            .all(|(o, i)| o[0] <= i[0] && o[1] >= i[1])
    }

    /// Subtracts the interior of `hole` from `cell`, appending closed pieces
    /// that tile the remainder (shared boundary pieces are retained) into `out`.
    fn subtract_into(cell: [[f64; 2]; 4], hole: [[f64; 2]; 4], out: &mut Vec<[[f64; 2]; 4]>) {
        if covers(hole, cell) {
            return;
        }
        let interiors_overlap = hole
            .iter()
            .zip(cell.iter())
            .all(|(h, c)| h[0] < c[1] && c[0] < h[1]);
        if !interiors_overlap {
            out.push(cell);
            return;
        }
        for (axis, (&h, &c)) in hole.iter().zip(cell.iter()).enumerate() {
            let lo = h[0];
            let hi = h[1];
            if lo > c[0] && lo < c[1] {
                let mut lower = cell;
                let mut upper = cell;
                if let (Some(ls), Some(us)) = (lower.get_mut(axis), upper.get_mut(axis)) {
                    *ls = [c[0], lo];
                    *us = [lo, c[1]];
                }
                subtract_into(lower, hole, out);
                subtract_into(upper, hole, out);
                return;
            }
            if hi > c[0] && hi < c[1] {
                let mut lower = cell;
                let mut upper = cell;
                if let (Some(ls), Some(us)) = (lower.get_mut(axis), upper.get_mut(axis)) {
                    *ls = [c[0], hi];
                    *us = [hi, c[1]];
                }
                subtract_into(lower, hole, out);
                subtract_into(upper, hole, out);
                return;
            }
        }
        out.push(cell);
    }

    /// Subtracts the interior of `hole` from `cell`, returning closed pieces
    /// that tile the remainder (shared boundary pieces are retained).
    pub(super) fn subtract(cell: [[f64; 2]; 4], hole: [[f64; 2]; 4]) -> Vec<[[f64; 2]; 4]> {
        let mut pieces = Vec::new();
        subtract_into(cell, hole, &mut pieces);
        pieces
    }

    pub(super) fn compare_box(left: &[[f64; 2]; 4], right: &[[f64; 2]; 4]) -> std::cmp::Ordering {
        for (l, r) in left.iter().zip(right.iter()) {
            let ordering = l[0].total_cmp(&r[0]).then_with(|| l[1].total_cmp(&r[1]));
            if ordering != std::cmp::Ordering::Equal {
                return ordering;
            }
        }
        std::cmp::Ordering::Equal
    }

    fn graph_proof(chain: &CertifiedTraceChain, cell: &GraphCell) -> Option<GraphProof> {
        let chart = chain.charts().get(cell.chart_index())?;
        let incidences = chart
            .boundary_incidences()
            .iter()
            .map(|incidence| (incidence.axis(), incidence.side()))
            .collect();
        GraphProof::from_parts(cell.clone(), chart.projection(), incidences)
    }

    /// Partitions one face pair's domain. Every producer claim is re-checked
    /// before it enters the cover; the residue is returned as TypedU cells.
    pub fn partition_pair(
        domain: [[f64; 2]; 4],
        chain: &CertifiedTraceChain,
        exclusions: &[NonzeroWitness],
    ) -> Result<PartitionOutcome, PartitionRefusal> {
        if !ordered_box(domain) {
            return Err(PartitionRefusal::EmptyDomain);
        }
        let mut classified: Vec<(LeafKind, [[f64; 2]; 4])> = Vec::new();
        for witness in exclusions {
            check_exclude(witness).map_err(PartitionRefusal::Checker)?;
            if let Some(cell) = clip(witness.cell(), domain) {
                classified.push((LeafKind::Exclude, cell));
            }
        }
        for cell in chain.cells() {
            match cell {
                ChainCell::Graph(graph) => {
                    let proof = match graph_proof(chain, graph) {
                        Some(proof) => proof,
                        None => return Err(PartitionRefusal::MissingChart(graph.chart_index())),
                    };
                    check_graph(&proof).map_err(PartitionRefusal::Checker)?;
                    if let Some(box_) = clip(graph.chart_box(), domain) {
                        classified.push((LeafKind::Graph, box_));
                    }
                }
                ChainCell::Sample(sample) => {
                    let enclosure = chain
                        .links()
                        .get(sample.chart_index())
                        .and_then(|link| link.enclosure())
                        .copied();
                    if let Some(box_) = enclosure.and_then(|box_| clip(box_, domain)) {
                        classified.push((LeafKind::TypedU, box_));
                    }
                }
            }
        }
        classified.sort_by(|left, right| {
            priority(left.0)
                .cmp(&priority(right.0))
                .then_with(|| compare_box(&left.1, &right.1))
        });

        let mut typed_u: Vec<[[f64; 2]; 4]> = vec![domain];
        let mut graph: Vec<[[f64; 2]; 4]> = Vec::new();
        let mut exclude: Vec<[[f64; 2]; 4]> = Vec::new();
        let mut scratch: Vec<[[f64; 2]; 4]> = Vec::new();
        let subtract_tier = |tier: &mut Vec<[[f64; 2]; 4]>,
                             hole: [[f64; 2]; 4],
                             scratch: &mut Vec<[[f64; 2]; 4]>| {
            scratch.clear();
            for &piece in tier.iter() {
                subtract_into(piece, hole, scratch);
            }
            std::mem::swap(tier, scratch);
        };
        for (kind, hole) in classified {
            match kind {
                LeafKind::TypedU => typed_u.push(hole),
                LeafKind::Graph => {
                    subtract_tier(&mut typed_u, hole, &mut scratch);
                    graph.push(hole);
                }
                LeafKind::Exclude => {
                    subtract_tier(&mut typed_u, hole, &mut scratch);
                    subtract_tier(&mut graph, hole, &mut scratch);
                    exclude.push(hole);
                }
            }
            let total = typed_u.len() + graph.len() + exclude.len();
            if total > MAX_PIECES {
                return Err(PartitionRefusal::DenseDomain(total));
            }
        }
        let mut pieces: Vec<(LeafKind, [[f64; 2]; 4])> =
            Vec::with_capacity(typed_u.len() + graph.len() + exclude.len());
        pieces.extend(typed_u.into_iter().map(|cell| (LeafKind::TypedU, cell)));
        pieces.extend(graph.into_iter().map(|cell| (LeafKind::Graph, cell)));
        pieces.extend(exclude.into_iter().map(|cell| (LeafKind::Exclude, cell)));
        pieces.sort_by(|left, right| {
            compare_box(&left.1, &right.1).then_with(|| priority(left.0).cmp(&priority(right.0)))
        });

        let mut leaves = Vec::with_capacity(pieces.len());
        let mut residues = Vec::new();
        let mut graph_leaves = 0usize;
        let mut exclude_leaves = 0usize;
        let mut typed_u_leaves = 0usize;
        for (kind, cell) in pieces {
            match kind {
                LeafKind::Graph => graph_leaves += 1,
                LeafKind::Exclude => exclude_leaves += 1,
                LeafKind::TypedU => {
                    typed_u_leaves += 1;
                    residues.push(cell);
                }
            }
            leaves.push(PartitionLeaf::from_parts(
                kind,
                cell,
                kind != LeafKind::TypedU,
                true,
                Vec::new(),
            ));
        }
        let witness =
            PartitionWitness::from_parts(domain, leaves).ok_or(PartitionRefusal::EmptyDomain)?;
        check_partition(&witness).map_err(PartitionRefusal::Checker)?;
        Ok(PartitionOutcome {
            witness,
            graph_leaves,
            exclude_leaves,
            typed_u_leaves,
            residues,
        })
    }
}

/// The Stage-A1 exclusion driver.
///
/// The driver subdivides one pair domain into closed cells and emits a
/// [`NonzeroWitness`](super::cert_check::NonzeroWitness) for every cell the
/// oracle can exclude. The first predicate is the landed componentwise
/// Bernstein exclusion (a certified positive denominator and a one-signed
/// numerator component); the second is the Krawczyk wrap. Every generated
/// witness is admitted by the landed `check_exclude` before it is returned, so
/// the checker, never the generator, is the admission authority.
///
/// The worklist and its spend semantics mirror the landed truck-evidence
/// Krawczyk operator: pop a cell, certify it, or bisect the widest axis (ties
/// toward the lowest index) under a [`Budget`]. A cell that cannot be excluded
/// and cannot be subdivided is returned as a typed residue with one of the
/// four census cause classes (near-tangency / boundary / budget / undecomposed)
/// - never guessed into the cover.
pub mod exclusion {
    use super::super::cert_check::{
        check_completeness, check_exclude, CertFailure, CompletenessCertificate, NonzeroKind,
        NonzeroWitness,
    };
    use super::super::nary::{CertifiedTraceChain, ChainCell};
    use super::partition::{
        compare_box, covers, ordered_box, partition_pair, subtract, PartitionOutcome,
        PartitionRefusal,
    };
    use truck_base::evidence::Budget;

    /// The four distinct cause classes of a TypedU residue.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub enum ResidueCause {
        /// The cell sits on a near-tangential region where the sign is not
        /// dominated and the Krawczyk wrap is indeterminate.
        NearTangency,
        /// The cell touches the declared domain boundary.
        Boundary,
        /// The subdivision budget was exhausted before the cell could be
        /// decided (an honest typed outcome, never a monotone survival claim).
        Budget,
        /// The oracle could not decompose the cell into a certified predicate.
        Undecomposed,
    }

    impl ResidueCause {
        /// Every cause in stable reporting order.
        pub const ALL: [Self; 4] = [
            Self::NearTangency,
            Self::Boundary,
            Self::Budget,
            Self::Undecomposed,
        ];

        /// The stable class label carried in the census.
        pub const fn label(self) -> &'static str {
            match self {
                Self::NearTangency => "near-tangency",
                Self::Boundary => "boundary",
                Self::Budget => "budget",
                Self::Undecomposed => "undecomposed",
            }
        }

        /// Parse a recorded label. Unknown labels are rejected.
        pub fn parse(label: &str) -> Option<Self> {
            Self::ALL
                .iter()
                .copied()
                .find(|cause| cause.label() == label)
        }

        const fn index(self) -> usize {
            match self {
                Self::NearTangency => 0,
                Self::Boundary => 1,
                Self::Budget => 2,
                Self::Undecomposed => 3,
            }
        }
    }

    /// A candidate componentwise exclusion produced by an oracle.
    ///
    /// `components` are the interval enclosures of the defining numerator's
    /// components; `denominator_lower` is the certified positive denominator
    /// lower bound. The constructor is the only place a sign and lower bound
    /// are derived, using exactly the arithmetic `check_exclude` recomputes.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ComponentWitness {
        kind: NonzeroKind,
        components: Vec<(f64, f64)>,
        denominator_lower: f64,
        sign: i8,
        lower_bound: f64,
    }

    impl ComponentWitness {
        /// Builds a candidate witness from component intervals. Returns `None`
        /// unless every component is finite and ordered, all components certify
        /// one common sign, and the resulting lower bound is strictly positive.
        pub fn from_parts(
            kind: NonzeroKind,
            components: Vec<(f64, f64)>,
            denominator_lower: f64,
        ) -> Option<Self> {
            if components.is_empty() || !denominator_lower.is_finite() || denominator_lower <= 0.0 {
                return None;
            }
            let mut sign = 0i8;
            let mut margin = f64::INFINITY;
            for &(lo, hi) in &components {
                if !lo.is_finite() || !hi.is_finite() || lo > hi {
                    return None;
                }
                let component_sign = if lo > 0.0 && hi > 0.0 {
                    1i8
                } else if lo < 0.0 && hi < 0.0 {
                    -1i8
                } else {
                    return None;
                };
                if sign == 0 {
                    sign = component_sign;
                } else if sign != component_sign {
                    return None;
                }
                let component_margin = if component_sign > 0 { lo } else { -hi };
                margin = margin.min(component_margin);
            }
            let lower_bound = match kind {
                NonzeroKind::Bernstein => margin / denominator_lower,
                NonzeroKind::Interval => margin,
            };
            if lower_bound <= 0.0 || !lower_bound.is_finite() {
                return None;
            }
            Some(Self {
                kind,
                components,
                denominator_lower,
                sign,
                lower_bound,
            })
        }

        /// A componentwise Bernstein exclusion.
        pub fn bernstein(components: Vec<(f64, f64)>, denominator_lower: f64) -> Option<Self> {
            Self::from_parts(NonzeroKind::Bernstein, components, denominator_lower)
        }

        /// A Krawczyk/interval exclusion range.
        pub fn interval(components: Vec<(f64, f64)>) -> Option<Self> {
            Self::from_parts(NonzeroKind::Interval, components, 1.0)
        }

        /// The arithmetic form.
        pub const fn kind(&self) -> NonzeroKind {
            self.kind
        }

        /// The component intervals.
        pub fn components(&self) -> &[(f64, f64)] {
            &self.components
        }

        /// The certified denominator lower bound.
        pub const fn denominator_lower(&self) -> f64 {
            self.denominator_lower
        }

        /// The certified common sign.
        pub const fn sign(&self) -> i8 {
            self.sign
        }

        /// The recomputed lower bound.
        pub const fn lower_bound(&self) -> f64 {
            self.lower_bound
        }
    }

    /// The producer interface the driver consumes: a Bernstein predicate and a
    /// Krawczyk predicate over one closed pair cell.
    pub trait ExclusionOracle {
        /// The componentwise Bernstein exclusion of the cell, when the range
        /// hull certifies every component's sign against a positive
        /// denominator.
        fn bernstein(&self, cell: [[f64; 2]; 4]) -> Option<ComponentWitness>;

        /// The Krawczyk wrap exclusion of the cell, when its image is disjoint
        /// from the cell on at least one axis. The default is no Krawczyk
        /// exclusion; an oracle that has the operator overrides it.
        fn krawczyk(&self, cell: [[f64; 2]; 4]) -> Option<ComponentWitness> {
            let _ = cell;
            None
        }

        /// The residue cause this oracle assigns to an undecided cell. The
        /// driver overrides it with `Budget`/`Boundary` when those causes are
        /// structurally the reason.
        fn residue_cause(&self, cell: [[f64; 2]; 4]) -> ResidueCause {
            let _ = cell;
            ResidueCause::Undecomposed
        }
    }

    /// One undecided cell and its cause.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ResidueCell {
        cell: [[f64; 2]; 4],
        cause: ResidueCause,
    }

    impl ResidueCell {
        /// The residue cell.
        pub const fn cell(&self) -> [[f64; 2]; 4] {
            self.cell
        }

        /// The recorded cause class.
        pub const fn cause(&self) -> ResidueCause {
            self.cause
        }
    }

    /// The driver's deterministic counters (the census observables).
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct ExclusionCounters {
        cells_evaluated: usize,
        cells_subdivided: usize,
        exclude_cells_generated: usize,
        exclude_accepts: usize,
        exclude_rejects: usize,
        bernstein_exclusions: usize,
        krawczyk_exclusions: usize,
        budget_exhausted: usize,
    }

    impl ExclusionCounters {
        /// Cells whose predicates were evaluated.
        pub const fn cells_evaluated(&self) -> usize {
            self.cells_evaluated
        }

        /// Bisections actually spent.
        pub const fn cells_subdivided(&self) -> usize {
            self.cells_subdivided
        }

        /// Witnesses emitted by the generator before admission.
        pub const fn exclude_cells_generated(&self) -> usize {
            self.exclude_cells_generated
        }

        /// Witnesses admitted by `check_exclude`.
        pub const fn exclude_accepts(&self) -> usize {
            self.exclude_accepts
        }

        /// Witnesses rejected by `check_exclude` (a soundness STOP).
        pub const fn exclude_rejects(&self) -> usize {
            self.exclude_rejects
        }

        /// Exclusions proved by the Bernstein predicate.
        pub const fn bernstein_exclusions(&self) -> usize {
            self.bernstein_exclusions
        }

        /// Exclusions proved by the Krawczyk predicate.
        pub const fn krawczyk_exclusions(&self) -> usize {
            self.krawczyk_exclusions
        }

        /// Cells left because the subdivision budget was exhausted.
        pub const fn budget_exhausted(&self) -> usize {
            self.budget_exhausted
        }

        fn merge(&mut self, other: &Self) {
            self.cells_evaluated += other.cells_evaluated;
            self.cells_subdivided += other.cells_subdivided;
            self.exclude_cells_generated += other.exclude_cells_generated;
            self.exclude_accepts += other.exclude_accepts;
            self.exclude_rejects += other.exclude_rejects;
            self.bernstein_exclusions += other.bernstein_exclusions;
            self.krawczyk_exclusions += other.krawczyk_exclusions;
            self.budget_exhausted += other.budget_exhausted;
        }
    }

    /// The checked output of one exclusion drive.
    #[derive(Clone, Debug, PartialEq)]
    pub struct ExclusionDrive {
        witnesses: Vec<NonzeroWitness>,
        residues: Vec<ResidueCell>,
        counters: ExclusionCounters,
    }

    impl ExclusionDrive {
        /// The admitted witnesses, sorted by cell (deterministic).
        pub fn witnesses(&self) -> &[NonzeroWitness] {
            &self.witnesses
        }

        /// The undecided residue cells with their distinct causes.
        pub fn residues(&self) -> &[ResidueCell] {
            &self.residues
        }

        /// The deterministic counters.
        pub const fn counters(&self) -> ExclusionCounters {
            self.counters
        }
    }

    /// Why the exclusion drive refused.
    #[derive(Clone, Debug, PartialEq)]
    pub enum ExclusionRefusal {
        /// The declared domain is not a finite ordered box with positive
        /// measure.
        EmptyDomain,
        /// A generated witness could not even be structured.
        MalformedWitness,
        /// `check_exclude` rejected a generated witness. This is a soundness
        /// finding: the generator must be fixed before anything consumes it.
        Checker(CertFailure),
    }

    impl ExclusionRefusal {
        /// The stable machine slug.
        pub const fn code(&self) -> &'static str {
            match self {
                ExclusionRefusal::EmptyDomain => "empty_domain",
                ExclusionRefusal::MalformedWitness => "malformed_witness",
                ExclusionRefusal::Checker(_) => "checker_rejected",
            }
        }
    }

    /// The smallest cell side worth subdividing. Below this the driver records
    /// a typed near-tangency/boundary residue instead of spending the rest of
    /// the budget on f64 resolution (H-2/H-4: honest refusal, never a silent
    /// zero-measure exclusion).
    const MIN_CELL_WIDTH: f64 = 1.0e-12;

    fn measure(cell: [[f64; 2]; 4]) -> f64 {
        let mut volume = 1.0;
        for interval in cell {
            volume *= (interval[1] - interval[0]).max(0.0);
        }
        volume
    }

    fn touches_boundary(domain: [[f64; 2]; 4], cell: [[f64; 2]; 4]) -> bool {
        cell.iter()
            .zip(domain.iter())
            .any(|(c, d)| c[0] <= d[0] || c[1] >= d[1])
    }

    /// Whether two boxes share a positive-measure interior overlap. A shared
    /// face is not an overlap: a partition residue and a drive residue that
    /// only touch along a cut do not tile one another.
    fn overlaps_positive(left: [[f64; 2]; 4], right: [[f64; 2]; 4]) -> bool {
        left.iter()
            .zip(right.iter())
            .all(|(l, r)| l[0] < r[1] && r[0] < l[1])
    }

    type CellPair = ([[f64; 2]; 4], [[f64; 2]; 4]);

    /// Bisects the widest axis (ties toward the lowest index), mirroring the
    /// landed truck-evidence Krawczyk operator. `None` when no axis can be
    /// bisected in f64.
    fn split_cell(cell: [[f64; 2]; 4]) -> Option<CellPair> {
        let mut axis = 0usize;
        let mut width = f64::NEG_INFINITY;
        for (index, interval) in cell.iter().enumerate() {
            let candidate = interval[1] - interval[0];
            if candidate.total_cmp(&width).is_gt()
                || (candidate.total_cmp(&width).is_eq() && index < axis)
            {
                axis = index;
                width = candidate;
            }
        }
        if width.is_nan() || width < MIN_CELL_WIDTH {
            return None;
        }
        let &[lo, hi] = cell.get(axis)?;
        let middle = 0.5 * lo + 0.5 * hi;
        if middle == lo || middle == hi || !middle.is_finite() {
            return None;
        }
        let mut lower = cell;
        let mut upper = cell;
        if let (Some(ls), Some(us)) = (lower.get_mut(axis), upper.get_mut(axis)) {
            *ls = [lo, middle];
            *us = [middle, hi];
        }
        Some((lower, upper))
    }

    fn admit(
        cell: [[f64; 2]; 4],
        candidate: ComponentWitness,
        witnesses: &mut Vec<NonzeroWitness>,
        counters: &mut ExclusionCounters,
    ) -> Result<(), ExclusionRefusal> {
        counters.exclude_cells_generated += 1;
        let witness = NonzeroWitness::from_parts(
            candidate.kind,
            cell,
            candidate.components,
            candidate.denominator_lower,
            candidate.sign,
            candidate.lower_bound,
        )
        .ok_or(ExclusionRefusal::MalformedWitness)?;
        match check_exclude(&witness) {
            Ok(_) => {
                counters.exclude_accepts += 1;
                match candidate.kind {
                    NonzeroKind::Bernstein => counters.bernstein_exclusions += 1,
                    NonzeroKind::Interval => counters.krawczyk_exclusions += 1,
                }
                witnesses.push(witness);
                Ok(())
            }
            Err(failure) => {
                counters.exclude_rejects += 1;
                Err(ExclusionRefusal::Checker(failure))
            }
        }
    }

    /// Drives the exclusion predicates over `domain` minus the already covered
    /// Graph cells. Every emitted witness has passed `check_exclude`.
    pub fn drive<O: ExclusionOracle + ?Sized>(
        domain: [[f64; 2]; 4],
        covered: &[[[f64; 2]; 4]],
        oracle: &O,
        budget: &mut Budget,
    ) -> Result<ExclusionDrive, ExclusionRefusal> {
        let domain_measure = measure(domain);
        if !ordered_box(domain) || domain_measure.is_nan() || domain_measure <= 0.0 {
            return Err(ExclusionRefusal::EmptyDomain);
        }
        let mut initial = vec![domain];
        for hole in covered {
            if !ordered_box(*hole) {
                continue;
            }
            let mut next = Vec::new();
            for piece in initial {
                next.extend(subtract(piece, *hole));
            }
            initial = next;
        }
        initial.retain(|cell| measure(*cell) > 0.0);
        initial.sort_by(compare_box);

        let max_depth = budget.depth;
        // A fair FIFO worklist: every live cell gets a share of the budget
        // before any branch is refined to resolution. This is the fairness
        // hypothesis of the conditional-termination argument; a LIFO dive can
        // spend the whole budget in one corner and leave large residue cells.
        let mut worklist: std::collections::VecDeque<([[f64; 2]; 4], u32)> =
            std::collections::VecDeque::with_capacity(initial.len());
        for cell in initial {
            worklist.push_back((cell, 0));
        }

        let mut counters = ExclusionCounters::default();
        let mut witnesses: Vec<NonzeroWitness> = Vec::new();
        let mut residues: Vec<ResidueCell> = Vec::new();

        while let Some((cell, depth)) = worklist.pop_front() {
            counters.cells_evaluated += 1;
            if let Some(candidate) = oracle.bernstein(cell) {
                admit(cell, candidate, &mut witnesses, &mut counters)?;
                continue;
            }
            if let Some(candidate) = oracle.krawczyk(cell) {
                admit(cell, candidate, &mut witnesses, &mut counters)?;
                continue;
            }
            let children = split_cell(cell);
            let can_subdivide = depth < max_depth && budget.spend_subdiv(1).is_ok();
            match children {
                Some((lower, upper)) if can_subdivide => {
                    counters.cells_subdivided += 1;
                    worklist.push_back((lower, depth + 1));
                    worklist.push_back((upper, depth + 1));
                }
                _ => {
                    let (cause, exhausted) = if depth >= max_depth || children.is_some() {
                        (ResidueCause::Budget, true)
                    } else {
                        (
                            if touches_boundary(domain, cell) {
                                ResidueCause::Boundary
                            } else {
                                oracle.residue_cause(cell)
                            },
                            false,
                        )
                    };
                    if exhausted {
                        counters.budget_exhausted += 1;
                    }
                    residues.push(ResidueCell { cell, cause });
                }
            }
        }

        witnesses.sort_by(|left, right| compare_box(&left.cell(), &right.cell()));
        residues.sort_by(|left, right| compare_box(&left.cell(), &right.cell()));
        Ok(ExclusionDrive {
            witnesses,
            residues,
            counters,
        })
    }

    /// The per-pair census verdict: the completeness identity where the cover
    /// reaches zero TypedU leaves, or the itemized residue with distinct cause
    /// classes and the `rho_f` measure share otherwise.
    #[derive(Clone, Debug, PartialEq)]
    pub struct PairCensus {
        outcome: PartitionOutcome,
        drive: ExclusionDrive,
        residue_causes: [usize; 4],
        completeness: Option<CompletenessCertificate>,
        rho_f: f64,
    }

    impl PairCensus {
        /// The checked A2 cover.
        pub const fn outcome(&self) -> &PartitionOutcome {
            &self.outcome
        }

        /// The exclusion drive that fed the cover.
        pub const fn drive(&self) -> &ExclusionDrive {
            &self.drive
        }

        /// The residue count of one cause class.
        pub fn residue_count(&self, cause: ResidueCause) -> usize {
            self.residue_causes.get(cause.index()).copied().unwrap_or(0)
        }

        /// The emitted completeness identity, when TypedU is zero.
        pub const fn completeness(&self) -> Option<&CompletenessCertificate> {
            self.completeness.as_ref()
        }

        /// Whether this pair's cover is a complete identity.
        pub const fn is_complete(&self) -> bool {
            self.completeness.is_some()
        }

        /// The TypedU measure share of the pair domain (`rho_f`).
        pub const fn rho_f(&self) -> f64 {
            self.rho_f
        }

        /// The TypedU share of the partition leaves.
        pub fn typed_u_share_of_leaves(&self) -> f64 {
            let total = self.outcome.witness().leaves().len();
            if total == 0 {
                0.0
            } else {
                self.outcome.typed_u_leaves() as f64 / total as f64
            }
        }

        /// The one-line verdict of this pair: the certificate, or the itemized
        /// residue with its cause classes and `rho_f`.
        pub fn summary_line(&self) -> String {
            let witness_measure: f64 = self
                .drive
                .witnesses()
                .iter()
                .map(|witness| measure(witness.cell()))
                .sum();
            let drive_residue_measure: f64 = self
                .drive
                .residues()
                .iter()
                .map(|residue| measure(residue.cell()))
                .sum();
            let typed_u_measure: f64 = self.outcome.residues().iter().copied().map(measure).sum();
            format!(
                "TT-5 pair: complete={} typed_u_share={:.6} rho_f={:.6} residues[near-tangency={},boundary={},budget={},undecomposed={}] exclude_cells_generated={} check_exclude_passes={} bernstein={} krawczyk={} cells_subdivided={} cells_evaluated={} witnesses={} drive_residues={} measures[witness={:.6},drive_residue={:.6},typed_u={:.6}]",
                self.is_complete(),
                self.typed_u_share_of_leaves(),
                self.rho_f,
                self.residue_count(ResidueCause::NearTangency),
                self.residue_count(ResidueCause::Boundary),
                self.residue_count(ResidueCause::Budget),
                self.residue_count(ResidueCause::Undecomposed),
                self.drive.counters().exclude_cells_generated(),
                self.drive.counters().exclude_accepts(),
                self.drive.counters().bernstein_exclusions(),
                self.drive.counters().krawczyk_exclusions(),
                self.drive.counters().cells_subdivided(),
                self.drive.counters().cells_evaluated(),
                self.drive.witnesses().len(),
                self.drive.residues().len(),
                witness_measure,
                drive_residue_measure,
                typed_u_measure,
            )
        }
    }

    /// Why one pair's census verdict refused.
    #[derive(Clone, Debug, PartialEq)]
    pub enum CensusRefusal {
        /// The exclusion drive refused (including a soundness STOP).
        Exclusion(ExclusionRefusal),
        /// The A2 partition refused.
        Partition(PartitionRefusal),
        /// The emitted completeness identity failed its checker.
        Checker(CertFailure),
    }

    impl CensusRefusal {
        /// The stable machine slug.
        pub const fn code(&self) -> &'static str {
            match self {
                CensusRefusal::Exclusion(refusal) => refusal.code(),
                CensusRefusal::Partition(refusal) => refusal.code(),
                CensusRefusal::Checker(_) => "checker_rejected",
            }
        }
    }

    /// Runs the exclusion drive, feeds the admitted witnesses to the A2
    /// partition, classifies the TypedU residue, and emits the completeness
    /// identity when the cover reaches zero TypedU leaves.
    pub fn census_pair<O: ExclusionOracle + ?Sized>(
        domain: [[f64; 2]; 4],
        chain: &CertifiedTraceChain,
        oracle: &O,
        budget: &mut Budget,
    ) -> Result<PairCensus, CensusRefusal> {
        let covered: Vec<[[f64; 2]; 4]> = chain
            .cells()
            .iter()
            .filter_map(|cell| match cell {
                ChainCell::Graph(graph) => Some(graph.chart_box()),
                ChainCell::Sample(_) => None,
            })
            .collect();
        let drive = drive(domain, &covered, oracle, budget).map_err(CensusRefusal::Exclusion)?;
        let outcome =
            partition_pair(domain, chain, drive.witnesses()).map_err(CensusRefusal::Partition)?;

        let mut residue_causes = [0usize; 4];
        for residue in outcome.residues() {
            let cause = drive
                .residues()
                .iter()
                .find(|candidate| covers(candidate.cell(), *residue))
                .map(|candidate| candidate.cause())
                .unwrap_or_else(|| {
                    // A partition residue can be tiled by several drive
                    // residues whose cut boundaries coalesced (cell #0 of the
                    // recorded pair). It takes their majority cause; the
                    // domain-boundary fallback would otherwise mislabel an
                    // interior budget residue as `Boundary`.
                    let mut tiling = [0usize; 4];
                    for candidate in drive.residues() {
                        if overlaps_positive(candidate.cell(), *residue) {
                            if let Some(slot) = tiling.get_mut(candidate.cause().index()) {
                                *slot += 1;
                            }
                        }
                    }
                    let majority = ResidueCause::ALL
                        .iter()
                        .copied()
                        .filter(|cause| tiling.get(cause.index()).copied().unwrap_or(0) > 0)
                        .max_by_key(|cause| {
                            (
                                tiling.get(cause.index()).copied().unwrap_or(0),
                                std::cmp::Reverse(cause.index()),
                            )
                        });
                    if let Some(majority) = majority {
                        majority
                    } else if touches_boundary(domain, *residue) {
                        ResidueCause::Boundary
                    } else {
                        oracle.residue_cause(*residue)
                    }
                });
            if let Some(slot) = residue_causes.get_mut(cause.index()) {
                *slot += 1;
            }
        }
        let domain_measure = measure(domain);
        let typed_u_measure: f64 = outcome.residues().iter().copied().map(measure).sum();
        let rho_f = if domain_measure > 0.0 {
            typed_u_measure / domain_measure
        } else {
            0.0
        };

        let completeness = if outcome.typed_u_leaves() == 0 {
            let certificate = CompletenessCertificate::from_parts(
                outcome.witness().clone(),
                drive.witnesses().to_vec(),
            );
            if let Some(certificate) = &certificate {
                check_completeness(certificate).map_err(CensusRefusal::Checker)?;
            }
            certificate
        } else {
            None
        };

        Ok(PairCensus {
            outcome,
            drive,
            residue_causes,
            completeness,
            rho_f,
        })
    }

    /// The aggregate Stage-A1 census over a staged sweep.
    #[derive(Clone, Debug, Default, PartialEq)]
    pub struct Tt5CensusReport {
        pairs: usize,
        certificates: usize,
        skipped: usize,
        counters: ExclusionCounters,
        residue_causes: [usize; 4],
        graph_leaves: usize,
        exclude_leaves: usize,
        typed_u_leaves: usize,
        total_leaves: usize,
        typed_u_measure: f64,
        domain_measure: f64,
    }

    impl Tt5CensusReport {
        /// Records one pair's verdict.
        pub fn record(&mut self, census: &PairCensus) {
            self.pairs += 1;
            if census.is_complete() {
                self.certificates += 1;
            }
            self.counters.merge(&census.drive.counters());
            for cause in ResidueCause::ALL {
                if let Some(slot) = self.residue_causes.get_mut(cause.index()) {
                    *slot += census.residue_count(cause);
                }
            }
            self.graph_leaves += census.outcome.graph_leaves();
            self.exclude_leaves += census.outcome.exclude_leaves();
            self.typed_u_leaves += census.outcome.typed_u_leaves();
            self.total_leaves += census.outcome.witness().leaves().len();
            self.typed_u_measure += census.rho_f * measure(census.outcome.witness().domain());
            self.domain_measure += measure(census.outcome.witness().domain());
        }

        /// Records a pair the driver could not evaluate.
        pub fn skip(&mut self) {
            self.skipped += 1;
        }

        /// The number of evaluated pairs.
        pub const fn pairs(&self) -> usize {
            self.pairs
        }

        /// The number of emitted completeness identities.
        pub const fn completeness_certificates_emitted(&self) -> usize {
            self.certificates
        }

        /// The number of skipped (non-certified or non-spline) pairs.
        pub const fn skipped(&self) -> usize {
            self.skipped
        }

        /// The aggregate counters.
        pub const fn counters(&self) -> ExclusionCounters {
            self.counters
        }

        /// The aggregate residue count of one cause.
        pub fn residue_count(&self, cause: ResidueCause) -> usize {
            self.residue_causes.get(cause.index()).copied().unwrap_or(0)
        }

        /// The aggregate TypedU leaf share.
        pub fn typed_u_share_of_leaves(&self) -> f64 {
            if self.total_leaves == 0 {
                0.0
            } else {
                self.typed_u_leaves as f64 / self.total_leaves as f64
            }
        }

        /// The aggregate TypedU measure share.
        pub fn rho_f(&self) -> f64 {
            if self.domain_measure > 0.0 {
                self.typed_u_measure / self.domain_measure
            } else {
                0.0
            }
        }

        /// The one-line census verdict (the L1-L4 observables).
        pub fn summary_line(&self) -> String {
            format!(
                "TT-5 census: pairs={} certificates={} skipped={} exclude_cells_generated={} exclude_accepts={} exclude_rejects={} check_exclude_passes={} cells_subdivided={} typed_u_share={:.6} rho_f={:.6} residues[near-tangency={},boundary={},budget={},undecomposed={}] graph_leaves={} exclude_leaves={} typed_u_leaves={}",
                self.pairs,
                self.certificates,
                self.skipped,
                self.counters.exclude_cells_generated,
                self.counters.exclude_accepts,
                self.counters.exclude_rejects,
                self.counters.exclude_accepts,
                self.counters.cells_subdivided,
                self.typed_u_share_of_leaves(),
                self.rho_f(),
                self.residue_count(ResidueCause::NearTangency),
                self.residue_count(ResidueCause::Boundary),
                self.residue_count(ResidueCause::Budget),
                self.residue_count(ResidueCause::Undecomposed),
                self.graph_leaves,
                self.exclude_leaves,
                self.typed_u_leaves,
            )
        }
    }
}

/// The face-arrangement outcome: the certified planar cells of one face plus
/// the two structural tests TT-4 names (closed boundary cycles and the union
/// recovering the face).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceArrangement {
    /// The certified arrangement over the face's projection rectangle.
    pub arrangement: Arrangement,
    /// Whether every boundary cycle is a closed arrangement cycle of at least
    /// three distinct vertices.
    pub boundary_cycles_closed: bool,
    /// The measured area of the bounded cells.
    pub union_area: f64,
    /// The measured area of the traced region's outer outline (the unbounded
    /// face's boundary cycles).
    pub outline_area: f64,
    /// The area of the face's projection rectangle.
    pub domain_area: f64,
    /// Whether the bounded cells exactly recover the traced outline.
    pub recovers: bool,
}

impl FaceArrangement {
    /// The arrangement's Euler self-check.
    pub const fn euler_satisfied(&self) -> bool {
        self.arrangement.euler.satisfied
    }
}

/// Builds the face-domain arrangement and runs the Euler and union tests.
pub fn build_face(projection: &ChartProjection) -> Result<FaceArrangement, ArrangementRefusal> {
    let arrangement = build(projection)?;
    if !arrangement.euler.satisfied {
        return Err(ArrangementRefusal::ArrangementUncertified);
    }
    let boundary_cycles_closed = arrangement.faces.iter().all(|face| {
        face.outer.iter().chain(face.holes.iter().flatten()).count() == 0
            || face
                .outer
                .iter()
                .chain(face.holes.iter().flatten())
                .all(|&index| index < arrangement.vertices.len())
                && face.outer.len() != 1
                && face.outer.len() != 2
    });
    let points: Vec<Point2> = arrangement.vertices.iter().map(|v| v.point).collect();
    let mut union_area = 0.0;
    let mut outline_area = 0.0;
    for face in &arrangement.faces {
        if face.unbounded {
            outline_area = face
                .holes
                .iter()
                .map(|cycle| polygon_area(cycle, &points).abs())
                .sum();
            continue;
        }
        let outer = polygon_area(&face.outer, &points).abs();
        let holes: f64 = face
            .holes
            .iter()
            .map(|hole| polygon_area(hole, &points).abs())
            .sum();
        union_area += outer - holes;
    }
    let domain_area = (projection.hi[0] - projection.lo[0]) * (projection.hi[1] - projection.lo[1]);
    let recovers = (union_area - outline_area).abs() <= 1.0e-9 * (1.0 + outline_area.abs());
    Ok(FaceArrangement {
        arrangement,
        boundary_cycles_closed,
        union_area,
        outline_area,
        domain_area,
        recovers,
    })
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
    use super::super::cert_check::{
        check_completeness, check_exclude, check_partition, NonzeroKind, NonzeroWitness,
    };
    use super::super::nary::{
        CertifiedTraceChain, GraphCell, ParameterizedRootWitness, RegularChart,
        UniformKrawczykData, UniquenessWitness,
    };
    use super::partition::{partition_pair, PartitionRefusal};
    use super::trace_march::{project_chain, MarchRefusal};
    use super::trace_tube::{
        bound_span, surface_element, ChartApproximant, NormalEnclosure, SurfaceElement,
        TubeFluxSpan, TubeRadius,
    };
    use super::*;

    fn square_loop(id: u64, x0: f64, y0: f64, x1: f64, y1: f64, half_width: f64) -> ProjectedTrace {
        ProjectedTrace::new(
            id,
            vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            true,
            half_width,
        )
    }

    fn histogram(arrangement: &Arrangement) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = arrangement
            .seed_histogram()
            .into_iter()
            .map(|(class, count)| (class.label(), count))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn the_two_transversal_boxes_build_and_their_euler_check_closes() -> Result<(), String> {
        let projection = ChartProjection {
            lo: [0.0, 0.0],
            hi: [3.0, 3.0],
            traces: vec![
                square_loop(1, 0.0, 0.0, 2.0, 2.0, 1.0e-6),
                square_loop(2, 1.0, 1.0, 3.0, 3.0, 1.0e-6),
            ],
        };
        let arrangement = build(&projection).must("the transversal boxes build")?;
        assert_eq!(arrangement.euler_table(), (10, 12, 4, 1, true));
        let expected = vec![
            ("inside:[1,2]".to_string(), 1),
            ("inside:[1]".to_string(), 1),
            ("inside:[2]".to_string(), 1),
            ("outside".to_string(), 1),
        ];
        assert_eq!(histogram(&arrangement), expected);
        let again = build(&projection).must("the second build")?;
        assert_eq!(arrangement, again, "the build is deterministic (G11)");
        assert_eq!(arrangement.fingerprint(), again.fingerprint());
        Ok(())
    }

    #[test]
    fn a_tangent_crossing_refuses_the_junction_class() {
        let projection = ChartProjection {
            lo: [0.0, 0.0],
            hi: [2.0, 2.0],
            traces: vec![
                ProjectedTrace::new(1, vec![[0.0, 1.0], [2.0, 1.0]], false, 1.0e-9),
                ProjectedTrace::new(2, vec![[0.0, 1.0], [2.0, 1.0]], false, 1.0e-9),
            ],
        };
        assert_eq!(
            build(&projection).expect_err("a coincident pair is not a simple crossing"),
            ArrangementRefusal::TangentCrossing
        );
    }

    #[test]
    fn the_face_arrangement_closes_its_cycles_and_recovers_the_face() -> Result<(), String> {
        let projection = ChartProjection {
            lo: [0.0, 0.0],
            hi: [3.0, 3.0],
            traces: vec![
                square_loop(1, 0.0, 0.0, 2.0, 2.0, 1.0e-6),
                square_loop(2, 1.0, 1.0, 3.0, 3.0, 1.0e-6),
            ],
        };
        let face = build_face(&projection).must("the face arrangement builds")?;
        assert!(face.boundary_cycles_closed);
        assert!(face.euler_satisfied());
        assert!(
            face.recovers,
            "the bounded cells recover the traced outline"
        );
        assert!((face.union_area - 7.0).abs() <= 1.0e-9);
        assert!((face.outline_area - 7.0).abs() <= 1.0e-9);
        assert!((face.domain_area - 9.0).abs() <= 1.0e-9);
        Ok(())
    }

    #[test]
    fn the_tube_flux_bound_is_exact_at_zero_and_refuses_over_budget() -> Result<(), String> {
        let approximant = ChartApproximant::<3> {
            marching: 0,
            segment: 0,
            span: [0.0, 1.0],
            midpoint: 0.5,
            coefficients: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]],
            curvature: 0.0,
            radius: TubeRadius {
                span: [0.0, 1.0],
                interval: [0.0, 0.0],
            },
        };
        let surface = surface_element(&approximant).must("the surface element builds")?;
        assert_eq!(
            surface,
            SurfaceElement {
                midpoint: 1.0,
                derivative: 0.0,
                enclosure: [1.0, 1.0],
            }
        );
        let span = TubeFluxSpan {
            span: [0.0, 1.0],
            radius: approximant.radius,
            ambient_flux: [[0.0, 0.0]; 3],
            normal: NormalEnclosure::point([0.0, 0.0, 1.0]),
            surface_element: surface,
            selector_diameter: 1.0,
        };
        let bound = bound_span(&span, 10.0).must("a zero flux bound fits any budget")?;
        assert!(bound.is_exact_zero());
        assert_eq!(bound.bound, [0.0, 0.0]);
        assert!(
            bound_span(&span, -1.0).is_err(),
            "a negative budget refuses"
        );
        Ok(())
    }

    fn graph_witness(
        axis: u8,
        interval: [f64; 2],
        variables: [[f64; 2]; 3],
    ) -> Result<ParameterizedRootWitness, String> {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let jacobian = [
            [[1.0, 1.0], [0.0, 0.0], [0.0, 0.0]],
            [[0.0, 0.0], [1.0, 1.0], [0.0, 0.0]],
            [[0.0, 0.0], [0.0, 0.0], [1.0, 1.0]],
        ];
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
        .must("the uniform witness is well formed")
    }

    fn graph_cell(
        index: usize,
        axis: u8,
        interval: [f64; 2],
        variables: [[f64; 2]; 3],
    ) -> Result<GraphCell, String> {
        Ok(GraphCell::from_parts(
            index,
            graph_witness(axis, interval, variables)?,
        ))
    }

    fn chain(
        cells: Vec<GraphCell>,
        sample_enclosures: Vec<[[f64; 2]; 4]>,
    ) -> Result<CertifiedTraceChain, String> {
        let count = cells
            .iter()
            .map(|cell| cell.chart_index() + 1)
            .max()
            .unwrap_or(0);
        let charts: Vec<RegularChart> = (0..count)
            .map(|_index| {
                let existence = UniquenessWitness::certified([0.5; 3], [0.5; 3], 0.0)
                    .must("the uniqueness witness admits")?;
                RegularChart::from_parts(0, (1.0, 2.0), existence, Vec::new())
                    .must("the chart admits")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut enclosures = sample_enclosures;
        enclosures.resize(count, [[0.0, 1.0]; 4]);
        Ok(CertifiedTraceChain::from_accepted_upgraded(
            charts, enclosures, cells,
        ))
    }

    #[test]
    fn the_chain_march_reads_chart_boxes_and_is_deterministic() -> Result<(), String> {
        let first = graph_cell(0, 0, [0.0, 0.6], [[0.1, 0.2], [0.2, 0.3], [0.3, 0.4]])?;
        let second = graph_cell(1, 0, [0.5, 0.9], [[0.1, 0.2], [0.2, 0.3], [0.3, 0.4]])?;
        let chain = chain(vec![first, second], Vec::new())?;
        let projection = project_chain(&chain, [0, 1]).must("the chain marches")?;
        assert_eq!(projection.traces.len(), 1);
        let first = projection.traces.first().must("one projected trace")?;
        assert_eq!(first.vertices.len(), 2);
        assert!(!first.closed);
        let again = project_chain(&chain, [0, 1]).must("the second march")?;
        assert_eq!(projection, again, "the march is deterministic");
        assert_eq!(
            project_chain(&chain, [1, 1]).expect_err("equal axes refuse"),
            MarchRefusal::InvalidAxes
        );
        Ok(())
    }

    fn exclusion(cell: [[f64; 2]; 4]) -> Result<NonzeroWitness, String> {
        NonzeroWitness::from_parts(NonzeroKind::Interval, cell, vec![(1.0, 2.0)], 1.0, 1, 1.0)
            .must("the exclusion witness admits")
    }

    #[test]
    fn the_partition_driver_covers_the_pair_domain_with_checked_leaves() -> Result<(), String> {
        let first = graph_cell(0, 0, [0.0, 0.4], [[0.0, 0.4], [0.0, 0.4], [0.0, 0.4]])?;
        let second = graph_cell(1, 0, [0.5, 0.9], [[0.5, 0.9], [0.5, 0.9], [0.5, 0.9]])?;
        let chain = chain(vec![first, second], Vec::new())?;
        let domain = [[0.0, 1.0]; 4];
        let exclude = exclusion([[0.9, 0.95], [0.9, 0.95], [0.9, 0.95], [0.9, 0.95]])?;
        let outcome = partition_pair(domain, &chain, std::slice::from_ref(&exclude))
            .must("the pair domain partitions")?;
        assert_eq!(outcome.graph_leaves(), 2);
        assert_eq!(outcome.exclude_leaves(), 1);
        assert!(
            outcome.typed_u_leaves() > 0,
            "the residue is reported, not guessed"
        );
        assert!(check_partition(outcome.witness()).is_ok());
        let again = partition_pair(domain, &chain, &[]).must("the second partition")?;
        let repeated = partition_pair(domain, &chain, &[]).must("the third partition")?;
        assert_eq!(again, repeated, "the partition is deterministic");
        Ok(())
    }

    #[test]
    fn a_tampered_exclusion_is_rejected_before_it_enters_the_cover() -> Result<(), String> {
        let chain = chain(Vec::new(), Vec::new())?;
        let tampered = NonzeroWitness::from_parts(
            NonzeroKind::Interval,
            [[0.0, 1.0]; 4],
            vec![(1.0, 2.0)],
            1.0,
            1,
            9.0,
        )
        .must("the malformed claim still has structure")?;
        let outcome = partition_pair([[0.0, 1.0]; 4], &chain, std::slice::from_ref(&tampered));
        assert!(matches!(outcome, Err(PartitionRefusal::Checker(_))));
        Ok(())
    }

    #[test]
    fn an_empty_domain_is_refused_typed() -> Result<(), String> {
        let chain = chain(Vec::new(), Vec::new())?;
        let outcome = partition_pair([[1.0, 0.0]; 4], &chain, &[]);
        assert_eq!(outcome, Err(PartitionRefusal::EmptyDomain));
        Ok(())
    }

    struct StripOracle {
        excluded: [f64; 2],
    }

    impl exclusion::ExclusionOracle for StripOracle {
        fn bernstein(&self, cell: [[f64; 2]; 4]) -> Option<exclusion::ComponentWitness> {
            let interval = cell[0];
            if interval[0] >= self.excluded[0] && interval[1] <= self.excluded[1] {
                exclusion::ComponentWitness::bernstein(vec![(1.0, 2.0)], 1.0)
            } else {
                None
            }
        }

        fn residue_cause(&self, _cell: [[f64; 2]; 4]) -> exclusion::ResidueCause {
            exclusion::ResidueCause::NearTangency
        }
    }

    #[test]
    fn the_exclusion_drive_admits_every_generated_witness_and_is_deterministic(
    ) -> Result<(), String> {
        use truck_base::evidence::Budget;

        let oracle = StripOracle {
            excluded: [0.0, 1.0],
        };
        let mut budget = Budget::new(1024, 0, 64);
        let first = exclusion::drive([[0.0, 1.0]; 4], &[], &oracle, &mut budget)
            .must("the drive certifies the whole domain")?;
        assert_eq!(first.counters().exclude_cells_generated(), 1);
        assert_eq!(first.counters().exclude_accepts(), 1);
        assert_eq!(first.counters().exclude_rejects(), 0);
        assert_eq!(
            first.counters().exclude_accepts(),
            first.counters().exclude_cells_generated(),
            "check_exclude_passes == exclude_accepts"
        );
        assert!(first.residues().is_empty());
        assert!(first
            .witnesses()
            .iter()
            .all(|witness| check_exclude(witness).is_ok()));

        let mut again_budget = Budget::new(1024, 0, 64);
        let again = exclusion::drive([[0.0, 1.0]; 4], &[], &oracle, &mut again_budget)
            .must("the second drive")?;
        assert_eq!(first, again, "the drive is deterministic");
        Ok(())
    }

    #[test]
    fn a_fully_excluded_domain_emits_the_completeness_identity() -> Result<(), String> {
        use truck_base::evidence::Budget;

        let chain = chain(Vec::new(), Vec::new())?;
        let oracle = StripOracle {
            excluded: [0.0, 1.0],
        };
        let mut budget = Budget::new(1024, 0, 64);
        let census = exclusion::census_pair([[0.0, 1.0]; 4], &chain, &oracle, &mut budget)
            .must("the pair reaches the completeness identity")?;
        assert!(census.is_complete());
        assert_eq!(census.outcome().typed_u_leaves(), 0);
        assert_eq!(census.outcome().exclude_leaves(), 1);
        assert_eq!(census.typed_u_share_of_leaves(), 0.0);
        assert_eq!(census.rho_f(), 0.0);
        let certificate = census
            .completeness()
            .must("zero TypedU emits the identity")?;
        assert!(check_completeness(certificate).is_ok());
        Ok(())
    }

    #[test]
    fn a_budget_residue_is_typed_and_never_enters_the_cover() -> Result<(), String> {
        use truck_base::evidence::Budget;

        let chain = chain(Vec::new(), Vec::new())?;
        let oracle = StripOracle {
            excluded: [0.0, 0.4],
        };
        let mut budget = Budget::new(0, 0, 0);
        let census = exclusion::census_pair([[0.0, 1.0]; 4], &chain, &oracle, &mut budget)
            .must("the budget refusal is an honest typed outcome")?;
        assert!(!census.is_complete());
        assert!(census.outcome().typed_u_leaves() > 0);
        assert!(census.typed_u_share_of_leaves() > 0.0);
        assert_eq!(
            census.residue_count(exclusion::ResidueCause::Budget),
            census.outcome().typed_u_leaves()
        );
        assert_eq!(
            exclusion::ResidueCause::ALL
                .iter()
                .map(|cause| cause.label())
                .collect::<Vec<_>>(),
            vec!["near-tangency", "boundary", "budget", "undecomposed"]
        );
        Ok(())
    }

    #[test]
    fn a_coalesced_partition_residue_takes_the_majority_drive_cause() -> Result<(), String> {
        use truck_base::evidence::Budget;

        let chain = chain(Vec::new(), Vec::new())?;
        let oracle = StripOracle {
            excluded: [0.0, 0.0],
        };
        // One subdivision splits the domain into two undecided halves; the
        // partition subtracts no witness, so one residue cell is tiled by both
        // drive cells and neither covers it alone. The fallback must take the
        // tiling majority (`Budget`), not the domain-boundary label.
        let mut budget = Budget::new(1, 0, 64);
        let census = exclusion::census_pair([[0.0, 1.0]; 4], &chain, &oracle, &mut budget)
            .must("the coalesced residue is an honest typed outcome")?;
        assert_eq!(census.outcome().typed_u_leaves(), 1);
        assert_eq!(census.drive().residues().len(), 2);
        assert!(census
            .drive()
            .residues()
            .iter()
            .all(|residue| residue.cause() == exclusion::ResidueCause::Budget));
        assert_eq!(
            census.residue_count(exclusion::ResidueCause::Budget),
            1,
            "the coalesced residue takes its tiling residues' majority cause"
        );
        assert_eq!(
            census.residue_count(exclusion::ResidueCause::Boundary),
            0,
            "an interior budget residue is never labelled Boundary"
        );
        Ok(())
    }

    #[test]
    fn an_empty_exclusion_domain_is_refused() {
        use truck_base::evidence::Budget;

        let oracle = StripOracle {
            excluded: [0.0, 1.0],
        };
        let mut budget = Budget::new(1, 0, 1);
        assert_eq!(
            exclusion::drive([[1.0, 0.0]; 4], &[], &oracle, &mut budget),
            Err(exclusion::ExclusionRefusal::EmptyDomain)
        );
    }
}
