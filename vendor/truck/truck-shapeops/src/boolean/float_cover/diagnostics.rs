//! Read-only slit-chain and GM-4 identity audit diagnostics.

use super::*;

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

/// Identifying tuple `(leaf, edge_lo, edge_hi, partner_leaf, partner_face, rank)` for a boundary seed endpoint.
pub type EndpointSeedKey = (usize, usize, usize, usize, u32, usize);

type ArcRecordList = Vec<Option<(Vec<u64>, Vec<[f64; 3]>)>>;
type LocalSlotMap = BTreeMap<u64, Vec<([f64; 2], [f64; 3])>>;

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
    pub endpoint_seeds: Vec<Option<EndpointSeedKey>>,
}

/// The stable labels of the slit possibility rows.
pub const SLIT_ROWS: [&str; 9] = ["S1", "S2", "S3", "S4", "S5", "S6", "S7", "S8", "S9"];

pub(super) fn same_id_sequence(left: &[u64], right: &[u64]) -> bool {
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
    let tau_in = incidence::default_scaled_tau_in();
    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();

    let trace = float_trace::trace_operands(leaves, pairs, trace_state);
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
        identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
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
        let mut arc_records: ArcRecordList = Vec::new();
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
        let patch = face_patch_eval(leaf_solid, reference).ok();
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
                    &CellIdentityMaps {
                        authored: &authored,
                        bits_to_vertex: &bits_to_vertex,
                        canonical: &canonical,
                    },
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
            let Some(&fallback) = component.first() else {
                continue;
            };
            let mut current = endpoints.first().copied().unwrap_or(fallback);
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
    let tau_in = incidence::default_scaled_tau_in();
    let mut crossed: Vec<(usize, u32)> = Vec::new();
    for (leaf, row) in trace_state.iter().enumerate() {
        for (face, state) in row.iter().enumerate() {
            if *state != 0 {
                crossed.push((leaf, face as u32));
            }
        }
    }
    crossed.sort_unstable();

    let trace = float_trace::trace_operands(leaves, pairs, trace_state);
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
        identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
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
        let mut arc_records: ArcRecordList = Vec::new();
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
        let Ok(patch) = face_patch_eval(leaf_solid, reference) else {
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
                &CellIdentityMaps {
                    authored: &authored,
                    bits_to_vertex: &bits_to_vertex,
                    canonical: &canonical,
                },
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
pub(super) enum Gm4Branch {
    Authored,
    Canonical,
    LocalVertex,
    LocalPosition,
}

pub(super) fn gm4_canonical_branch(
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
    let tau_in = incidence::default_scaled_tau_in();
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

    let trace = float_trace::trace_operands(leaves, pairs, trace_state);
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
        identity_table::IdentityTable::build(&trace, leaves, tau_in, &mut conformity);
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
        let mut arc_records: ArcRecordList = Vec::new();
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

        let Ok(patch) = face_patch_eval(leaf_solid, reference) else {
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
                        &CellIdentityMaps {
                            authored: &authored,
                            bits_to_vertex: &bits_to_vertex,
                            canonical: &canonical,
                        },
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

        let mut local_slots: LocalSlotMap = BTreeMap::new();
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
                (&cell_ids, &cell_local),
                &bits_to_vertex,
                (&on_boundary, reverse_orientation),
                (leaf, face),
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

pub(super) fn model_gap(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

pub(super) fn cell_label(source: CellSegmentSource) -> &'static str {
    match source {
        CellSegmentSource::Trace => "trace",
        CellSegmentSource::FaceBoundary => "face_boundary",
        CellSegmentSource::Cut => "cut",
    }
}

/// Read-only replica of [`remap_float_cell`]'s audit decisions.
pub(super) fn gm4_audit_remap(
    cell: &RegularLeaf,
    cell_data: (&[u64], &[bool]),
    bits_to_vertex: &BTreeMap<[u64; 3], usize>,
    boundary: (&[bool], bool),
    owner: (usize, u32),
    audit: &mut Gm4IdentityAudit,
) {
    let (cell_ids, cell_local) = cell_data;
    let (on_boundary, reverse) = boundary;
    let (leaf, face) = owner;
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
            (leaf, face, cell.param()),
            (rebuilt_vertices, rebuilt_loops, rebuilt_ids.clone()),
            (cell.chart().clone(), cell.side(), segments),
        )
        .is_none(),
        P2Grade::Snapped { .. } | P2Grade::FloatDecided => RegularLeaf::graded_with_cell(
            (leaf, face, cell.param()),
            (rebuilt_vertices, rebuilt_loops, rebuilt_ids.clone()),
            (cell.chart().clone(), cell.side(), segments),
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
