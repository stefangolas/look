//! DCEL vertex snapping, canonical cell identity remapping, `float_cover`, and `merge_float_cover`.

use super::*;

pub(super) fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

pub(super) fn bits3(point: [f64; 3]) -> [u64; 3] {
    [point[0].to_bits(), point[1].to_bits(), point[2].to_bits()]
}

pub(super) fn find_dcel_vertex(vertices: &[[f64; 2]], uv: [f64; 2]) -> Option<usize> {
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

/// The DCEL vertices indexed in a 2-D spatial hash grid of cell width
/// `20 * POINT_TOL`, for O(1) windowed lookups returning exactly what
/// [`find_dcel_vertex`]'s linear scan returns (ties to the lowest index).
pub(super) struct DcelVertexIndex {
    pub(super) order: Vec<usize>,
    cells: Option<rustc_hash::FxHashMap<(i64, i64), Vec<usize>>>,
}

impl DcelVertexIndex {
    const WINDOW: f64 = 20.0 * POINT_TOL;

    #[inline]
    fn cell_of(uv: [f64; 2]) -> Option<(i64, i64)> {
        let fx = (uv[0] / Self::WINDOW).floor();
        let fy = (uv[1] / Self::WINDOW).floor();
        if !fx.is_finite() || !fy.is_finite() || fx.abs() > 4.0e18 || fy.abs() > 4.0e18 {
            return None;
        }
        Some((fx as i64, fy as i64))
    }

    pub(super) fn new(vertices: &[[f64; 2]]) -> Self {
        if vertices.len() > 64 {
            let mut cells: rustc_hash::FxHashMap<(i64, i64), Vec<usize>> =
                rustc_hash::FxHashMap::with_capacity_and_hasher(vertices.len(), Default::default());
            let mut ok = true;
            for (idx, &v) in vertices.iter().enumerate() {
                if let Some(cell) = Self::cell_of(v) {
                    cells.entry(cell).or_default().push(idx);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                return Self {
                    order: Vec::new(),
                    cells: Some(cells),
                };
            }
        }
        let mut order: Vec<usize> = (0..vertices.len()).collect();
        order.sort_by(|&left, &right| {
            vertices[left][0]
                .total_cmp(&vertices[right][0])
                .then_with(|| vertices[left][1].total_cmp(&vertices[right][1]))
                .then(left.cmp(&right))
        });
        Self { order, cells: None }
    }

    /// The nearest vertex within POINT_TOL (ties to the lowest index), with
    /// the same witness margins: vertices outside the (u, v) window (more than
    /// twenty POINT_TOL away) are counted in the far bin.
    pub(super) fn find(
        &self,
        vertices: &[[f64; 2]],
        uv: [f64; 2],
        margins: &mut super::witness::MarginRecord,
    ) -> Option<usize> {
        let window = Self::WINDOW;
        let tol2 = POINT_TOL * POINT_TOL;
        if let (Some(cells), Some((cx, cy))) = (&self.cells, Self::cell_of(uv)) {
            let mut checked = 0usize;
            let mut best: Option<(usize, f64)> = None;
            for dx_c in -1..=1 {
                for dy_c in -1..=1 {
                    let Some(bucket) = cells.get(&(cx + dx_c, cy + dy_c)) else {
                        continue;
                    };
                    for &index in bucket {
                        let candidate = vertices[index];
                        let dx = candidate[0] - uv[0];
                        let dy = candidate[1] - uv[1];
                        if dx.abs() > window || dy.abs() > window {
                            continue;
                        }
                        checked += 1;
                        let distance = dx * dx + dy * dy;
                        margins.record(distance.sqrt(), POINT_TOL); // @witness(cover.find_dcel_vertex)
                        if distance <= tol2 {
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
            return best.map(|(index, _)| index);
        }
        let start = self
            .order
            .partition_point(|&index| vertices[index][0] < uv[0] - window);
        let end = start
            + self.order[start..].partition_point(|&index| vertices[index][0] <= uv[0] + window);
        let mut checked = 0usize;
        let mut best: Option<(usize, f64)> = None;
        for &index in &self.order[start..end] {
            let candidate = vertices[index];
            let dy = candidate[1] - uv[1];
            if dy.abs() > window {
                continue;
            }
            checked += 1;
            let dx = candidate[0] - uv[0];
            let distance = dx * dx + dy * dy;
            margins.record(distance.sqrt(), POINT_TOL); // @witness(cover.find_dcel_vertex)
            if distance <= tol2 {
                match best {
                    Some((best_index, best_distance))
                        if best_distance < distance
                            || (best_distance == distance && best_index < index) => {}
                    _ => best = Some((index, distance)),
                }
            }
        }
        margins.record_far((vertices.len().saturating_sub(checked)) as u64);
        best.map(|(index, _)| index)
    }
}

/// The authored edge nearest a uv point, with the uv distance to it.
pub(super) fn authored_edge_for(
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
pub(super) fn fallback_end_edge_without_seed(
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

/// The canonical identity/coordinate of every DCEL vertex of one face, stored
/// as a dense vector indexed by DCEL vertex id.
fn canonical_vertices_vec(
    leaf: &LeafSolid,
    reference: FaceRef,
    certificate: &crate::face_arrangement::FaceArrangementCertificate,
    arc_records: &[Option<(Vec<u64>, Vec<[f64; 3]>)>],
    split_records: &[([f64; 2], u64, [f64; 3])],
    authored_lookup: impl Fn(&[u64; 3]) -> Option<(u64, [f64; 3])>,
) -> Vec<Option<(u64, [f64; 3])>> {
    let n_verts = certificate.dcel.vertices.len();
    let mut out: Vec<Option<(u64, [f64; 3])>> = vec![None; n_verts];
    let mut named_count = 0usize;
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
                if out[vertex].is_none() {
                    out[vertex] = Some((identity, coordinate));
                    named_count += 1;
                }
                let second = out[vertex].is_some_and(|existing| existing.0 != identity);
                super::witness::event_if("cover", "vertex_second_identity", second);
                // @witness(cover.vertex_second_identity)
                if second && crate::boolean::diag::on("LOOK_IDENTITY_COLLISION") {
                    let existing = out[vertex].unwrap_or((0, [0.0; 3]));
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
    for &(uv, identity, coordinate) in split_records {
        if let Some(vertex) = dcel_index.find(&certificate.dcel.vertices, uv, &mut margins) {
            if out[vertex].is_none() {
                out[vertex] = Some((identity, coordinate));
                named_count += 1;
            }
            let second = out[vertex].is_some_and(|existing| existing.0 != identity);
            super::witness::event_if("cover", "vertex_second_identity", second);
            // @witness(cover.vertex_second_identity)
            if second && crate::boolean::diag::on("LOOK_IDENTITY_COLLISION") {
                let existing = out[vertex].unwrap_or((0, [0.0; 3]));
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
                    let (identity, position) = authored_lookup(&bits3(*coordinate))
                        .unwrap_or((vertex as u64, *coordinate));
                    if out[dcel].is_none() {
                        named_count += 1;
                    }
                    out[dcel] = Some((identity, position));
                } else {
                    super::witness::event("cover", "authored_vertex_missed"); // @witness(cover.authored_vertex_missed)
                }
            }
        }
    }
    super::witness::margin_merge("cover.find_dcel_vertex", &margins);
    // Census (decides nothing): what passes through each DCEL vertex that no
    // arc record or authored corner named (the future local ids). Single O(E)
    // pass over edges instead of O(V_unnamed * E).
    if named_count < n_verts {
        let mut unnamed_info: rustc_hash::FxHashMap<usize, (Vec<usize>, bool, bool)> =
            rustc_hash::FxHashMap::default();
        for (vertex, slot) in out.iter().enumerate() {
            if slot.is_none() {
                unnamed_info.insert(vertex, (Vec::new(), false, false));
            }
        }
        for edge in &certificate.dcel.edges {
            for vertex in [edge.from, edge.to] {
                if let Some((arcs, ring, bridge)) = unnamed_info.get_mut(&vertex) {
                    match edge.arc {
                        Some(arc) => {
                            if !arcs.contains(&arc) {
                                arcs.push(arc);
                            }
                        }
                        None if edge.segment == usize::MAX => *bridge = true,
                        None => *ring = true,
                    }
                }
            }
        }
        for vertex in 0..n_verts {
            let Some((arcs, ring, bridge)) = unnamed_info.get(&vertex) else {
                continue;
            };
            let kind = match (arcs.len(), *ring, *bridge) {
                (0, _, _) => "unnamed_ring_only",
                (1, false, false) => "unnamed_single_arc",
                (1, true, _) => "unnamed_arc_ring",
                (1, false, true) => "unnamed_arc_bridge",
                _ => "unnamed_arc_arc",
            };
            super::witness::event("cover", kind); // @witness(cover.unnamed_ring_only) @witness(cover.unnamed_single_arc) @witness(cover.unnamed_arc_ring) @witness(cover.unnamed_arc_bridge) @witness(cover.unnamed_arc_arc)
        }
    }
    out
}

/// The canonical identity/coordinate of every DCEL vertex of one face.
pub(super) fn canonical_vertices(
    leaf: &LeafSolid,
    reference: FaceRef,
    certificate: &crate::face_arrangement::FaceArrangementCertificate,
    arc_records: &[Option<(Vec<u64>, Vec<[f64; 3]>)>],
    authored: &BTreeMap<[u64; 3], (u64, [f64; 3])>,
) -> BTreeMap<usize, (u64, [f64; 3])> {
    canonical_vertices_vec(leaf, reference, certificate, arc_records, &[], |bits| {
        authored.get(bits).copied()
    })
    .into_iter()
    .enumerate()
    .filter_map(|(idx, val)| val.map(|v| (idx, v)))
    .collect()
}

/// The sorted DCEL vertex set of one lifted cell, keyed through the exact
/// model-coordinate map.
#[cfg(test)]
pub(super) fn cell_vertex_key(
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

fn authored_vertex_map_fast(
    leaf_solid: &LeafSolid,
    leaf: usize,
    table: &super::identity_table::IdentityTable,
) -> rustc_hash::FxHashMap<[u64; 3], (u64, [f64; 3])> {
    let mut map: rustc_hash::FxHashMap<[u64; 3], (u64, [f64; 3])> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(
            leaf_solid.boundary().vertices().len(),
            Default::default(),
        );
    for (index, point) in leaf_solid.boundary().vertices().iter().enumerate() {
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
    }
    map
}

/// The authored-vertex map of one leaf by exact coordinate bits: the identity
/// table's class id (S9a) and the class's one model position. A shared class
/// whose members differ by rounding must name the same point on both leaves,
/// so consumers read the class position, never the member's own coordinate.
pub(super) fn authored_vertex_map(
    leaf_solid: &LeafSolid,
    leaf: usize,
    table: &super::identity_table::IdentityTable,
) -> BTreeMap<[u64; 3], (u64, [f64; 3])> {
    authored_vertex_map_fast(leaf_solid, leaf, table)
        .into_iter()
        .collect()
}

/// Fast O(1) canonical identity lookup when the cell vertex's DCEL vertex id is
/// already known from [`crate::face_arrangement::lift_float_leaves_with_precomputed`].
#[allow(clippy::too_many_arguments)]
fn canonical_cell_identity_fast(
    coordinate: [f64; 3],
    position: usize,
    dcel_vertex: Option<usize>,
    authored: &rustc_hash::FxHashMap<[u64; 3], (u64, [f64; 3])>,
    canonical: &[Option<(u64, [f64; 3])>],
    leaf: usize,
    face: u32,
    on_boundary: bool,
) -> (u64, [f64; 3]) {
    let bits = bits3(coordinate);
    if let Some(&(identity, point)) = authored.get(&bits) {
        return (identity, point);
    }
    let (identity, point) = match dcel_vertex {
        Some(vertex) => match canonical.get(vertex).copied().flatten() {
            Some((identity, canonical_coordinate)) => (identity, canonical_coordinate),
            None => {
                super::witness::event("cover", "identity_fallback_no_record"); // @witness(cover.identity_fallback_no_record)
                (local_vertex_identity(leaf, face, vertex), coordinate)
            }
        },
        None => {
            super::witness::event("cover", "identity_fallback_no_vertex"); // @witness(cover.identity_fallback_no_vertex)
            (
                local_vertex_identity(leaf, face, 0x0f_ffff & position),
                coordinate,
            )
        }
    };
    if (LOCAL_ID_BASE..SHARED_ID_BASE).contains(&identity) {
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
                .iter()
                .flatten()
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
        if super::diag::face("LOOK_LOCAL_TRACE", leaf, face) {
            let distance = |other: [f64; 3]| {
                ((other[0] - point[0]).powi(2)
                    + (other[1] - point[1]).powi(2)
                    + (other[2] - point[2]).powi(2))
                .sqrt()
            };
            let named = canonical
                .iter()
                .flatten()
                .map(|(id, at)| (*id, distance(*at)))
                .chain(authored.values().map(|(id, at)| (*id, distance(*at))))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            eprintln!(
                "LOCALID {identity:#x} face={leaf}:{face} at={point:?} on_boundary={on_boundary} dcel_vertex={} nearest_named={:?}",
                dcel_vertex.is_some(),
                named.map(|(id, gap)| (format!("{id:#x}"), gap))
            );
        }
    }
    (identity, point)
}

/// The canonical identity/coordinate of one cell vertex under the float path's
/// identity namespaces (I-ID): a coordinate bit-equal to an authored vertex
/// keeps that authored id; a coordinate bit-equal to a trace canonical point
/// carries the cross-operand shared id and coordinate; anything else gets the
/// per-face local id. Identity is decided by exact bits, never a tolerance.
pub(super) fn canonical_cell_identity(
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
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(super) fn remap_float_cell(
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
    edge_traces: Option<&BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>>,
    also_by_pair: &BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>,
    shared_edges: Option<&Vec<super::identity_table::SharedEdgeStretch>>,
) -> Option<RegularLeaf> {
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
    remap_float_cell_resolved(
        cell,
        ids,
        vertices,
        dcel_vertices,
        partners,
        face_partner,
        on_boundary,
        reverse,
        leaf,
        face,
        conformity,
        edge_traces,
        also_by_pair,
        shared_edges,
    )
}

#[allow(clippy::too_many_arguments)]
fn remap_float_cell_fast(
    cell: &RegularLeaf,
    cell_dcel_vertices: &[usize],
    authored: &rustc_hash::FxHashMap<[u64; 3], (u64, [f64; 3])>,
    canonical: &[Option<(u64, [f64; 3])>],
    partners: &BTreeMap<u64, usize>,
    face_partner: Option<usize>,
    on_boundary: &[bool],
    reverse: bool,
    leaf: usize,
    face: u32,
    conformity: &mut SeedConformity,
    edge_traces: Option<&BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>>,
    also_by_pair: &BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>,
    shared_edges: Option<&Vec<super::identity_table::SharedEdgeStretch>>,
) -> Option<RegularLeaf> {
    let mut ids = Vec::with_capacity(cell.vertices().len());
    let mut vertices = Vec::with_capacity(cell.vertices().len());
    let mut dcel_vertices: Vec<Option<usize>> = Vec::with_capacity(cell.vertices().len());
    for (position, coordinate) in cell.vertices().iter().enumerate() {
        let dcel_vertex = cell_dcel_vertices.get(position).copied();
        let on_boundary_here = dcel_vertex // @allow(R2-semantic-default): a missing DCEL vertex is not on the boundary, the conservative answer
            .and_then(|vertex| on_boundary.get(vertex).copied())
            .unwrap_or(false);
        let (identity, point) = canonical_cell_identity_fast(
            *coordinate,
            position,
            dcel_vertex,
            authored,
            canonical,
            leaf,
            face,
            on_boundary_here,
        );
        ids.push(identity);
        vertices.push(point);
        dcel_vertices.push(dcel_vertex);
    }
    remap_float_cell_resolved(
        cell,
        ids,
        vertices,
        dcel_vertices,
        partners,
        face_partner,
        on_boundary,
        reverse,
        leaf,
        face,
        conformity,
        edge_traces,
        also_by_pair,
        shared_edges,
    )
}

#[allow(clippy::too_many_arguments)]
fn remap_float_cell_resolved(
    cell: &RegularLeaf,
    ids: Vec<u64>,
    vertices: Vec<[f64; 3]>,
    dcel_vertices: Vec<Option<usize>>,
    partners: &BTreeMap<u64, usize>,
    face_partner: Option<usize>,
    on_boundary: &[bool],
    reverse: bool,
    leaf: usize,
    face: u32,
    conformity: &mut SeedConformity,
    edge_traces: Option<&BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>>,
    also_by_pair: &BTreeMap<(u64, u64), crate::boolean::nary::LeafSet>,
    shared_edges: Option<&Vec<super::identity_table::SharedEdgeStretch>>,
) -> Option<RegularLeaf> {
    let loops = cell.loops().to_vec();
    let sources: Vec<CellSegmentSource> = cell
        .segments()
        .iter()
        .map(|segment| segment.source())
        .collect();
    // The partner the lift read off each segment's producing arc, and the
    // leaves of any other arcs that landed on the same edge.
    let arc_partners: Vec<Option<usize>> = cell
        .segments()
        .iter()
        .map(|segment| segment.partner())
        .collect();
    let arc_also: Vec<crate::boolean::nary::LeafSet> = cell
        .segments()
        .iter()
        .map(|segment| segment.also().clone())
        .collect();
    let mut cursor = 0usize;
    #[allow(clippy::type_complexity)]
    let mut loop_edges: Vec<
        Vec<(usize, usize, CellSegmentSource, bool, Option<usize>, usize)>,
    > = Vec::new();
    for loop_ in &loops {
        let count = loop_.len();
        let mut edges = Vec::with_capacity(count);
        for step in 0..count {
            let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count)) else {
                continue;
            };
            let arc_partner = arc_partners.get(cursor).copied().flatten();
            let segment_index = cursor;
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
            edges.push((from, to, source, produced, arc_partner, segment_index));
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
    // Remove every immediate backtrack `X -> Y -> X` (a dangling slit) in O(N)
    // using a cyclic stack. The canonical ids expose it as a repeated vertex;
    // the two directed edges enclose no area and are not part of the cell.
    let mut slits_dropped_here = 0usize;
    let is_backtrack = |a_from: usize, a_to: usize, b_from: usize, b_to: usize| -> bool {
        let (ia_from, ia_to) = (ids.get(a_from), ids.get(a_to));
        let (ib_from, ib_to) = (ids.get(b_from), ids.get(b_to));
        ia_from == ib_to && ia_to == ib_from && ia_from != ia_to
    };
    for edges in &mut loop_edges {
        if edges.is_empty() {
            continue;
        }
        let mut stack: std::collections::VecDeque<_> =
            std::collections::VecDeque::with_capacity(edges.len());
        for edge in edges.drain(..) {
            // A zero-length edge whose two DCEL vertices resolved to the same
            // canonical identity encloses no area and would emit a duplicate
            // consecutive vertex (`v -> v`) and a zero-area ear triangle.
            if ids.get(edge.0) == ids.get(edge.1) {
                slits_dropped_here += 1;
                continue;
            }
            if let Some(&(prev_from, prev_to, _, _, _, _)) = stack.back() {
                if is_backtrack(prev_from, prev_to, edge.0, edge.1) {
                    stack.pop_back();
                    slits_dropped_here += 1;
                    continue;
                }
            }
            stack.push_back(edge);
        }
        while stack.len() >= 2 {
            let (
                Some(&(last_from, last_to, _, _, _, _)),
                Some(&(first_from, first_to, _, _, _, _)),
            ) = (stack.back(), stack.front())
            else {
                break;
            };
            if is_backtrack(last_from, last_to, first_from, first_to) {
                stack.pop_back();
                stack.pop_front();
                slits_dropped_here += 1;
            } else {
                break;
            }
        }
        edges.extend(stack);
    }
    if slits_dropped_here > 0 {
        conformity.slits_dropped += slits_dropped_here;
        super::witness::event_by("cover", "slit_dropped", slits_dropped_here as u64);
        // @witness(cover.slit_dropped)
    }
    let mut position_of: rustc_hash::FxHashMap<u64, usize> = rustc_hash::FxHashMap::default();
    let mut rebuilt_ids: Vec<u64> = Vec::new();
    let mut rebuilt_vertices: Vec<[f64; 3]> = Vec::new();
    let cell_uvs = cell.uvs();
    let keep_uvs = cell_uvs.len() == vertices.len();
    let mut rebuilt_uvs: Vec<[f64; 2]> = Vec::new();
    let mut rebuilt_loops: Vec<Vec<usize>> = Vec::new();
    let mut segments = Vec::new();
    for edges in &loop_edges {
        let mut loop_ = Vec::with_capacity(edges.len());
        for &(from, to, source, produced, arc_partner, segment_index) in edges {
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
            // A boundary 1-cell along an authored edge where one or more other
            // leaves cross this face's leaf (EdgeTraceCells + shared_edge_flip)
            // becomes a trace 1-cell carrying the full LeafSet of crossed leaves.
            let mut edge_trace_leaves = crate::boolean::nary::LeafSet::new();
            if source == CellSegmentSource::FaceBoundary {
                if let Some(leaves_set) =
                    edge_traces.and_then(|cells| cells.get(&(id.min(to_id), id.max(to_id))))
                {
                    edge_trace_leaves.union_with(leaves_set);
                    if !leaves_set.is_empty() && super::diag::face("LOOK_SHARED_TRACE", leaf, face)
                    {
                        eprintln!(
                            "EDGETRACECELL {leaf}:{face} {id:#x}->{to_id:#x} host_leaves={leaves_set:?} (chord coverage)"
                        );
                    }
                }
                if let Some(stretches) = shared_edges {
                    if let (Some(&a), Some(&b)) = (vertices.get(from), vertices.get(to)) {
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
                        super::witness::event_if(
                            "cover",
                            "shared_edge_retagged",
                            !found.is_empty(),
                        ); // @witness(cover.shared_edge_retagged)
                        edge_trace_leaves.union_with(&found);
                    }
                }
            }
            let mut extra_edge_leaves = crate::boolean::nary::LeafSet::new();
            let (source, partner) = if let Some(first_leaf) = edge_trace_leaves.iter().next() {
                super::witness::event("cover", "edge_trace_retagged"); // @witness(cover.edge_trace_retagged)
                for other_leaf in edge_trace_leaves.iter().skip(1) {
                    extra_edge_leaves.insert(other_leaf);
                }
                (CellSegmentSource::Trace, Some(first_leaf))
            } else {
                (source, partner)
            };
            let also = if source == CellSegmentSource::Trace {
                let mut also = also_by_pair
                    .get(&(id.min(to_id), id.max(to_id)))
                    .cloned()
                    .unwrap_or_default();
                if let Some(lifted) = arc_also.get(segment_index) {
                    also.union_with(lifted);
                }
                also.union_with(&extra_edge_leaves);
                also
            } else {
                crate::boolean::nary::LeafSet::new()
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
    // Avoid cloning `ids`/`vertices` on the fast path when `well_formed_cell`
    // is satisfied; only keep a fallback copy when pre-checks indicate
    // `RegularLeaf` construction may reject.
    let may_fail = vertices.is_empty()
        || loops.is_empty()
        || ids.len() != vertices.len()
        || loops.iter().any(|lp| lp.len() < 3)
        || segments.len() != loops.iter().map(Vec::len).sum::<usize>()
        || !vertices
            .iter()
            .all(|v| v[0].is_finite() && v[1].is_finite() && v[2].is_finite());
    let fallback_pair = may_fail.then(|| (ids.clone(), vertices.clone()));
    let rebuilt = if may_fail {
        None
    } else {
        match cell.grade() {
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
        }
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
            super::witness::event("cover", "rebuild_fallback_inconclusive"); // @witness(cover.rebuild_fallback_inconclusive)
            super::dlog::record("cover", "rebuild_fallback")
                .outcome("inconclusive")
                .face((leaf, face))
                .text(|| {
                    format!(
                        "canonical re-index + FloatDecided downgrade (slits_dropped={slits_dropped_here})"
                    )
                })
                .emit();
            let downgrade_measure = if cell.measure().is_finite() {
                cell.measure().max(0.0)
            } else {
                0.0
            };
            // First try filtering out any collapsed sub-loops (< 3 distinct
            // vertices) while keeping all valid surviving loops and their
            // canonical identities.
            let mut surv_pos: rustc_hash::FxHashMap<u64, usize> = rustc_hash::FxHashMap::default();
            let mut surv_ids: Vec<u64> = Vec::new();
            let mut surv_vertices: Vec<[f64; 3]> = Vec::new();
            let mut surv_uvs: Vec<[f64; 2]> = Vec::new();
            let mut surv_loops: Vec<Vec<usize>> = Vec::new();
            let mut surv_segments: Vec<CellSegment> = Vec::new();
            if let Some((fallback_ids, fallback_vertices)) = &fallback_pair {
                for edges in &loop_edges {
                    if edges.len() < 3 {
                        continue;
                    }
                    let mut loop_ = Vec::with_capacity(edges.len());
                    let mut loop_segments = Vec::with_capacity(edges.len());
                    for &(from, to, source, produced, arc_partner, _segment_index) in edges {
                        let (Some(&id), Some(&to_id)) =
                            (fallback_ids.get(from), fallback_ids.get(to))
                        else {
                            continue;
                        };
                        let Some(&vertex) = fallback_vertices.get(from) else {
                            continue;
                        };
                        let position = *surv_pos.entry(id).or_insert_with(|| {
                            let idx = surv_ids.len();
                            surv_ids.push(id);
                            surv_vertices.push(vertex);
                            if keep_uvs {
                                surv_uvs.push(cell_uvs[from]);
                            }
                            idx
                        });
                        loop_.push(position);
                        let partner = if produced {
                            let known = |key: &u64| {
                                partners
                                    .get(key)
                                    .copied()
                                    .filter(|leaf| *leaf != usize::MAX)
                            };
                            arc_partner
                                .or_else(|| known(&id).or_else(|| known(&to_id)).or(face_partner))
                        } else {
                            None
                        };
                        let also = if source == CellSegmentSource::Trace {
                            also_by_pair
                                .get(&(id.min(to_id), id.max(to_id)))
                                .cloned()
                                .unwrap_or_default()
                        } else {
                            crate::boolean::nary::LeafSet::new()
                        };
                        loop_segments.push(
                            CellSegment::with_partner(id, to_id, source, partner).with_also(also),
                        );
                    }
                    if loop_.len() >= 3 && loop_segments.len() == loop_.len() {
                        surv_loops.push(loop_);
                        surv_segments.extend(loop_segments);
                    }
                }
                if let Some(reindexed) = RegularLeaf::graded_with_cell(
                    leaf,
                    face,
                    cell.param(),
                    surv_vertices,
                    surv_loops,
                    surv_ids,
                    cell.chart().clone(),
                    cell.side(),
                    surv_segments,
                    P2Grade::FloatDecided,
                    downgrade_measure,
                ) {
                    return Some(if keep_uvs {
                        reindexed.with_uvs(surv_uvs)
                    } else {
                        reindexed
                    });
                }
            }
            // Last-resort canonical re-index over `cell`: ensure pairwise
            // distinct canonical identities and downgrade grade to FloatDecided
            // instead of returning raw provisional DCEL identities as Certified.
            let mut used_ids: rustc_hash::FxHashSet<u64> = rustc_hash::FxHashSet::default();
            let mut reindexed_ids: Vec<u64> = Vec::with_capacity(cell.vertices().len());
            for pos in 0..cell.vertices().len() {
                let candidate = fallback_pair
                    .as_ref()
                    .and_then(|(fids, _)| fids.get(pos).copied())
                    .filter(|id| used_ids.insert(*id))
                    .unwrap_or_else(|| {
                        let mut salt = pos as u32;
                        loop {
                            let fresh =
                                super::nassemble::local_vertex_identity(leaf, face, salt as usize);
                            if used_ids.insert(fresh) {
                                break fresh;
                            }
                            salt = salt.wrapping_add(1);
                        }
                    });
                reindexed_ids.push(candidate);
            }
            let mut reindexed_segments: Vec<CellSegment> = Vec::new();
            let mut seg_cursor = 0usize;
            for lp in cell.loops() {
                let n = lp.len();
                for step in 0..n {
                    let (Some(&a), Some(&b)) = (lp.get(step), lp.get((step + 1) % n)) else {
                        seg_cursor += 1;
                        continue;
                    };
                    let (Some(&ida), Some(&idb)) = (reindexed_ids.get(a), reindexed_ids.get(b))
                    else {
                        seg_cursor += 1;
                        continue;
                    };
                    let orig = cell.segments().get(seg_cursor);
                    let source = orig
                        .map(|s| s.source())
                        .unwrap_or(CellSegmentSource::FaceBoundary);
                    let partner = orig.and_then(|s| s.partner());
                    let also = orig.map(|s| s.also().clone()).unwrap_or_default();
                    reindexed_segments
                        .push(CellSegment::with_partner(ida, idb, source, partner).with_also(also));
                    seg_cursor += 1;
                }
            }
            let downgraded = RegularLeaf::graded_with_cell(
                leaf,
                face,
                cell.param(),
                cell.vertices().to_vec(),
                cell.loops().to_vec(),
                reindexed_ids,
                cell.chart().clone(),
                cell.side(),
                reindexed_segments,
                P2Grade::FloatDecided,
                downgrade_measure,
            )?;
            Some(if keep_uvs {
                downgraded.with_uvs(cell_uvs.to_vec())
            } else {
                downgraded
            })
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
    super::incidence::with_leaves_extent(leaves, || float_cover_inner(leaves, pairs, trace_state))
}

fn float_cover_inner(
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
        rustc_hash::FxHashMap<[u64; 3], (u64, [f64; 3])>,
    > = std::collections::HashMap::new();
    for &(leaf, _) in &crossed {
        if let Some(leaf_solid) = leaves.get(leaf) {
            authored_by_leaf
                .entry(leaf)
                .or_insert_with(|| authored_vertex_map_fast(leaf_solid, leaf, &identity_table));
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
            let mut also_by_pair: BTreeMap<(u64, u64), crate::boolean::nary::LeafSet> =
                BTreeMap::new();
            for polyline in &item.polylines {
                for &(pair, leaf_also) in &polyline.also {
                    also_by_pair.entry(pair).or_default().insert(leaf_also);
                }
            }
            let trim_started = std::time::Instant::now();
            let (boundary, holes): (Vec<[f64; 2]>, Vec<Vec<[f64; 2]>>) =
                face_trim(leaf_solid, FaceRef::new(leaf, face))
                    .map(|trim| (trim.polygon, trim.holes))
                    .unwrap_or_default();
            let face_dom = leaf_solid
                .boundary()
                .face_net(face as usize)
                .map(|net| super::UvDomain::from_slices(net.knots_u(), net.knots_v()))
                .unwrap_or(super::UvDomain::UNIT);
            let domain_box = [
                [face_dom.u[0], face_dom.v[0]],
                [face_dom.u[1], face_dom.v[1]],
            ];
            let ring = crate::face_arrangement::boundary_ring(domain_box, &boundary);
            let ring_index = crate::face_arrangement::RingIndex::new(&ring);
            out_res.trim_ns = trim_started.elapsed().as_nanos();
            let mut arcs = Vec::new();
            let mut arc_partners: Vec<Option<usize>> = Vec::new();
            let mut arc_also_rows: Vec<Vec<crate::boolean::nary::LeafSet>> = Vec::new();
            let mut arc_keys: Vec<Vec<u64>> = Vec::new();
            let mut arc_records: Vec<Option<(Vec<u64>, Vec<[f64; 3]>)>> = Vec::new();
            let mut ring_splits: Vec<[f64; 2]> = Vec::new();
            let mut split_records: Vec<([f64; 2], u64, [f64; 3])> = Vec::new();
            let mut partners_by_id: BTreeMap<u64, usize> = BTreeMap::new();
            let mut distinct_partner: Option<usize> = None;
            let mut partner_ambiguous = false;
            let mut local_run = item.base_run;
            for polyline in &item.polylines {
                if polyline.is_border_split() {
                    let uv = polyline.points[0];
                    let id = polyline.ids[0];
                    let model = polyline.canonical[0];
                    let (dist_to_ring, foot) = ring_index.nearest(uv);
                    let placed = if dist_to_ring <= POINT_TOL {
                        Some(uv)
                    } else if dist_to_ring <= 1.0e-9 {
                        Some(foot)
                    } else {
                        None
                    };
                    if let Some(split_uv) = placed {
                        ring_splits.push(split_uv);
                        split_records.push((split_uv, id, model));
                    }
                    continue;
                }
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
                let mut seg_also: Vec<crate::boolean::nary::LeafSet> = vec![
                        crate::boolean::nary::LeafSet::new();
                        face_arc.points.len().saturating_sub(1)
                    ];
                if !face_arc.also.is_empty() && ids.len() == face_arc.points.len() {
                    for (seg_idx, w) in ids.windows(2).enumerate() {
                        let pair = (w[0].min(w[1]), w[0].max(w[1]));
                        for &(also_pair, leaf_also) in &face_arc.also {
                            if also_pair == pair {
                                seg_also[seg_idx].insert(leaf_also);
                            }
                        }
                    }
                }
                arc_also_rows.push(seg_also);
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
            if arcs.is_empty() && ring_splits.is_empty() {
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
            out_res.pre_ns = face_started
                .elapsed()
                .as_nanos()
                .saturating_sub(out_res.trim_ns);
            let arc_count = arcs.len() + ring_splits.len();
            let spike_only = arcs.is_empty();
            let assemble_started = std::time::Instant::now();
            let assembled = crate::face_arrangement::assemble_float_for_cover(
                domain_box,
                &boundary,
                holes,
                arcs,
                arc_keys,
                arc_partners,
                &ring_splits,
            );
            let spent = assemble_started.elapsed().as_nanos();
            out_res.assemble_ns = spent;
            out_res.category = Some((usize::from(!spike_only), spent, arc_count));
            out_res.slowest = (spent, leaf, face, arc_count);
            match assembled {
                Ok(mut certificate) => {
                    certificate.arc_also = arc_also_rows;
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
                    let empty_authored: rustc_hash::FxHashMap<[u64; 3], (u64, [f64; 3])> =
                        rustc_hash::FxHashMap::default();
                    let authored = authored_by_leaf.get(&leaf).unwrap_or(&empty_authored);
                    let reference = FaceRef::new(leaf, face);
                    let canonical = canonical_vertices_vec(
                        leaf_solid,
                        reference,
                        &certificate,
                        &arc_records,
                        &split_records,
                        |bits| authored.get(bits).copied(),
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
                            if canonical.get(index).is_some_and(Option::is_some) {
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
                            if let Some(point) = face_patch_eval(leaf_solid, reference)
                                .ok()
                                .and_then(|patch| patch.eval(uv[0], uv[1]).ok())
                            {
                                record = record.point(point);
                            }
                            record.emit();
                        }
                    }
                    let mut mark = std::time::Instant::now();
                    let patch = face_patch_eval(leaf_solid, reference).ok();
                    out_res.part_ns[0] = mark.elapsed().as_nanos();
                    mark = std::time::Instant::now();
                    let lifted_vertices: Vec<Option<[f64; 3]>> = patch
                        .as_ref()
                        .map(|patch| {
                            certificate
                                .dcel
                                .vertices
                                .iter()
                                .map(|uv| patch.eval(uv[0], uv[1]).ok())
                                .collect()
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
                    out_res.part_ns[3] = 0;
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
                    let raw_cells = patch
                        .as_ref()
                        .map(|patch| {
                            crate::face_arrangement::lift_float_leaves_with_precomputed(
                                &certificate,
                                reference,
                                patch,
                                &lifted_vertices,
                                &ring_index,
                                &[],
                                &[],
                            )
                        })
                        .unwrap_or_default();
                    out_res.lift_ns = lift_started.elapsed().as_nanos();
                    let by_loop = authored_loop_uv(leaf_solid, reference)
                        .map(|loop_uv| crate::face_arrangement::ring_signed_area(&loop_uv) < 0.0);
                    let reverse_orientation = match by_loop {
                        Some(reverse) => reverse,
                        None => raw_cells.iter().any(|(cell, cell_dcel_vertices, _)| {
                            let ids: Vec<u64> = cell
                                .vertices()
                                .iter()
                                .enumerate()
                                .map(|(position, coordinate)| {
                                    let dcel_vertex = cell_dcel_vertices.get(position).copied();
                                    let on_boundary_here = dcel_vertex // @allow(R2-semantic-default): a missing DCEL vertex is not on the boundary, the conservative answer
                                        .and_then(|vertex| on_boundary.get(vertex).copied())
                                        .unwrap_or(false);
                                    canonical_cell_identity_fast(
                                        *coordinate,
                                        position,
                                        dcel_vertex,
                                        authored,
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
                                    let (Some(&ia), Some(&ib)) = (ids.get(from), ids.get(to))
                                    else {
                                        return false;
                                    };
                                    authored_directed.contains(&(ib, ia))
                                })
                            })
                        }),
                    };
                    if super::diag::face("LOOK_FACE_CELLS", leaf, face) {
                        for (index, (cell, _, _)) in raw_cells.iter().enumerate() {
                            eprintln!(
                                "RAWCELL {leaf}:{face} #{index} ids={:x?} loops={:?}",
                                cell.ids(),
                                cell.loops()
                            );
                        }
                    }
                    let prev_rebuild_rejected = out_res.conformity.rebuild_rejected;
                    let cells = raw_cells
                        .iter()
                        .filter_map(|(cell, cell_dcel_vertices, seed_uv)| {
                            let seed = patch
                                .as_ref()
                                .and_then(|patch| patch.eval(seed_uv[0], seed_uv[1]).ok());
                            remap_float_cell_fast(
                                cell,
                                cell_dcel_vertices,
                                authored,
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
                    if out_res.conformity.rebuild_rejected > prev_rebuild_rejected {
                        face_residuals.push(FloatResidual::new(
                            FloatResidualKind::Arrangement,
                            None,
                            None,
                            format!(
                                "inconclusive: cover.rebuild_fallback re-indexed {} cell(s) and downgraded to FloatDecided",
                                out_res.conformity.rebuild_rejected - prev_rebuild_rejected
                            ),
                        ));
                    }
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
pub(super) fn refusal_code(refusal: &FaceArrangementRefusal) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nary::{CellSide, RegularChart, UniquenessWitness};

    #[test]
    fn rebuild_fallback_canonically_reindexes_and_downgrades_certified_cell() {
        let _guard = crate::boolean::witness::test_lock();
        crate::boolean::witness::reset();
        // Valid Certified triangle (param=0 matches chart axis 0) whose vertex 0
        // resolves to a non-finite coordinate in `authored`, forcing the
        // initial rebuild to fail while `!collapsed` holds (`distinct.len() == 3`).
        let vertices = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let loops = vec![vec![0, 1, 2]];
        let provisional_ids = vec![1000, 1001, 1002];
        let chart = RegularChart::from_parts(
            0,
            (1.0, 2.0),
            UniquenessWitness::certified([0.5, 0.5, 0.5], [0.1, 0.1, 0.1], 0.5).expect("witness"),
            Vec::new(),
        )
        .expect("valid chart");
        let segments = vec![
            CellSegment::new(1000, 1001, CellSegmentSource::FaceBoundary),
            CellSegment::new(1001, 1002, CellSegmentSource::FaceBoundary),
            CellSegment::new(1002, 1000, CellSegmentSource::FaceBoundary),
        ];
        let cell = RegularLeaf::certified_with_cell(
            0,
            0,
            0,
            vertices.clone(),
            loops,
            provisional_ids,
            chart,
            CellSide::Minus,
            segments,
        )
        .expect("valid certified cell");

        let mut authored = BTreeMap::new();
        authored.insert(bits3(vertices[0]), (10, [f64::NAN, 0.0, 0.0]));
        authored.insert(bits3(vertices[1]), (11, vertices[1]));
        authored.insert(bits3(vertices[2]), (12, vertices[2]));

        let mut conformity = SeedConformity::default();
        let out = remap_float_cell(
            &cell,
            &authored,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
            &[],
            false,
            0,
            0,
            &mut conformity,
            None,
            &BTreeMap::new(),
            None,
        )
        .expect("non-collapsed outer loop survives with re-index + downgrade");

        assert_eq!(conformity.rebuild_rejected, 1);
        assert!(
            matches!(out.grade(), P2Grade::FloatDecided),
            "rebuild_fallback must downgrade Certified cell to FloatDecided, got {:?}",
            out.grade()
        );
        assert_eq!(out.ids(), &[10, 11, 12]);
        assert!(out.boundary_is_incident());
        let snap = crate::boolean::witness::snapshot();
        let count = snap
            .events
            .get(&("cover", "rebuild_fallback_inconclusive"))
            .copied()
            .unwrap_or(0);
        assert_eq!(count, 1);
        crate::boolean::witness::reset();
    }

    #[test]
    fn t15_may_fail_catches_segment_loop_mismatch() {
        // Verify #192 minor: `may_fail` includes `segments.len() != loops.iter().map(Vec::len).sum()`,
        // matching `RegularLeaf::certified_with_cell`'s `well_formed_cell` precondition so a
        // segment/loop count mismatch falls through to recovery cleanly.
        let vertices = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let loops = vec![vec![0, 1, 2]];
        let ids = vec![2000, 2001, 2002];
        let chart = RegularChart::from_parts(
            0,
            (1.0, 2.0),
            UniquenessWitness::certified([0.5, 0.5, 0.5], [0.1, 0.1, 0.1], 0.5).expect("witness"),
            Vec::new(),
        )
        .expect("valid chart");
        let mismatched_segments = vec![
            CellSegment::new(2000, 2001, CellSegmentSource::FaceBoundary),
            CellSegment::new(2001, 2002, CellSegmentSource::FaceBoundary),
        ];
        assert_ne!(
            mismatched_segments.len(),
            loops.iter().map(Vec::len).sum::<usize>()
        );
        assert!(
            RegularLeaf::certified_with_cell(
                0,
                0,
                0,
                vertices,
                loops,
                ids,
                chart,
                CellSide::Minus,
                mismatched_segments,
            )
            .is_none(),
            "RegularLeaf must reject segment/loop count mismatch"
        );
    }
}
