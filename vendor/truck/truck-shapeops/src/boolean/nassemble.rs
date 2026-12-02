#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R6-assemble: the result assembly and homology gate (`realize.yaml`, S10).
//!
//! RZ-38 lands the body. The kept fragments are welded by their recorded
//! 1-cell identities (never a coordinate tolerance): a vertex is the pair
//! `(owning leaf, authored identity)`, so fragments of one leaf share exactly
//! the vertices R3 said they share, and two different identities can never be
//! interned into one by proximity.
//!
//! The assembled boundary is minted by [`LeafBoundary::from_parts`], whose
//! incidence audit re-proves that every undirected 1-cell is used exactly twice
//! with opposite orientation; the assembled complex is then handed to the
//! landed chi/homology gate (`gates/homology.rs`). A boundary that is not
//! closed, manifold and oriented - or whose edge-connected shells do not each
//! have a closed orientable surface profile - refuses as `AssemblyNonManifold`, never as an
//! annotated pass.
//!
//! RZ-40 de-branching: assembly consumes only the carrier-agnostic
//! `Fragments`/`Selected` seam values and never matches on a surface kind, so
//! a spline trace cannot be refused here for being spline (the E7 defect).

use std::collections::{BTreeMap, BTreeSet};

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};
use truck_epistemics::P2Grade;
use truck_topology::{Edge, Face, Shell, Vertex, Wire};

use super::nary::FaceProvenance;
use super::nary::{
    assembled_carriers, carrier_tag, CellSegmentSource, Fragments, LeafBoundary, LeafFace,
    LeafFaceInput, LeafSolid, Realized, Selected,
};
use super::nclassify::classify_census;
use super::select::Signatures;

/// The start of the cross-operand shared-identity namespace (G-3 weld).
///
/// Shared identities live in `[0x4000_0000_0000_0000, 0x8000_0000_0000_0000)`,
/// disjoint from authored vertex indices (small) and the graded band's local
/// namespace (`1 << 63`). Only these identities weld across operands; every
/// other identity keeps the `(leaf, identity)` key.
pub const SHARED_ID_BASE: u64 = 0x4000_0000_0000_0000;
/// The start of the per-arc interior point sub-namespace.
pub const SHARED_ARC_BASE: u64 = 0x5000_0000_0000_0000;
/// The start of the per-authored-face fallback sub-namespace (below the shared
/// namespace; unique per `(leaf, face, dcel vertex)`).
pub const LOCAL_ID_BASE: u64 = 0x2000_0000_0000_0000;

/// Whether an identity names a cross-operand shared vertex.
pub fn is_shared_identity(identity: u64) -> bool {
    (SHARED_ID_BASE..0x8000_0000_0000_0000).contains(&identity)
}

/// The shared identity of one edge–face seed (its ordinal in the deterministic
/// seed order).
pub fn shared_seed_identity(ordinal: u64) -> u64 {
    SHARED_ID_BASE | (ordinal & 0x0fff_ffff)
}

/// The shared identity of one interior point `index` of trace arc `arc`.
pub fn shared_arc_identity(arc: u64, index: u64) -> u64 {
    SHARED_ARC_BASE | ((arc & 0x00ff_ffff) << 24) | (index & 0x00ff_ffff)
}

/// The fallback identity of one DCEL vertex of one authored face.
pub fn local_vertex_identity(leaf: usize, face: u32, vertex: usize) -> u64 {
    LOCAL_ID_BASE
        | ((leaf as u64 & 0x00ff_ffff) << 40)
        | ((face as u64 & 0x00ff_ffff) << 20)
        | (vertex as u64 & 0x00ff_ffff)
}

/// LOOK_FRAGMENT_DUMP=<path> (debug only, decides nothing): appends one JSON
/// line per R3 fragment after R5 selection: owning leaf and face, area
/// (outer loop minus holes, by Newell vectors), centroid of the outer loop,
/// the sorted vertex identities, and the keep decision (null = discarded,
/// else the flip). loop/scripts/session/fragdiff.py compares two dumps.
pub fn dump_fragments(fragments: &Fragments, selected: &Selected) {
    let Some(path) = std::env::var_os("LOOK_FRAGMENT_DUMP") else {
        return;
    };
    let kept: BTreeMap<usize, bool> = selected.kept().collect();
    let mut text = String::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let vertices = geometry.vertices();
        let newell = |loop_: &[usize]| -> [f64; 3] {
            let mut n = [0.0f64; 3];
            for (position, &a) in loop_.iter().enumerate() {
                let b = loop_[(position + 1) % loop_.len()];
                let (Some(p), Some(q)) = (vertices.get(a), vertices.get(b)) else {
                    continue;
                };
                n[0] += (p[1] - q[1]) * (p[2] + q[2]);
                n[1] += (p[2] - q[2]) * (p[0] + q[0]);
                n[2] += (p[0] - q[0]) * (p[1] + q[1]);
            }
            [n[0] / 2.0, n[1] / 2.0, n[2] / 2.0]
        };
        let loops = geometry.loops();
        let Some(outer) = loops.first() else {
            continue;
        };
        let outer_area = newell(outer);
        let length = (outer_area[0].powi(2) + outer_area[1].powi(2) + outer_area[2].powi(2)).sqrt();
        let unit = if length > 0.0 {
            [
                outer_area[0] / length,
                outer_area[1] / length,
                outer_area[2] / length,
            ]
        } else {
            [0.0, 0.0, 0.0]
        };
        let area: f64 = loops
            .iter()
            .map(|loop_| {
                let v = newell(loop_);
                v[0] * unit[0] + v[1] * unit[1] + v[2] * unit[2]
            })
            .sum();
        // Area-weighted centroid of the outer loop (fan from its first
        // vertex): independent of collinear points a march adds.
        let mut centroid = [0.0f64; 3];
        let mut weight = 0.0f64;
        if let Some(&o) = outer.first().and_then(|&v| vertices.get(v)) {
            for pair in outer[1..].windows(2) {
                let (Some(&p), Some(&q)) = (vertices.get(pair[0]), vertices.get(pair[1])) else {
                    continue;
                };
                let (u, w) = (
                    [p[0] - o[0], p[1] - o[1], p[2] - o[2]],
                    [q[0] - o[0], q[1] - o[1], q[2] - o[2]],
                );
                let cross = [
                    u[1] * w[2] - u[2] * w[1],
                    u[2] * w[0] - u[0] * w[2],
                    u[0] * w[1] - u[1] * w[0],
                ];
                let a = 0.5 * (cross[0] * unit[0] + cross[1] * unit[1] + cross[2] * unit[2]);
                for axis in 0..3 {
                    centroid[axis] += a * (o[axis] + p[axis] + q[axis]) / 3.0;
                }
                weight += a;
            }
            if weight.abs() > 0.0 {
                for value in centroid.iter_mut() {
                    *value /= weight;
                }
            } else {
                centroid = o;
            }
        }
        let mut ids: Vec<u64> = geometry.ids().to_vec();
        ids.sort_unstable();
        ids.dedup();
        let provenance = geometry.provenance();
        let decision = match kept.get(&index) {
            Some(flip) => flip.to_string(),
            None => "null".to_string(),
        };
        let loops = if crate::boolean::diag::on("LOOK_FRAGMENT_DUMP_LOOPS") {
            let loop_ids: Vec<String> = geometry
                .loops()
                .iter()
                .map(|loop_| {
                    loop_
                        .iter()
                        .filter_map(|&v| geometry.ids().get(v))
                        .map(|id| id.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect();
            format!(",\"loops\":[[{}]]", loop_ids.join("],["))
        } else {
            String::new()
        };
        text.push_str(&format!(
            "{{\"i\":{index},\"leaf\":{},\"face\":{},\"area\":{area:e},\"c\":[{:e},{:e},{:e}],\"ids\":[{}],\"keep\":{decision}{loops}}}
",
            provenance.leaf(),
            provenance.face(),
            centroid[0],
            centroid[1],
            centroid[2],
            ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",")
        ));
    }
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = file.write_all(text.as_bytes());
    }
}

/// LOOK_FRAGMENT_DUMP companion (debug only, decides nothing): each
/// fragment's R4 signatures, one line per fragment index, written to
/// `<LOOK_FRAGMENT_DUMP>.sig`: `minus` and `plus` as bit strings, bit i =
/// inside leaf i on that side.
pub fn dump_signatures(signatures: &Signatures) {
    let Some(path) = std::env::var_os("LOOK_FRAGMENT_DUMP") else {
        return;
    };
    let bits = |signature: &super::boolfn::Signature| -> String {
        (0..signature.width())
            .map(|i| if signature.bit(i) { '1' } else { '0' })
            .collect()
    };
    let mut text = String::new();
    for index in 0..signatures.len() {
        let Some(signature) = signatures.get(index) else {
            continue;
        };
        text.push_str(&format!(
            "{{\"i\":{index},\"minus\":\"{}\",\"plus\":\"{}\"}}
",
            bits(signature.minus()),
            bits(signature.plus())
        ));
    }
    let mut target = std::path::PathBuf::from(path);
    let name = format!(
        "{}.sig",
        target
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    );
    target.set_file_name(name);
    use std::io::Write;
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(target)
    {
        let _ = file.write_all(text.as_bytes());
    }
}

/// The closed, manifold, oriented result assembled from kept fragments.
///
/// The result boundary is the kept fragments' sub-loops welded by their
/// 1-cell identities; the provenance rows are index-aligned with the assembled
/// result faces.
// @theorem S10
pub fn nary_assemble(fragments: &Fragments, selected: &Selected) -> Result<Realized, Cause> {
    nary_assemble_inner(None, fragments, selected)
}

/// Assembles kept fragments and runs the M1 Certified Seam Quotient transaction
/// across smooth multi-span carrier strips using `leaves` (guarded by
/// `LOOK_NO_SEAM_QUOTIENT=1`).
pub fn nary_assemble_with_leaves(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    selected: &Selected,
) -> Result<Realized, Cause> {
    nary_assemble_inner(Some(leaves), fragments, selected)
}

fn nary_assemble_inner(
    leaves: Option<&[LeafSolid]>,
    fragments: &Fragments,
    selected: &Selected,
) -> Result<Realized, Cause> {
    if selected.len() != fragments.len() {
        return Err(assembly_error(format!(
            "selection length {} does not match fragment count {}",
            selected.len(),
            fragments.len()
        )));
    }

    let weld_started = std::time::Instant::now();
    // Shared (cross-operand) vertices of the kept fragments by coordinate: an
    // authored vertex of one leaf lying on a shared vertex (a leaf's own
    // corner where the other leaf's chain passes, e.g. a cavity section
    // vertex on the cover's end face) is that vertex. Each leaf names it its
    // own way (its authored id, the other leaf's seed id), so it is welded
    // by position: within 1e-6 mm of a shared vertex, the authored key maps to
    // the shared one.
    let mut shared_points: Vec<([f64; 3], u64)> = Vec::new();
    let mut shared_seen: std::collections::HashSet<u64> = std::collections::HashSet::new();
    for (index, _) in selected.kept() {
        let Some(geometry) = fragments
            .get(index)
            .and_then(|fragment| fragment.geometry())
        else {
            continue;
        };
        for (&identity, &coordinate) in geometry.ids().iter().zip(geometry.vertices().iter()) {
            if is_shared_identity(identity) && shared_seen.insert(identity) {
                shared_points.push((coordinate, identity));
            }
        }
    }
    // A grid over `shared_points` with cells twice the 1e-6 band: a point
    // within the band of another lies in the same or an adjacent cell. The
    // lookup returns the first (lowest-slot) point within the band, as the
    // linear scan did.
    // The weld is exact (1e-9 of scale), which exceeds 1e-6 at |x| above
    // ~1000, so the cell grows with the largest coordinate.
    let weld_cell = AUTHORED_CELL.max(
        2.0 * super::incidence::exact_at(&[shared_points.iter().map(|(p, _)| *p).fold(
            [0.0f64; 3],
            |m, p| {
                [
                    m[0].max(p[0].abs()),
                    m[1].max(p[1].abs()),
                    m[2].max(p[2].abs()),
                ]
            },
        )]),
    );
    let band_cell = |point: [f64; 3]| -> [i64; 3] {
        [
            (point[0] / weld_cell).floor() as i64,
            (point[1] / weld_cell).floor() as i64,
            (point[2] / weld_cell).floor() as i64,
        ]
    };
    let mut shared_grid: std::collections::HashMap<[i64; 3], Vec<usize>> =
        std::collections::HashMap::new();
    for (slot, (point, _)) in shared_points.iter().enumerate() {
        shared_grid.entry(band_cell(*point)).or_default().push(slot);
    }
    let shared_at = |coordinate: [f64; 3]| {
        let [cx, cy, cz] = band_cell(coordinate);
        let mut first: Option<usize> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(slots) = shared_grid.get(&[cx + dx, cy + dy, cz + dz]) else {
                        continue;
                    };
                    for &slot in slots {
                        let (point, _) = shared_points[slot];
                        let gap = ((point[0] - coordinate[0]).powi(2)
                            + (point[1] - coordinate[1]).powi(2)
                            + (point[2] - coordinate[2]).powi(2))
                        .sqrt();
                        // R6 pairs by name; coordinates weld two shared
                        // names only when they are exactly one point (1e-9 of
                        // scale, Certified). Two names within the band but
                        // not exact are the table's Snapped decision to keep
                        // two points (the near-band policy), never re-merged
                        // here. `LOOK_NO_W6=1`: the old absolute 1e-6.
                        let weld =
                            if super::incidence::reconcile_off(super::incidence::Reconcile::W6) {
                                1.0e-6
                            } else {
                                super::incidence::exact_at(&[point, coordinate])
                            };
                        if gap <= weld && first.is_none_or(|current| slot < current) {
                            first = Some(slot);
                        }
                    }
                }
            }
        }
        first.map(|slot| (shared_points[slot].1, shared_points[slot].0))
    };
    let mut indices: std::collections::HashMap<(Option<usize>, u64), usize> =
        std::collections::HashMap::new();
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    // Shared (cross-operand) vertices already interned, by coordinate: two
    // shared identities minted for one point (a seed and a border spike at
    // the same place) are one vertex of the result.
    let mut shared_by_point: Vec<([f64; 3], usize)> = Vec::new();
    // A grid over `shared_by_point` with cells twice the 1e-9 match band: a
    // point within the band of another lies in the same or an adjacent cell.
    let mut shared_cells: std::collections::HashMap<[i64; 3], Vec<usize>> =
        std::collections::HashMap::new();
    let cell_of = |point: [f64; 3]| -> [i64; 3] {
        [
            (point[0] / SHARED_CELL).floor() as i64,
            (point[1] / SHARED_CELL).floor() as i64,
            (point[2] / SHARED_CELL).floor() as i64,
        ]
    };
    let mut faces: Vec<(Vec<usize>, Vec<Vec<usize>>)> = Vec::new();
    let mut provenance: Vec<FaceProvenance> = Vec::new();
    let mut face_flips: Vec<bool> = Vec::new();
    let mut trace_edges: rustc_hash::FxHashSet<(usize, usize)> = Default::default();
    let mut cut_edges: rustc_hash::FxHashSet<(usize, usize)> = Default::default();

    let clean_loop = |mut mapped: Vec<usize>, flip: bool| -> Vec<usize> {
        if flip {
            mapped.reverse();
        }
        // One identity twice in a row is a zero-length edge: the same
        // vertex, so the loop keeps it once. A loop left with fewer than
        // three vertices bounds nothing and is not a face.
        let before = mapped.len();
        mapped.dedup();
        while mapped.len() > 1 && mapped.first() == mapped.last() {
            mapped.pop();
        }
        if mapped.len() != before {
            super::witness::event("r6", "zero_length_edge_dropped"); // @witness(r6.zero_length_edge_dropped)
        }
        // A step there and straight back (`a -> b -> a`) is a spike: it
        // traverses one edge both ways inside one face and bounds zero
        // area, so the loop keeps `a` once. Each removal shortens the
        // loop, so the pass ends.
        let mut spiked = false;
        loop {
            let count = mapped.len();
            if count < 3 {
                break;
            }
            let tip =
                (0..count).find(|&i| mapped[(i + count - 1) % count] == mapped[(i + 1) % count]);
            let Some(tip) = tip else { break };
            let after = (tip + 1) % count;
            let (first, second) = if tip < after {
                (tip, after)
            } else {
                (after, tip)
            };
            mapped.remove(second);
            mapped.remove(first);
            spiked = true;
        }
        if spiked {
            super::witness::event("r6", "spike_dropped"); // @witness(r6.spike_dropped)
        }
        mapped
    };

    for (index, flip) in selected.kept() {
        let Some(fragment) = fragments.get(index) else {
            return Err(assembly_error(format!(
                "selection names fragment {index}, which does not exist"
            )));
        };
        let Some(geometry) = fragment.geometry() else {
            return Err(assembly_error(format!(
                "kept fragment {index} carries no R3 geometry"
            )));
        };
        let source = geometry.provenance();
        let leaf = source.leaf();
        let ids = geometry.ids();
        let coordinates = geometry.vertices();
        let mut mapped_loops: Vec<Vec<usize>> = Vec::with_capacity(geometry.loops().len());
        for loop_ in geometry.loops() {
            let mut mapped: Vec<usize> = Vec::with_capacity(loop_.len());
            for &local in loop_ {
                let (Some(&identity), Some(&coordinate)) = (ids.get(local), coordinates.get(local))
                else {
                    return Err(assembly_error(format!(
                        "kept fragment {index} names an out-of-range sub-vertex"
                    )));
                };
                // A cross-operand arc vertex welds by its shared identity
                // alone; every authored (or face-local) vertex keeps the
                // owning leaf in its key.
                let (key, coordinate) = if is_shared_identity(identity) {
                    ((None, identity), coordinate)
                } else {
                    match shared_at(coordinate) {
                        Some((shared, point)) => {
                            super::witness::event("r6", "authored_welded_to_shared"); // @witness(r6.authored_welded_to_shared)
                            ((None, shared), point)
                        }
                        None => ((Some(leaf), identity), coordinate),
                    }
                };
                match indices.get(&key).copied() {
                    Some(global) => {
                        let Some(existing) = vertices.get(global) else {
                            return Err(assembly_error(format!(
                                "kept fragment {index} maps to an absent global vertex"
                            )));
                        };
                        if !same_point(*existing, coordinate) {
                            return Err(assembly_error(format!(
                                "identity {:?} carries two different coordinates",
                                key
                            )));
                        }
                    }
                    None => {
                        // The first interned shared vertex (lowest insertion
                        // slot) within the band, as a linear scan would find.
                        let same_point = if key.0.is_none() {
                            let [cx, cy, cz] = cell_of(coordinate);
                            let mut first: Option<usize> = None;
                            for dx in -1..=1 {
                                for dy in -1..=1 {
                                    for dz in -1..=1 {
                                        let Some(slots) =
                                            shared_cells.get(&[cx + dx, cy + dy, cz + dz])
                                        else {
                                            continue;
                                        };
                                        for &slot in slots {
                                            let (point, _) = shared_by_point[slot];
                                            if (point[0] - coordinate[0]).abs() <= 1.0e-9
                                                && (point[1] - coordinate[1]).abs() <= 1.0e-9
                                                && (point[2] - coordinate[2]).abs() <= 1.0e-9
                                                && first.is_none_or(|current| slot < current)
                                            {
                                                first = Some(slot);
                                            }
                                        }
                                    }
                                }
                            }
                            first.map(|slot| shared_by_point[slot].1)
                        } else {
                            None
                        };
                        match same_point {
                            Some(global) => {
                                super::witness::event("r6", "shared_identities_one_point"); // @witness(r6.shared_identities_one_point)
                                indices.insert(key, global);
                            }
                            None => {
                                let global = vertices.len();
                                indices.insert(key, global);
                                vertices.push(coordinate);
                                if key.0.is_none() {
                                    shared_cells
                                        .entry(cell_of(coordinate))
                                        .or_default()
                                        .push(shared_by_point.len());
                                    shared_by_point.push((coordinate, global));
                                }
                            }
                        }
                    }
                }
                let Some(global) = indices.get(&key).copied() else {
                    return Err(assembly_error(format!(
                        "kept fragment {index} failed to intern its vertex identity"
                    )));
                };
                mapped.push(global);
            }
            mapped_loops.push(clean_loop(mapped, flip));
        }
        let mut iter = mapped_loops.into_iter();
        let Some(outer) = iter.next() else {
            continue;
        };
        if outer.len() < 3 {
            continue;
        }
        // Record undirected global edges originating from `CellSegmentSource::Trace`
        // so the post-R5 seam quotient never eliminates a physical intersection edge.
        if leaves.is_some() {
            let mut local_to_global: Vec<Option<usize>> = vec![None; ids.len()];
            for (slot, (&identity, &coordinate)) in ids.iter().zip(coordinates.iter()).enumerate() {
                let key = if is_shared_identity(identity) {
                    (None, identity)
                } else {
                    match shared_at(coordinate) {
                        Some((shared, _)) => (None, shared),
                        None => (Some(leaf), identity),
                    }
                };
                local_to_global[slot] = indices.get(&key).copied();
            }
            let mut seg_idx = 0usize;
            let sources = geometry.edge_sources();
            for lp in geometry.loops() {
                let n = lp.len();
                for k in 0..n {
                    let src = sources.get(seg_idx);
                    if src == Some(&CellSegmentSource::Trace)
                        || src == Some(&CellSegmentSource::Cut)
                    {
                        if let (Some(ga), Some(gb)) = (
                            local_to_global.get(lp[k]).copied().flatten(),
                            local_to_global.get(lp[(k + 1) % n]).copied().flatten(),
                        ) {
                            if ga != gb {
                                let edge = (ga.min(gb), ga.max(gb));
                                if src == Some(&CellSegmentSource::Trace) {
                                    trace_edges.insert(edge);
                                } else {
                                    cut_edges.insert(edge);
                                }
                            }
                        }
                    }
                    seg_idx += 1;
                }
            }
        }
        let holes: Vec<Vec<usize>> = iter.filter(|h| h.len() >= 3).collect();
        let result_face = u32::try_from(faces.len()).map_err(|_| {
            assembly_error(format!(
                "assembled face index {} does not fit in u32",
                faces.len()
            ))
        })?;
        faces.push((outer, holes));
        provenance.push(FaceProvenance::new(result_face, leaf, source.face()));
        face_flips.push(flip);
    }

    if faces.is_empty() {
        return Err(assembly_error(
            "the kept set is empty: there is no closed result boundary",
        ));
    }

    super::witness::stage_time("R6.weld", weld_started, &format!("faces={}", faces.len()));
    let parts_started = std::time::Instant::now();
    if super::dlog::on() {
        // The decision log's form of the assembly check: every edge of the
        // kept faces not used exactly once each way, before any repair.
        let mut uses: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        for (outer, holes) in &faces {
            for loop_ in std::iter::once(outer).chain(holes.iter()) {
                let count = loop_.len();
                for step in 0..count {
                    let (a, b) = (loop_[step], loop_[(step + 1) % count]);
                    let entry = uses.entry((a.min(b), a.max(b))).or_default();
                    entry.0 += 1;
                    entry.1 += usize::from(a < b);
                }
            }
        }
        let id_of = |global: usize| {
            indices
                .iter()
                .find(|(_, &index)| index == global)
                .map(|(key, _)| key.1)
        };
        for ((a, b), (count, forward)) in &uses {
            if *count == 2 && *forward == 1 {
                continue;
            }
            let mut record = super::dlog::record("R6", "bad_edge")
                .outcome("unpaired_before_repair")
                .text(|| {
                    format!(
                        "uses {count} forward {forward}; {:?} -> {:?}",
                        vertices.get(*a),
                        vertices.get(*b)
                    )
                });
            for global in [*a, *b] {
                if let Some(id) = id_of(global) {
                    record = record.id(id);
                }
            }
            if let Some(point) = vertices.get(*a) {
                record = record.point(*point);
            }
            record.emit();
        }
    }
    if crate::boolean::diag::on("LOOK_ASSEMBLY_TRACE") {
        // Every undirected edge of the kept faces with its directed uses;
        // a closed oriented boundary uses each exactly once each way.
        let mut uses: BTreeMap<(usize, usize), Vec<(usize, bool)>> = BTreeMap::new();
        for (face_index, (outer, holes)) in faces.iter().enumerate() {
            for loop_ in std::iter::once(outer).chain(holes.iter()) {
                let count = loop_.len();
                for step in 0..count {
                    let (a, b) = (loop_[step], loop_[(step + 1) % count]);
                    let key = (a.min(b), a.max(b));
                    uses.entry(key).or_default().push((face_index, a < b));
                }
            }
        }
        let mut bins: BTreeMap<String, usize> = BTreeMap::new();
        let mut shown = 0usize;
        for (edge, list) in &uses {
            let forward = list.iter().filter(|(_, f)| *f).count();
            let ok = list.len() == 2 && forward == 1;
            if ok {
                continue;
            }
            let leaves_used: BTreeSet<usize> = list
                .iter()
                .filter_map(|(face, _)| provenance.get(*face).map(|p| p.source_leaf()))
                .collect();
            let bin = format!(
                "uses={} forward={} leaves={leaves_used:?}",
                list.len(),
                forward
            );
            *bins.entry(bin).or_default() += 1;
            if shown < super::diag::limit("LOOK_ASSEMBLY_SHOW", 12) {
                shown += 1;
                let faces_desc: Vec<String> = list
                    .iter()
                    .map(|(face, fwd)| {
                        let source = provenance
                            .get(*face)
                            .map(|p| (p.source_leaf(), p.source_face()));
                        format!("{source:?}{}", if *fwd { "+" } else { "-" })
                    })
                    .collect();
                let identity_of = |global: usize| {
                    indices
                        .iter()
                        .find(|(_, &index)| index == global)
                        .map(|(key, _)| format!("{:?}:{:#x}", key.0, key.1))
                };
                eprintln!(
                    "ASSEMBLY bad edge {:?} ids={:?}/{:?} at {:?} -> {:?} faces={faces_desc:?}",
                    edge,
                    identity_of(edge.0),
                    identity_of(edge.1),
                    vertices.get(edge.0),
                    vertices.get(edge.1)
                );
                if super::provenance::on() {
                    for global in [edge.0, edge.1] {
                        if let Some((key, _)) = indices.iter().find(|(_, &index)| index == global) {
                            eprintln!(
                                "  PROV {:#x} ({}): {}",
                                key.1,
                                super::provenance::name(key.1),
                                super::provenance::line(key.1)
                            );
                        }
                    }
                }
            }
        }
        for (bin, count) in &bins {
            eprintln!("ASSEMBLY bin {bin} = {count}");
        }
        let mut per_leaf: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
        for (face, (outer, _)) in faces.iter().enumerate() {
            let Some(leaf) = provenance.get(face).map(|p| p.source_leaf()) else {
                continue;
            };
            let entry = per_leaf.entry(leaf).or_default();
            entry.0 += 1;
            if outer.iter().any(|&v| {
                vertices
                    .get(v)
                    .is_some_and(|p| (p[0] + 1700.0).abs() < 1.0e-6)
            }) {
                entry.1 += 1;
            }
        }
        eprintln!("ASSEMBLY kept faces per leaf (total, touching x=-1700): {per_leaf:?}");
        for (face, (outer, _)) in faces.iter().enumerate() {
            let count = outer.len();
            let mut seen: BTreeMap<(usize, usize), usize> = BTreeMap::new();
            for step in 0..count {
                let (a, b) = (outer[step], outer[(step + 1) % count]);
                if let Some(first) = seen.insert((a.min(b), a.max(b)), step) {
                    eprintln!(
                        "ASSEMBLY fin face={face} source={:?} n={count} edge=({a},{b}) steps={first},{step} loop={outer:?}",
                        provenance
                            .get(face)
                            .map(|p| (p.source_leaf(), p.source_face()))
                    );
                }
            }
        }
        // Which kept faces (any leaf) contain the first few bad edges' vertices.
        let mut probes: Vec<usize> = Vec::new();
        for (edge, list) in &uses {
            let forward = list.iter().filter(|(_, f)| *f).count();
            if !(list.len() == 2 && forward == 1) && probes.len() < 6 {
                probes.push(edge.0);
            }
        }
        for vertex in probes {
            let holders: Vec<String> = faces
                .iter()
                .enumerate()
                .filter(|(_, (outer, holes))| {
                    outer.contains(&vertex) || holes.iter().any(|h| h.contains(&vertex))
                })
                .map(|(face, (outer, _))| {
                    let source = provenance
                        .get(face)
                        .map(|p| (p.source_leaf(), p.source_face()));
                    format!("{source:?} n={}", outer.len())
                })
                .collect();
            eprintln!("ASSEMBLY vertex {vertex} held by {holders:?}");
        }
    }
    let shared_global: Vec<bool> = {
        let mut flags = vec![false; vertices.len()];
        for (key, &global) in &indices {
            if key.0.is_none() {
                if let Some(flag) = flags.get_mut(global) {
                    *flag = true;
                }
            }
        }
        flags
    };
    let make_face_inputs = |list: &[(Vec<usize>, Vec<Vec<usize>>)]| -> Vec<LeafFaceInput> {
        list.iter()
            .map(|(outer, holes)| LeafFaceInput {
                carriers: assembled_carriers(outer.len()),
                hole_carriers: holes.iter().map(|h| assembled_carriers(h.len())).collect(),
                loop_: outer.clone(),
                holes: holes.clone(),
                net: None,
                outer_uv: Vec::new(),
                hole_uvs: Vec::new(),
                carrier_id: None,
                span_uv_domain: None,
            })
            .collect()
    };
    let boundary = match LeafBoundary::from_face_inputs(vertices.clone(), make_face_inputs(&faces))
        .or_else(|| {
            if faces.iter().any(|(_, holes)| !holes.is_empty()) {
                return None;
            }
            let loops: Vec<_> = faces.iter().map(|(outer, _)| outer.as_slice()).collect();
            let (points, separated) = super::shell_contact::separate(&vertices, &loops)?;
            let separated = separated
                .into_iter()
                .map(|face| {
                    let carriers = assembled_carriers(face.len());
                    (face, carriers)
                })
                .collect();
            LeafBoundary::from_parts(points, separated)
        }) {
        Some(boundary) => boundary,
        None => {
            // Repair, only when assembly would otherwise refuse: an authored
            // vertex of one leaf that ends an unpaired edge and lies within
            // tau_in of a shared vertex that also ends an unpaired edge is
            // that vertex (a leaf corner a hair off the other leaf's
            // crossing, below the construction tolerance). It is merged, the
            // collapsed edges and faces drop out, and assembly is retried.
            let tau_in = truck_epistemics::Policy::default_construction().tau_in;
            let mut uses: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
            for (outer, holes) in &faces {
                for loop_ in std::iter::once(outer).chain(holes.iter()) {
                    let count = loop_.len();
                    for step in 0..count {
                        let (a, b) = (loop_[step], loop_[(step + 1) % count]);
                        let entry = uses.entry((a.min(b), a.max(b))).or_default();
                        entry.0 += 1;
                        if a < b {
                            entry.1 += 1;
                        }
                    }
                }
            }
            let bad: BTreeSet<usize> = uses
                .iter()
                .filter(|(_, (count, forward))| !(*count == 2 && *forward == 1))
                .flat_map(|((a, b), _)| [*a, *b])
                .collect();
            let mut remap: BTreeMap<usize, usize> = BTreeMap::new();
            for &vertex in &bad {
                if shared_global.get(vertex).copied().unwrap_or(true) {
                    continue;
                }
                let Some(point) = vertices.get(vertex) else {
                    continue;
                };
                let nearest = bad
                    .iter()
                    .filter(|&&other| shared_global.get(other).copied().unwrap_or(false))
                    .filter_map(|&other| {
                        let target = vertices.get(other)?;
                        let gap = ((point[0] - target[0]).powi(2)
                            + (point[1] - target[1]).powi(2)
                            + (point[2] - target[2]).powi(2))
                        .sqrt();
                        (gap <= tau_in).then_some((gap, other))
                    })
                    .min_by(|left, right| left.0.total_cmp(&right.0));
                if let Some((gap, target)) = nearest {
                    super::dlog::record("R6", "subtolerance_vertex_merged")
                        .outcome("merged")
                        .gap(gap, "tau_in", tau_in)
                        .point(*point)
                        .text(|| format!("assembly vertex {vertex} -> {target}"))
                        .emit();
                    remap.insert(vertex, target);
                }
            }
            if remap.is_empty() {
                return Err(assembly_error(
                    "the kept fragments do not form a closed, consistently oriented boundary",
                ));
            }
            super::witness::event_by("r6", "subtolerance_vertex_merged", remap.len() as u64); // @witness(r6.subtolerance_vertex_merged)
            let clean_remapped = |lp: &[usize]| -> Vec<usize> {
                let mut cleaned: Vec<usize> = Vec::with_capacity(lp.len());
                for v in lp.iter().map(|v| *remap.get(v).unwrap_or(v)) {
                    // @allow(R2-semantic-default): an unmapped vertex keeps its own index
                    if cleaned.last() != Some(&v) {
                        cleaned.push(v);
                    }
                }
                while cleaned.len() > 1 && cleaned.first() == cleaned.last() {
                    cleaned.pop();
                }
                cleaned
            };
            let mut repaired_faces: Vec<(Vec<usize>, Vec<Vec<usize>>)> =
                Vec::with_capacity(faces.len());
            let mut repaired_provenance = Vec::with_capacity(provenance.len());
            let mut repaired_flips = Vec::with_capacity(face_flips.len());
            for (((outer, holes), source), &flip) in
                faces.iter().zip(provenance.iter()).zip(face_flips.iter())
            {
                let cleaned_outer = clean_remapped(outer);
                if cleaned_outer.len() < 3 {
                    continue;
                }
                let cleaned_holes: Vec<Vec<usize>> = holes
                    .iter()
                    .map(|h| clean_remapped(h))
                    .filter(|h| h.len() >= 3)
                    .collect();
                repaired_faces.push((cleaned_outer, cleaned_holes));
                repaired_provenance.push(*source);
                repaired_flips.push(flip);
            }
            provenance = repaired_provenance;
            face_flips = repaired_flips;
            match LeafBoundary::from_face_inputs(
                vertices.clone(),
                make_face_inputs(&repaired_faces),
            ) {
                Some(boundary) => boundary,
                None => {
                    return Err(assembly_error(
                        "the kept fragments do not form a closed, consistently oriented boundary",
                    ));
                }
            }
        }
    };
    super::witness::stage_time("R6.from_parts", parts_started, "");
    let gate_started = std::time::Instant::now();
    let passes = homology_passes(&boundary);
    super::witness::stage_time("R6.homology_gate", gate_started, "");
    if !passes {
        return Err(assembly_error(
            "the assembled complex fails the chi/homology gate",
        ));
    }
    let (boundary, provenance) = if let Some(leaves) = leaves {
        let sq_started = std::time::Instant::now();
        let res = super::seam_quotient::apply_seam_quotient(
            leaves,
            Some((fragments, selected)),
            &boundary,
            &provenance,
            &face_flips,
            &trace_edges,
            &cut_edges,
        )
        .unwrap_or((boundary, provenance));
        super::witness::stage_time("R6.seam_quotient", sq_started, "");
        res
    } else {
        (boundary, provenance)
    };
    let witness_started = std::time::Instant::now();
    let witness = assembly_witness(&boundary, &provenance);
    super::witness::stage_time("R6.witness_hash", witness_started, "");
    let hints =
        super::result_table::ResultTable::capture_source_hints(leaves, &boundary, &provenance);
    Ok(Realized::from_assembly(witness, boundary, provenance).with_lazy_result_table(hints))
}

/// Upgrades an assembled [`Realized`] solid into a leaf-grade [`LeafSolid`]
/// whose faces carry exact [`super::nary::RationalNet`]s (planar polygon nets
/// for flat faces and clipped source nets with `loop_uv` for curved faces),
/// ready to enter a parent R2-R6 realization. Returns `None` when any non-quad
/// face cannot be given a verified net, so callers can fall back to flattening.
pub fn realized_to_leaf_solid(
    realized: &Realized,
    fragments: &Fragments,
    selected: &Selected,
    leaves: &[LeafSolid],
) -> Option<LeafSolid> {
    let boundary = realized.assembled()?;
    let vertices = boundary.vertices();
    let provenance = realized.provenance();
    if provenance.len() != boundary.faces().len() {
        return None;
    }

    // Index UV samples recorded by R3 per `(source_leaf, source_face)`.
    let mut uv_samples: BTreeMap<(usize, u32), Vec<([f64; 3], [f64; 2])>> = BTreeMap::new();
    for (frag_idx, _) in selected.kept() {
        let Some(geom) = fragments.get(frag_idx).and_then(|f| f.geometry()) else {
            continue;
        };
        if geom.uvs().len() != geom.vertices().len() || geom.uvs().is_empty() {
            continue;
        }
        let key = (geom.provenance().leaf(), geom.provenance().face());
        let entry = uv_samples.entry(key).or_default();
        for (&p, &uv) in geom.vertices().iter().zip(geom.uvs().iter()) {
            entry.push((p, uv));
        }
    }

    let mut faces_with_nets = Vec::with_capacity(boundary.faces().len());
    for (face, prov) in boundary.faces().iter().zip(provenance.iter()) {
        if !face.holes().is_empty() {
            return None;
        }
        let loop_ = face.loop_();
        let carriers = face.carriers().to_vec();
        let src_leaf = leaves.get(prov.source_leaf())?;
        let src_face = src_leaf
            .boundary()
            .faces()
            .get(prov.source_face() as usize)?;
        let net = match src_face.net() {
            Some(src_net) if is_planar_net(src_net) => {
                if loop_.len() == 4 {
                    None
                } else {
                    planar_polygon_net(vertices, loop_)
                }
            }
            Some(src_net) => {
                let key = (prov.source_leaf(), prov.source_face());
                let samples = uv_samples.get(&key).map(|v| v.as_slice()).unwrap_or(&[]);
                let src_verts = src_leaf.boundary().vertices();
                let src_loop = src_face.loop_();
                let src_loop_uv = src_net.loop_uv();
                let mut loop_uv = Vec::with_capacity(loop_.len());
                let mut ok = true;
                for &vi in loop_ {
                    let p = *vertices.get(vi)?;
                    let scale = 1.0 + p[0].abs().max(p[1].abs()).max(p[2].abs());
                    let tol = 1.0e-4 * scale;
                    let mut best: Option<(f64, [f64; 2])> = None;
                    for &(sp, uv) in samples {
                        let d = ((sp[0] - p[0]).powi(2)
                            + (sp[1] - p[1]).powi(2)
                            + (sp[2] - p[2]).powi(2))
                        .sqrt();
                        if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                            best = Some((d, uv));
                        }
                    }
                    if best.is_none() {
                        for (&sv, &uv) in src_loop.iter().zip(src_loop_uv.iter()) {
                            let Some(&sp) = src_verts.get(sv) else {
                                continue;
                            };
                            let d = ((sp[0] - p[0]).powi(2)
                                + (sp[1] - p[1]).powi(2)
                                + (sp[2] - p[2]).powi(2))
                            .sqrt();
                            if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                                best = Some((d, uv));
                            }
                        }
                    }
                    match best {
                        Some((_, uv)) if uv[0].is_finite() && uv[1].is_finite() => {
                            loop_uv.push([uv[0].clamp(0.0, 1.0), uv[1].clamp(0.0, 1.0)]);
                        }
                        _ => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    return None;
                }
                let (du, dv) = src_net.degrees();
                let clipped = super::nary::RationalNet::from_parts(
                    du,
                    dv,
                    src_net.knots_u().to_vec(),
                    src_net.knots_v().to_vec(),
                    src_net.points().to_vec(),
                    src_net.weights().to_vec(),
                    loop_uv,
                )?;
                Some(clipped)
            }
            None => {
                if loop_.len() == 4 {
                    None
                } else {
                    planar_polygon_net(vertices, loop_)
                }
            }
        };
        if loop_.len() != 4 && net.is_none() {
            return None;
        }
        let is_curved = net.as_ref().is_some_and(|n| !is_planar_net(n));
        let carriers = if is_curved {
            vec![super::nary::CarrierClass::Spline; loop_.len()]
        } else {
            carriers
        };
        let outer_uv = if !face.outer_uv().is_empty() {
            face.outer_uv().to_vec()
        } else if is_curved && loop_.len() > 4 {
            net.as_ref().map_or_else(Vec::new, |n| n.loop_uv().to_vec())
        } else {
            Vec::new()
        };
        let (carrier_id, span_uv_domain) = match (face.carrier_id(), face.span_uv_domain()) {
            (Some(cid), Some(dom)) => (Some(cid), Some(dom)),
            _ if is_curved => (
                Some(super::nary::CarrierId(faces_with_nets.len() as u32)),
                Some(super::nary::CarrierProjection::SpanUv {
                    lo: [0.0, 0.0],
                    hi: [1.0, 1.0],
                }),
            ),
            _ => (None, None),
        };
        faces_with_nets.push(LeafFaceInput {
            loop_: loop_.to_vec(),
            carriers,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv,
            hole_uvs: Vec::new(),
            carrier_id,
            span_uv_domain,
        });
    }
    let upgraded = LeafBoundary::from_face_inputs(vertices.to_vec(), faces_with_nets)?;
    Some(LeafSolid::from_boundary(realized.witness(), upgraded))
}

fn is_planar_net(net: &super::nary::RationalNet) -> bool {
    if net.degrees() != (1, 1) {
        return false;
    }
    let pts = net.points();
    let wts = net.weights();
    if pts.len() != 4 || wts.len() != 4 {
        return false;
    }
    if wts
        .iter()
        .any(|w| (*w - wts[0]).abs() > 1.0e-12 * (1.0 + wts[0].abs()))
    {
        return false;
    }
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let n = cross(sub(pts[1], pts[0]), sub(pts[2], pts[0]));
    let len = dot(n, n).sqrt();
    if !(len > 0.0) {
        return false;
    }
    let scale = pts
        .iter()
        .map(|p| p[0].abs().max(p[1].abs()).max(p[2].abs()))
        .fold(1.0_f64, f64::max);
    let dist = dot(sub(pts[3], pts[0]), n).abs() / len;
    dist <= 1.0e-9 * scale
}

fn planar_polygon_net(vertices: &[[f64; 3]], loop_: &[usize]) -> Option<super::nary::RationalNet> {
    if loop_.len() < 3 {
        return None;
    }
    let points: Vec<[f64; 3]> = loop_
        .iter()
        .map(|&index| vertices.get(index).copied())
        .collect::<Option<_>>()?;
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let mut normal = [0.0; 3];
    for (index, &a) in points.iter().enumerate() {
        let b = points[(index + 1) % points.len()];
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = dot(normal, normal).sqrt();
    if !(length > 0.0) {
        return None;
    }
    let normal = [normal[0] / length, normal[1] / length, normal[2] / length];
    let origin = points[0];
    let mut e1 = None;
    for &p in &points[1..] {
        let d = sub(p, origin);
        let l = dot(d, d).sqrt();
        if l > 1.0e-12 {
            e1 = Some([d[0] / l, d[1] / l, d[2] / l]);
            break;
        }
    }
    let e1 = e1?;
    let e2 = cross(normal, e1);
    let size = points
        .iter()
        .map(|&p| dot(sub(p, origin), sub(p, origin)).sqrt())
        .fold(0.0_f64, f64::max);
    if points
        .iter()
        .any(|&p| dot(sub(p, origin), normal).abs() > 1.0e-6 * size.max(1.0))
    {
        return None;
    }
    let local: Vec<[f64; 2]> = points
        .iter()
        .map(|&p| [dot(sub(p, origin), e1), dot(sub(p, origin), e2)])
        .collect();
    let (mut s0, mut s1, mut t0, mut t1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &[s, t] in &local {
        s0 = s0.min(s);
        s1 = s1.max(s);
        t0 = t0.min(t);
        t1 = t1.max(t);
    }
    let (ds, dt) = (s1 - s0, t1 - t0);
    if !(ds > 0.0 && dt > 0.0) {
        return None;
    }
    let corner = |s: f64, t: f64| -> [f64; 3] {
        [
            origin[0] + s * e1[0] + t * e2[0],
            origin[1] + s * e1[1] + t * e2[1],
            origin[2] + s * e1[2] + t * e2[2],
        ]
    };
    let control = vec![
        corner(s0, t0),
        corner(s1, t0),
        corner(s0, t1),
        corner(s1, t1),
    ];
    let loop_uv: Vec<[f64; 2]> = local
        .iter()
        .map(|&[s, t]| {
            [
                ((s - s0) / ds).clamp(0.0, 1.0),
                ((t - t0) / dt).clamp(0.0, 1.0),
            ]
        })
        .collect();
    super::nary::RationalNet::from_parts(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        control,
        vec![1.0; 4],
        loop_uv,
    )
}

/// Direct assembly of a single boolean-free leaf solid (`Expr::Var(0)`).
/// Produces the exact same vertex ordering, face loops, carriers, provenance,
/// homology gate validation, and witness hash as running R2-R6 with zero contacts.
pub fn realize_single_leaf(leaf: &LeafSolid) -> Option<Realized> {
    let src = leaf.boundary();
    let src_verts = src.vertices();
    let src_faces = src.faces();
    if src_faces.is_empty() {
        return None;
    }
    let mut remap: Vec<usize> = vec![usize::MAX; src_verts.len()];
    let mut vertices: Vec<[f64; 3]> = Vec::with_capacity(src_verts.len());
    let mut faces: Vec<LeafFaceInput> = Vec::with_capacity(src_faces.len());
    let mut provenance: Vec<FaceProvenance> = Vec::with_capacity(src_faces.len());

    let mut map_loop = |lp: &[usize]| -> Option<Vec<usize>> {
        let mut mapped: Vec<usize> = Vec::with_capacity(lp.len());
        for &v in lp {
            let coord = *src_verts.get(v)?;
            if !coord.iter().all(|c| c.is_finite()) {
                return None;
            }
            let global = if remap[v] != usize::MAX {
                remap[v]
            } else {
                let g = vertices.len();
                remap[v] = g;
                vertices.push(coord);
                g
            };
            mapped.push(global);
        }
        mapped.dedup();
        while mapped.len() > 1 && mapped.first() == mapped.last() {
            mapped.pop();
        }
        loop {
            let count = mapped.len();
            if count < 3 {
                break;
            }
            let tip =
                (0..count).find(|&i| mapped[(i + count - 1) % count] == mapped[(i + 1) % count]);
            let Some(tip) = tip else { break };
            let after = (tip + 1) % count;
            let (first, second) = if tip < after {
                (tip, after)
            } else {
                (after, tip)
            };
            mapped.remove(second);
            mapped.remove(first);
        }
        Some(mapped)
    };

    for (src_face_idx, face) in src_faces.iter().enumerate() {
        let mapped = map_loop(face.loop_())?;
        if mapped.len() < 3 {
            continue;
        }
        let mut holes = Vec::with_capacity(face.holes().len());
        for h in face.holes() {
            let mh = map_loop(h)?;
            if mh.len() >= 3 {
                holes.push(mh);
            }
        }
        let carriers = assembled_carriers(mapped.len());
        let hole_carriers = holes.iter().map(|h| assembled_carriers(h.len())).collect();
        let result_face = u32::try_from(faces.len()).ok()?;
        let src_face_u32 = u32::try_from(src_face_idx).ok()?;
        faces.push(LeafFaceInput {
            loop_: mapped,
            carriers,
            holes,
            hole_carriers,
            net: None,
            outer_uv: face.outer_uv().to_vec(),
            hole_uvs: face.hole_uvs().to_vec(),
            carrier_id: face.carrier_id(),
            span_uv_domain: face.span_uv_domain(),
        });
        provenance.push(FaceProvenance::new(result_face, 0, src_face_u32));
    }
    if faces.is_empty() {
        return None;
    }
    let boundary = LeafBoundary::from_face_inputs(vertices, faces)?;
    if !homology_passes(&boundary) {
        return None;
    }
    let face_flips = vec![false; boundary.faces().len()];
    let empty_traces = rustc_hash::FxHashSet::default();
    let (boundary, provenance) = super::seam_quotient::apply_seam_quotient(
        std::slice::from_ref(leaf),
        None,
        &boundary,
        &provenance,
        &face_flips,
        &empty_traces,
        &empty_traces,
    )
    .unwrap_or((boundary, provenance));
    let witness = assembly_witness(&boundary, &provenance);
    let hints = super::result_table::ResultTable::capture_source_hints(
        Some(std::slice::from_ref(leaf)),
        &boundary,
        &provenance,
    );
    Some(Realized::from_assembly(witness, boundary, provenance).with_lazy_result_table(hints))
}

/// Whether the assembled boundary clears the landed chi/homology gate.
///
/// The gate consumes a `Shell`; the assembly builds the same finite complex
/// with shared edge objects (so the gate sees each 1-cell once, not once per
/// incident face) and the boundary's own vertex identities. A point identity
/// may belong to two closed shells: validate each edge-connected shell, not
/// the homology of their vertex-glued union. Shared edges remain shared and
/// an edge with more than two incident faces still fails the unchanged gate.
pub(crate) fn homology_passes(boundary: &LeafBoundary) -> bool {
    let vertices: Vec<Vertex<[f64; 3]>> = boundary
        .vertices()
        .iter()
        .copied()
        .map(Vertex::new)
        .collect();
    let mut edges: rustc_hash::FxHashMap<(usize, usize), Edge<[f64; 3], ()>> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(
            boundary.faces().len() * 2,
            Default::default(),
        );
    let mut shell: Shell<[f64; 3], (), ()> = Shell::new();
    for face in boundary.faces() {
        let mut wires: Vec<Wire<[f64; 3], ()>> = Vec::with_capacity(1 + face.holes().len());
        for loop_ in face.all_loops() {
            let count = loop_.len();
            let mut wire_edges: Vec<Edge<[f64; 3], ()>> = Vec::with_capacity(count);
            let mut step = 0usize;
            while step < count {
                let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count))
                else {
                    return false;
                };
                let key = if from <= to { (from, to) } else { (to, from) };
                let (Some(low), Some(high)) = (vertices.get(key.0), vertices.get(key.1)) else {
                    return false;
                };
                let base = edges
                    .entry(key)
                    .or_insert_with(|| Edge::new_unchecked(low, high, ()));
                let mut edge = base.clone();
                if from > to {
                    edge.invert();
                }
                wire_edges.push(edge);
                step += 1;
            }
            wires.push(Wire::from(wire_edges));
        }
        shell.push(Face::new_unchecked(wires, ()));
    }
    let gate_started = std::time::Instant::now();
    let components = shell.connected_components();
    let verdict = !components.is_empty()
        && components
            .iter()
            .all(|component| crate::gates::homology::chi_homology_gate(component).is_ok());
    if !verdict && crate::boolean::diag::on("LOOK_ASSEMBLY_TRACE") {
        let diagnosis = truck_topology::manifold::diagnose(&shell);
        eprintln!(
            "ASSEMBLY gate: condition={:?} boundary={} irregular={} orientation={} homology={:?}",
            diagnosis.shell_condition,
            diagnosis.boundary_edges.len(),
            diagnosis.irregular_edges.len(),
            diagnosis.orientation_conflicts.len(),
            crate::gates::homology::mod2_homology(&shell).map(|h| (h.chi, h.betti)),
        );
    }
    super::witness::stage_time("R6.homology_gate.chi_homology", gate_started, "");
    verdict
}

/// The stable FNV-1a witness of the assembled boundary and its provenance.
pub(crate) fn assembly_witness(boundary: &LeafBoundary, provenance: &[FaceProvenance]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut byte = |value: u8| {
        hash ^= value as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for vertex in boundary.vertices() {
        for coordinate in vertex {
            for part in coordinate.to_bits().to_le_bytes() {
                byte(part);
            }
        }
    }
    for face in boundary.faces() {
        for &index in face.loop_() {
            for part in (index as u64).to_le_bytes() {
                byte(part);
            }
        }
        for &carrier in face.carriers() {
            byte(carrier_tag(carrier));
        }
        if !face.holes().is_empty() {
            byte(0xfe);
            for (hole, hole_carriers) in face.holes().iter().zip(face.hole_carriers().iter()) {
                for part in (hole.len() as u64).to_le_bytes() {
                    byte(part);
                }
                for &index in hole {
                    for part in (index as u64).to_le_bytes() {
                        byte(part);
                    }
                }
                for &carrier in hole_carriers {
                    byte(carrier_tag(carrier));
                }
            }
        }
    }
    for row in provenance {
        for part in row.result_face().to_le_bytes() {
            byte(part);
        }
        for part in (row.source_leaf() as u64).to_le_bytes() {
            byte(part);
        }
        for part in row.source_face().to_le_bytes() {
            byte(part);
        }
    }
    hash
}

/// Exact bit equality of two authored coordinates (no tolerance interning).
fn same_point(left: [f64; 3], right: [f64; 3]) -> bool {
    left.iter()
        .zip(right.iter())
        .all(|(a, b)| a.to_bits() == b.to_bits())
}

/// The typed assembly refusal (R6, §6.3 kind 6).
/// The grid cell of the shared-vertex weld: twice its 1e-9 band, so rounding
/// in the cell division cannot put two points within the band two cells apart.
const SHARED_CELL: f64 = 2.0e-9;

/// The grid cell of the authored-to-shared weld: twice its 1e-6 mm band.
const AUTHORED_CELL: f64 = 2.0e-6;

fn assembly_error(detail: impl Into<String>) -> Cause {
    Cause::Local {
        backing: Backing::Disproven,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R6-assemble".to_string()),
            predicate: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }
}

// ---------------------------------------------------------------------------
// G-3 survey: the R3-R6 observables, read without changing any production value.
// ---------------------------------------------------------------------------

/// One fragment's R3-R5 survey row.
#[derive(Clone, Debug, PartialEq)]
pub struct SurveyFragment {
    /// The fragment index in R3 order.
    pub fragment: usize,
    /// The owning leaf.
    pub leaf: usize,
    /// The owning authored face.
    pub face: u32,
    /// The symbolic signature `m=<bits>/p=<bits>`.
    pub signature: String,
    /// The R3 grade label (`certified`, `snapped`, `float_decided`).
    pub grade: String,
    /// The faceted sub-loop area.
    pub area: f64,
    /// Whether the chosen seed lies inside the fragment's own sub-loop (I2).
    pub seed_inside_ok: bool,
    /// The chosen seed, for diagnostics.
    pub seed: Option<[f64; 3]>,
    /// The `σ⁻` side bits.
    pub side_minus: Vec<bool>,
    /// The `σ⁺` side bits.
    pub side_plus: Vec<bool>,
    /// Whether R5 kept the fragment.
    pub kept: bool,
    /// Whether R5 oriented the kept fragment reversed.
    pub flipped: bool,
}

/// One R4 adjacency row.
#[derive(Clone, Debug, PartialEq)]
pub struct SurveyAdjacency {
    /// The first fragment.
    pub left: usize,
    /// The second fragment.
    pub right: usize,
    /// `edge` for an authored boundary 1-cell, `arc` for an intersection arc.
    pub source: &'static str,
    /// Whether both sides agree across the shared 1-cell.
    pub same_side_ok: bool,
    /// For an arc, whether exactly the other operand's bit flips.
    pub arc_flip_ok: Option<bool>,
}

/// One cross-operand arc-weld row (one shared trace 1-cell).
#[derive(Clone, Debug, PartialEq)]
pub struct SurveyArcWeld {
    /// A stable row index.
    pub arc: usize,
    /// How many vertex identities the shared 1-cell has (always two).
    pub ids: usize,
    /// How many leaves use the shared 1-cell.
    pub leaves: usize,
    /// Whether every use carries bit-identical coordinates.
    pub welded_ok: bool,
}

/// The assembled result's homology/volume survey.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SurveyResult {
    /// Faces in the assembled boundary.
    pub faces: usize,
    /// Distinct undirected 1-cells.
    pub edges: usize,
    /// Vertices in the assembled boundary.
    pub vertices: usize,
    /// The Euler characteristic `V - E + F`.
    pub euler: i64,
    /// Whether every 1-cell is used exactly twice, once per direction.
    pub closed_ok: bool,
    /// Whether the closed boundary is manifold (same incidence as `closed_ok`).
    pub manifold_ok: bool,
    /// The faceted signed volume of the result.
    pub volume: f64,
    /// Connected components of the boundary surface.
    pub components: usize,
}

/// The whole R3-R6 survey attached to a composed `Realized`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RealizeSurvey {
    /// One row per fragment.
    pub fragments: Vec<SurveyFragment>,
    /// One row per shared 1-cell pair.
    pub adjacency: Vec<SurveyAdjacency>,
    /// One row per shared cross-operand trace 1-cell.
    pub arcs: Vec<SurveyArcWeld>,
    /// The assembled result's survey.
    pub result: SurveyResult,
    /// The faceted volume of the first leaf (the skin on the recorded row).
    pub skin_volume: f64,
    /// The faceted volume of the second leaf (the cavity on the recorded row).
    pub cavity_volume: f64,
    /// Certified fragment count.
    pub certified: usize,
    /// Snapped fragment count.
    pub snapped: usize,
    /// Float-decided fragment count.
    pub float_decided: usize,
    /// Kept fragment count.
    pub kept: usize,
    /// The surface-aware volume of the result (`LOOK_SURFACE_VOLUME=1`).
    pub surface: Option<super::surface_measure::SurfaceVolume>,
    /// Dropped fragment count.
    pub dropped: usize,
    /// Kept-and-flipped fragment count.
    pub flipped: usize,
}

/// Builds the R3-R6 survey for one assembled row. Read-only: it consumes the
/// same production values R4/R5/R6 consumed and changes none of them.
pub fn realize_survey(
    fragments: &Fragments,
    leaves: &[LeafSolid],
    _signatures: &Signatures,
    selected: &Selected,
    realized: &Realized,
) -> RealizeSurvey {
    let assembled = realized.assembled();
    let census = classify_census(fragments, leaves);
    let kept_map: BTreeMap<usize, bool> = selected.kept().collect();
    let mut survey = RealizeSurvey::default();
    let bits = leaves.len();

    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let row = census.fragments.get(index);
        let Some(geometry) = fragment.geometry() else {
            survey.fragments.push(SurveyFragment {
                fragment: index,
                leaf: 0,
                face: 0,
                signature: "no_geometry".to_string(),
                grade: grade_label(fragment.grade()).to_string(),
                area: 0.0,
                seed_inside_ok: false,
                seed: None,
                side_minus: Vec::new(),
                side_plus: Vec::new(),
                kept: kept_map.contains_key(&index),
                flipped: kept_map.get(&index).copied().unwrap_or(false),
            });
            continue;
        };
        let signature = match row.and_then(|row| row.minus.as_ref().zip(row.plus.as_ref())) {
            Some((minus, plus)) => {
                format!("m={}/p={}", bit_string(minus, bits), bit_string(plus, bits))
            }
            None => "uncertified".to_string(),
        };
        let side_minus = row
            .and_then(|row| row.minus.as_ref())
            .map(|value| (0..bits).map(|bit| value.bit(bit)).collect())
            .unwrap_or_default();
        let side_plus = row
            .and_then(|row| row.plus.as_ref())
            .map(|value| (0..bits).map(|bit| value.bit(bit)).collect())
            .unwrap_or_default();
        match fragment.grade() {
            P2Grade::Certified => survey.certified += 1,
            P2Grade::Snapped { .. } => survey.snapped += 1,
            P2Grade::FloatDecided => survey.float_decided += 1,
        }
        let seeded = kept_map.get(&index).is_some();
        if seeded {
            survey.kept += 1;
            if kept_map.get(&index).copied().unwrap_or(false) {
                survey.flipped += 1;
            }
        } else {
            survey.dropped += 1;
        }
        survey.fragments.push(SurveyFragment {
            fragment: index,
            leaf: geometry.provenance().leaf(),
            face: geometry.provenance().face(),
            signature,
            grade: grade_label(fragment.grade()).to_string(),
            area: fragment_area(geometry.vertices(), geometry.loops()),
            seed_inside_ok: row.is_some_and(|row| row.inside_own_loop),
            seed: row.and_then(|row| row.seed),
            side_minus,
            side_plus,
            kept: kept_map.contains_key(&index),
            flipped: kept_map.get(&index).copied().unwrap_or(false),
        });
    }

    for pair in &census.pairs {
        let source = match pair.source {
            CellSegmentSource::Trace => "arc",
            CellSegmentSource::FaceBoundary => "edge",
            CellSegmentSource::Cut => "cut",
        };
        survey.adjacency.push(SurveyAdjacency {
            left: pair.left,
            right: pair.right,
            source,
            same_side_ok: !pair.minus_disagrees && !pair.plus_disagrees,
            arc_flip_ok: pair.arc_flip_ok,
        });
    }

    // Cross-operand weld census over the shared trace 1-cells.
    let mut id_coords: BTreeMap<u64, BTreeSet<[u64; 3]>> = BTreeMap::new();
    let mut cell_uses: BTreeMap<(u64, u64), BTreeSet<usize>> = BTreeMap::new();
    for fragment in fragments.fragments() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let leaf = geometry.provenance().leaf();
        let ids = geometry.ids();
        let vertices = geometry.vertices();
        for ((from, to), source) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter().copied())
        {
            if source != CellSegmentSource::Trace {
                continue;
            }
            let key = if from <= to { (from, to) } else { (to, from) };
            cell_uses.entry(key).or_default().insert(leaf);
            for identity in [from, to] {
                if is_shared_identity(identity) {
                    if let Some(index) = ids.iter().position(|value| *value == identity) {
                        if let Some(vertex) = vertices.get(index) {
                            id_coords.entry(identity).or_default().insert([
                                vertex[0].to_bits(),
                                vertex[1].to_bits(),
                                vertex[2].to_bits(),
                            ]);
                        }
                    }
                }
            }
        }
    }
    let mut arc_index = 0usize;
    for (key, leaves_using) in cell_uses {
        if !is_shared_identity(key.0) || !is_shared_identity(key.1) {
            continue;
        }
        let welded_ok = id_coords.get(&key.0).is_some_and(|set| set.len() == 1)
            && id_coords.get(&key.1).is_some_and(|set| set.len() == 1);
        survey.arcs.push(SurveyArcWeld {
            arc: arc_index,
            ids: 2,
            leaves: leaves_using.len(),
            welded_ok: welded_ok && leaves_using.len() > 1,
        });
        arc_index += 1;
    }

    if let Some(boundary) = assembled {
        survey.result = result_survey(boundary);
        if crate::boolean::diag::on("LOOK_SURFACE_VOLUME") {
            survey.surface = Some(super::surface_measure::surface_volume(
                leaves,
                boundary,
                realized.provenance(),
            ));
        }
    }
    survey.skin_volume = leaves.first().map(leaf_volume).unwrap_or(0.0);
    survey.cavity_volume = leaves.get(1).map(leaf_volume).unwrap_or(0.0);
    survey
}

fn grade_label(grade: &P2Grade) -> &'static str {
    match grade {
        P2Grade::Certified => "certified",
        P2Grade::Snapped { .. } => "snapped",
        P2Grade::FloatDecided => "float_decided",
    }
}

fn bit_string(signature: &super::boolfn::Signature, width: usize) -> String {
    (0..width)
        .map(|bit| if signature.bit(bit) { '1' } else { '0' })
        .collect()
}

/// The faceted area of a fragment's loops (holes subtract).
fn fragment_area(vertices: &[[f64; 3]], loops: &[Vec<usize>]) -> f64 {
    let mut total = 0.0;
    for (index, loop_) in loops.iter().enumerate() {
        let points: Vec<[f64; 3]> = loop_
            .iter()
            .filter_map(|slot| vertices.get(*slot).copied())
            .collect();
        let area = newell_magnitude(&points) * 0.5;
        if index == 0 {
            total += area;
        } else {
            total -= area;
        }
    }
    total.max(0.0)
}

/// The faceted signed volume inside one closed authored leaf.
fn leaf_volume(leaf: &LeafSolid) -> f64 {
    let boundary = leaf.boundary();
    let vertices = boundary.vertices();
    let mut volume = 0.0;
    for face in boundary.faces() {
        for [ia, ib, ic] in triangulate_leaf_face(vertices, face) {
            let (Some(&a), Some(&b), Some(&c)) =
                (vertices.get(ia), vertices.get(ib), vertices.get(ic))
            else {
                continue;
            };
            volume += dot(a, cross(b, c)) / 6.0;
        }
    }
    volume
}

fn result_survey(boundary: &LeafBoundary) -> SurveyResult {
    let vertices = boundary.vertices().len();
    let faces = boundary.faces().len();
    let mut edge_uses: BTreeMap<(usize, usize), (usize, usize, usize, BTreeSet<usize>)> =
        BTreeMap::new();
    let mut face_edges: Vec<Vec<(usize, usize)>> = Vec::with_capacity(faces);
    let mut volume = 0.0;
    let mut total_holes = 0usize;
    let verts = boundary.vertices();
    for (face_index, face) in boundary.faces().iter().enumerate() {
        total_holes += face.holes().len();
        let mut keys = Vec::new();
        for loop_ in face.all_loops() {
            let count = loop_.len();
            for step in 0..count {
                let (Some(&from), Some(&to)) = (loop_.get(step), loop_.get((step + 1) % count))
                else {
                    continue;
                };
                let key = if from <= to { (from, to) } else { (to, from) };
                let entry = edge_uses.entry(key).or_insert((0, 0, 0, BTreeSet::new()));
                entry.0 += 1;
                if from < to {
                    entry.1 += 1;
                } else if from > to {
                    entry.2 += 1;
                }
                entry.3.insert(face_index);
                keys.push(key);
            }
        }
        for [ia, ib, ic] in triangulate_leaf_face(verts, face) {
            let (Some(&a), Some(&b), Some(&c)) = (verts.get(ia), verts.get(ib), verts.get(ic))
            else {
                continue;
            };
            volume += dot(a, cross(b, c)) / 6.0;
        }
        face_edges.push(keys);
    }
    let edges = edge_uses.len();
    let closed_ok = edge_uses
        .values()
        .all(|(uses, forward, backward, _)| *uses == 2 && *forward == 1 && *backward == 1);

    // Components: union the two faces incident to each 1-cell.
    let mut parent: Vec<usize> = (0..faces).collect();
    fn find(parent: &mut [usize], mut index: usize) -> usize {
        while parent.get(index).copied().unwrap_or(index) != index {
            index = parent.get(index).copied().unwrap_or(index);
        }
        index
    }
    for (_, (_, _, _, incident)) in &edge_uses {
        let mut iter = incident.iter().copied();
        let Some(first) = iter.next() else {
            continue;
        };
        for next in iter {
            let a = find(&mut parent, first);
            let b = find(&mut parent, next);
            if a != b {
                if let Some(slot) = parent.get_mut(b) {
                    *slot = a;
                }
            }
        }
    }
    let components = (0..faces)
        .map(|index| find(&mut parent, index))
        .collect::<BTreeSet<_>>()
        .len();
    let euler = vertices as i64 - edges as i64 + faces as i64 - total_holes as i64;
    SurveyResult {
        faces,
        edges,
        vertices,
        euler,
        closed_ok,
        manifold_ok: closed_ok,
        volume,
        components,
    }
}

/// Triangulates a [`LeafFace`] returning triangles as global vertex indices into
/// `vertices`. When the face carries explicit 2D carrier UV coordinates
/// (`outer_uv` + `hole_uvs`, e.g., from a merged curved multi-span carrier strip),
/// triangulates directly in flat 2D carrier UV space via `spade` CDT so arbitrarily
/// curved strips never fold under 3D planar projection; otherwise delegates to
/// [`triangulate_face`].
pub fn triangulate_leaf_face(vertices: &[[f64; 3]], face: &LeafFace) -> Vec<[usize; 3]> {
    let outer = face.outer_loop();
    let holes = face.holes();
    // A net with a collapsed side triangulates its domain polygon; the two
    // parameters of the pole name one vertex, so the triangles between them
    // collapse and are dropped.
    if let Some(net) = face
        .net()
        .filter(|net| net.pole().is_some() && holes.is_empty())
    {
        let domain = net.trim_uv();
        let positions = net.trim_uv_positions();
        if let Ok(res) =
            truck_certified::formal::planar_holes::triangulate_polygon_with_holes_2d(&domain, &[])
        {
            let mut out = Vec::with_capacity(res.triangles.len());
            for [a, b, c] in res.triangles {
                let (Some(&pa), Some(&pb), Some(&pc)) =
                    (positions.get(a), positions.get(b), positions.get(c))
                else {
                    continue;
                };
                if pa == pb || pb == pc || pa == pc {
                    continue;
                }
                if let (Some(&ga), Some(&gb), Some(&gc)) =
                    (outer.get(pa), outer.get(pb), outer.get(pc))
                {
                    out.push([ga, gb, gc]);
                }
            }
            if !out.is_empty() {
                return out;
            }
        }
    }
    let outer_uv: &[[f64; 2]] = if !face.outer_uv().is_empty() {
        face.outer_uv()
    } else if holes.is_empty() {
        face.net().map_or(&[], |net| net.loop_uv())
    } else {
        &[]
    };
    let hole_uvs = face.hole_uvs();
    if !outer_uv.is_empty()
        && outer_uv.len() == outer.len()
        && hole_uvs.len() == holes.len()
        && hole_uvs
            .iter()
            .zip(holes.iter())
            .all(|(huv, h)| huv.len() == h.len())
    {
        let mut flat_indices: Vec<usize> =
            Vec::with_capacity(outer.len() + holes.iter().map(Vec::len).sum::<usize>());
        flat_indices.extend_from_slice(outer);
        for hole in holes {
            flat_indices.extend_from_slice(hole);
        }
        let hole_slices: Vec<&[[f64; 2]]> = hole_uvs.iter().map(Vec::as_slice).collect();
        if let Ok(res) = truck_certified::formal::planar_holes::triangulate_polygon_with_holes_2d(
            outer_uv,
            &hole_slices,
        ) {
            let mut out = Vec::with_capacity(res.triangles.len());
            let mut ok = true;
            for [a, b, c] in res.triangles {
                if let (Some(&ga), Some(&gb), Some(&gc)) = (
                    flat_indices.get(a),
                    flat_indices.get(b),
                    flat_indices.get(c),
                ) {
                    out.push([ga, gb, gc]);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && !out.is_empty() {
                return out;
            }
        }
    }
    triangulate_face(vertices, outer, holes)
}

/// Triangulates a (possibly multiply-connected) 3D face returning triangles as
/// global vertex indices into `vertices`, preserving `outer`'s orientation.
///
/// - When `holes` is empty, delegates to [`triangulate_loop`] (zero overhead,
///   bit-identical to single-loop ear-clipping).
/// - When `holes` is non-empty, projects onto an orthonormal plane frame from
///   `outer`'s Newell normal and invokes the certified `spade` CDT + `chi = 1 - h`
///   verifier [`truck_certified::formal::planar_holes::triangulate_polygon_with_holes_2d`].
pub fn triangulate_face(
    vertices: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
) -> Vec<[usize; 3]> {
    if outer.len() < 3 {
        return Vec::new();
    }
    if holes.is_empty() {
        let mut pts = Vec::with_capacity(outer.len());
        for &vi in outer {
            let Some(&p) = vertices.get(vi) else {
                return Vec::new();
            };
            pts.push(p);
        }
        return triangulate_loop(&pts)
            .into_iter()
            .map(|[a, b, c]| [outer[a], outer[b], outer[c]])
            .collect();
    }
    let mut outer_pts = Vec::with_capacity(outer.len());
    for &vi in outer {
        let Some(&p) = vertices.get(vi) else {
            return Vec::new();
        };
        outer_pts.push(p);
    }
    let n_vec = newell(&outer_pts);
    let n_len = dot(n_vec, n_vec).sqrt();
    if !(n_len > 0.0 && n_len.is_finite()) {
        return Vec::new();
    }
    let normal = [n_vec[0] / n_len, n_vec[1] / n_len, n_vec[2] / n_len];
    let origin = outer_pts[0];
    let ref_axis = if normal[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let raw_e1 = cross(normal, ref_axis);
    let e1_len = dot(raw_e1, raw_e1).sqrt();
    if !(e1_len > 0.0 && e1_len.is_finite()) {
        return Vec::new();
    }
    let e1 = [raw_e1[0] / e1_len, raw_e1[1] / e1_len, raw_e1[2] / e1_len];
    let e2 = cross(normal, e1);

    let project_orthonormal = |p: [f64; 3]| -> [f64; 2] {
        let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
        [dot(d, e1), dot(d, e2)]
    };

    let try_cdt = |proj: &dyn Fn([f64; 3]) -> [f64; 2]| -> Option<Vec<[usize; 3]>> {
        let mut flat_indices: Vec<usize> =
            Vec::with_capacity(outer.len() + holes.iter().map(Vec::len).sum::<usize>());
        let mut outer_2d: Vec<[f64; 2]> = Vec::with_capacity(outer.len());
        for &vi in outer {
            let p = *vertices.get(vi)?;
            flat_indices.push(vi);
            outer_2d.push(proj(p));
        }
        let mut holes_2d: Vec<Vec<[f64; 2]>> = Vec::with_capacity(holes.len());
        for hole in holes {
            let mut h2 = Vec::with_capacity(hole.len());
            for &vi in hole {
                let p = *vertices.get(vi)?;
                flat_indices.push(vi);
                h2.push(proj(p));
            }
            holes_2d.push(h2);
        }
        let hole_slices: Vec<&[[f64; 2]]> = holes_2d.iter().map(Vec::as_slice).collect();
        let res = truck_certified::formal::planar_holes::triangulate_polygon_with_holes_2d(
            &outer_2d,
            &hole_slices,
        )
        .ok()?;
        let mut out = Vec::with_capacity(res.triangles.len());
        for [a, b, c] in res.triangles {
            let (&ga, &gb, &gc) = (
                flat_indices.get(a)?,
                flat_indices.get(b)?,
                flat_indices.get(c)?,
            );
            out.push([ga, gb, gc]);
        }
        Some(out)
    };

    if let Some(tris) = try_cdt(&project_orthonormal) {
        return tris;
    }

    // Fallback: dominant-axis projection (same projection as triangulate_loop).
    let components = [normal[0].abs(), normal[1].abs(), normal[2].abs()];
    let drop_axis = (0..3)
        .max_by(|left, right| components[*left].total_cmp(&components[*right]))
        .unwrap_or(2);
    let project_axis = |p: [f64; 3]| -> [f64; 2] {
        match drop_axis {
            0 => [p[1], p[2]],
            1 => [p[0], p[2]],
            _ => [p[0], p[1]],
        }
    };
    try_cdt(&project_axis).unwrap_or_default()
}

/// Ear-clips a closed 3D loop in its best-fit plane.
///
/// The loop is projected onto the plane whose axis has the largest Newell
/// normal component; reflex vertices are clipped until only one triangle
/// remains. The returned triangles keep the input loop's winding, so the signed
/// volume built from them is the loop's authored orientation. A loop that
/// cannot be triangulated returns the triangles clipped so far (callers report
/// the shortfall rather than substituting a fan).
pub fn triangulate_loop(points: &[[f64; 3]]) -> Vec<[usize; 3]> {
    let count = points.len();
    if count < 3 {
        return Vec::new();
    }
    let normal = newell(points);
    let components = [normal[0].abs(), normal[1].abs(), normal[2].abs()];
    let drop_axis = (0..3)
        .max_by(|left, right| components[*left].total_cmp(&components[*right]))
        .unwrap_or(2);
    let project = |point: [f64; 3]| -> [f64; 2] {
        match drop_axis {
            0 => [point[1], point[2]],
            1 => [point[0], point[2]],
            _ => [point[0], point[1]],
        }
    };
    let mut indices: Vec<usize> = (0..count).collect();
    let reversed = signed_area(points, &indices, project) < 0.0;
    if reversed {
        indices.reverse();
    }
    let mut triangles = Vec::new();
    let mut guard = 0usize;
    while indices.len() > 3 && guard < count * count + count {
        guard += 1;
        let length = indices.len();
        let mut clipped = false;
        for position in 0..length {
            let i0 = indices[(position + length - 1) % length];
            let i1 = indices[position];
            let i2 = indices[(position + 1) % length];
            let (Some(&p0), Some(&p1), Some(&p2)) =
                (points.get(i0), points.get(i1), points.get(i2))
            else {
                continue;
            };
            let a = project(p0);
            let b = project(p1);
            let c = project(p2);
            if cross2(a, b, c) < 0.0 {
                continue;
            }
            let mut contains = false;
            for &other in &indices {
                if other == i0 || other == i1 || other == i2 {
                    continue;
                }
                let Some(point) = points.get(other).map(|value| project(*value)) else {
                    continue;
                };
                if point_in_triangle(point, a, b, c) {
                    contains = true;
                    break;
                }
            }
            if contains {
                continue;
            }
            triangles.push(if reversed { [i0, i2, i1] } else { [i0, i1, i2] });
            indices.remove(position);
            clipped = true;
            break;
        }
        if !clipped {
            break;
        }
    }
    if indices.len() == 3 {
        let (Some(&i0), Some(&i1), Some(&i2)) = (indices.first(), indices.get(1), indices.get(2))
        else {
            return triangles;
        };
        triangles.push(if reversed { [i0, i2, i1] } else { [i0, i1, i2] });
    }
    triangles
}

fn signed_area(
    points: &[[f64; 3]],
    indices: &[usize],
    project: impl Fn([f64; 3]) -> [f64; 2],
) -> f64 {
    let mut area = 0.0;
    for position in 0..indices.len() {
        let current = indices[position];
        let next = indices[(position + 1) % indices.len()];
        let (Some(&a), Some(&b)) = (points.get(current), points.get(next)) else {
            continue;
        };
        let a = project(a);
        let b = project(b);
        area += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * area
}

fn cross2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn point_in_triangle(point: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    let d1 = cross2(a, b, point);
    let d2 = cross2(b, c, point);
    let d3 = cross2(c, a, point);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}

fn newell(points: &[[f64; 3]]) -> [f64; 3] {
    let mut normal = [0.0f64; 3];
    let count = points.len();
    for index in 0..count {
        let (Some(a), Some(b)) = (points.get(index), points.get((index + 1) % count)) else {
            continue;
        };
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    normal
}

fn newell_magnitude(points: &[[f64; 3]]) -> f64 {
    let normal = newell(points);
    (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt()
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[cfg(test)]
mod tests {
    use truck_epistemics::realize::CauseInfo;

    use super::super::boolfn::Signature;
    use super::super::nary::{FaceRef, FragmentGeometry};
    use super::super::select::{Fragment, Fragments};
    use super::super::FragmentDecision;
    use super::nary_assemble;

    fn selected(decisions: &[FragmentDecision]) -> super::super::nary::Selected {
        super::super::nary::Selected::new(decisions.to_vec())
    }

    fn certified_fragment(
        leaf: usize,
        face: u32,
        coords: &[[f64; 3]],
        loop_: &[usize],
        ids: &[u64],
    ) -> Fragment {
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(leaf, face),
            0,
            coords.to_vec(),
            vec![loop_.to_vec()],
            ids.to_vec(),
        )
        .expect("an audited cell geometry");
        Fragment::certified(Signature::from_bits(&[true]), geometry)
    }

    fn two_boxes(offset: [f64; 3], shared: &[(usize, usize)]) -> Fragments {
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let loops = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let mut fragments = Vec::new();
        for leaf in 0..2 {
            let coords: Vec<_> = corners
                .iter()
                .map(|p| std::array::from_fn(|axis| p[axis] + leaf as f64 * offset[axis]))
                .collect();
            let mut ids: Vec<u64> = (0..8)
                .map(|v| super::SHARED_ID_BASE + (leaf * 8 + v) as u64)
                .collect();
            if leaf == 1 {
                for &(a, b) in shared {
                    ids[b] = super::SHARED_ID_BASE + a as u64;
                }
            }
            for (face, loop_) in loops.iter().enumerate() {
                fragments.push(certified_fragment(leaf, face as u32, &coords, loop_, &ids));
            }
        }
        Fragments::new(fragments)
    }

    #[test]
    fn closed_boxes_may_share_a_vertex_without_sharing_a_shell() {
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        for (offset, shared) in [([1.0; 3], vec![(6, 0)]), ([2.0; 3], vec![])] {
            let fragments = two_boxes(offset, &shared);
            let result = nary_assemble(&fragments, &selected(&kept))
                .expect("each edge-connected shell is closed");
            assert_eq!(
                result.assembled().expect("assembled boxes").faces().len(),
                12
            );
        }
    }

    #[test]
    fn shell_decomposition_does_not_admit_open_or_overlapping_shells() {
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        let edge_touch = two_boxes([0.0; 3], &[(0, 0), (4, 4)]);
        assert!(
            nary_assemble(&edge_touch, &selected(&kept)).is_err(),
            "overlapping closed boxes cannot be separated to hide edge over-use"
        );
        let point_touch = two_boxes([1.0; 3], &[(6, 0)]);
        let mut open = kept;
        open[11] = FragmentDecision::Discard;
        assert!(
            nary_assemble(&point_touch, &selected(&open)).is_err(),
            "a closed neighbour cannot hide an open shell"
        );
    }

    #[test]
    fn closed_boxes_touching_along_an_edge_keep_separate_shell_incidences() {
        let fragments = two_boxes([1.0, 1.0, 0.0], &[(2, 0), (6, 4)]);
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        let result =
            nary_assemble(&fragments, &selected(&kept)).expect("line contact of closed shells");
        let boundary = result.assembled().expect("assembled boxes");
        assert_eq!(boundary.faces().len(), 12);
        assert_eq!(
            boundary.vertices().len(),
            16,
            "distinct incidences, unchanged coordinates"
        );
    }

    #[test]
    fn face_contact_with_both_internal_faces_kept_still_refuses() {
        let fragments = two_boxes([1.0, 0.0, 0.0], &[(1, 0), (2, 3), (5, 4), (6, 7)]);
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        assert!(
            nary_assemble(&fragments, &selected(&kept)).is_err(),
            "a face overlap is not a line contact; selection must remove the internal faces"
        );
    }

    #[test]
    fn a_kept_closed_tetra_assembles_with_its_provenance() {
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let faces = [
            (vec![0, 2, 1], 0u32),
            (vec![0, 1, 3], 1),
            (vec![1, 2, 3], 2),
            (vec![2, 0, 3], 3),
        ];
        let fragments = Fragments::new(
            faces
                .iter()
                .map(|(loop_, face)| certified_fragment(0, *face, &coords, loop_, &[0, 1, 2, 3]))
                .collect(),
        );
        let kept = [FragmentDecision::Keep { flip: false }; 4];
        let realized = nary_assemble(&fragments, &selected(&kept)).expect("a closed tetra");
        assert!(realized.assembled().is_some());
        assert_eq!(realized.provenance().len(), 4);
        assert!(realized
            .provenance()
            .iter()
            .all(|row| row.source_leaf() == 0));
    }

    #[test]
    fn dropping_a_face_refuses_as_non_manifold() {
        let coords = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let faces = [
            (vec![0, 2, 1], 0u32),
            (vec![0, 1, 3], 1),
            (vec![1, 2, 3], 2),
            (vec![2, 0, 3], 3),
        ];
        let fragments = Fragments::new(
            faces
                .iter()
                .map(|(loop_, face)| certified_fragment(0, *face, &coords, loop_, &[0, 1, 2, 3]))
                .collect(),
        );
        let kept = [
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Discard,
        ];
        let cause = nary_assemble(&fragments, &selected(&kept)).expect_err("an open shell");
        assert_eq!(
            cause.kind(),
            truck_epistemics::realize::RefusalKind::AssemblyNonManifold
        );
    }

    #[test]
    fn cube_with_square_through_hole_assembles_and_triangulates_with_cdt() {
        // Outer 10x10x10 cube [0,10]^3 minus inner 4x4x10 square tunnel [3,7]x[3,7]x[0,10].
        // Top (z=10) and bottom (z=0) each have 1 outer loop + 1 hole loop;
        // 4 outer side walls + 4 inner tunnel walls = 10 faces total, V=16, E=24, H=2, chi=0.
        let coords: Vec<[f64; 3]> = vec![
            // 0..4: outer bottom z=0
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            // 4..8: outer top z=10
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
            // 8..12: inner bottom z=0
            [3.0, 3.0, 0.0],
            [7.0, 3.0, 0.0],
            [7.0, 7.0, 0.0],
            [3.0, 7.0, 0.0],
            // 12..16: inner top z=10
            [3.0, 3.0, 10.0],
            [7.0, 3.0, 10.0],
            [7.0, 7.0, 10.0],
            [3.0, 7.0, 10.0],
        ];
        let ids: Vec<u64> = (0..16).map(|v| super::SHARED_ID_BASE + v as u64).collect();
        let make_frag = |face: u32, loops: Vec<Vec<usize>>| {
            let geom = FragmentGeometry::from_parts(
                FaceRef::new(0, face),
                0,
                coords.clone(),
                loops,
                ids.clone(),
            )
            .expect("valid fragment geometry");
            Fragment::certified(Signature::from_bits(&[true]), geom)
        };
        let frags = vec![
            // Bottom face (outward -z): outer CW in XY [0,3,2,1], hole CCW in XY [8,9,10,11]
            make_frag(0, vec![vec![0, 3, 2, 1], vec![8, 9, 10, 11]]),
            // Top face (outward +z): outer CCW in XY [4,5,6,7], hole CW in XY [12,15,14,13]
            make_frag(1, vec![vec![4, 5, 6, 7], vec![12, 15, 14, 13]]),
            // 4 outer side walls (outward normals)
            make_frag(2, vec![vec![0, 1, 5, 4]]),
            make_frag(3, vec![vec![1, 2, 6, 5]]),
            make_frag(4, vec![vec![2, 3, 7, 6]]),
            make_frag(5, vec![vec![3, 0, 4, 7]]),
            // 4 inner tunnel walls (normals pointing INTO the tunnel, opposite to outer walls)
            make_frag(6, vec![vec![8, 12, 13, 9]]),
            make_frag(7, vec![vec![9, 13, 14, 10]]),
            make_frag(8, vec![vec![10, 14, 15, 11]]),
            make_frag(9, vec![vec![11, 15, 12, 8]]),
        ];
        let fragments = Fragments::new(frags);
        let kept = [FragmentDecision::Keep { flip: false }; 10];
        let realized = nary_assemble(&fragments, &selected(&kept))
            .expect("genus-1 cube with through-hole assembles and passes mod2_homology");
        let boundary = realized.assembled().expect("assembled boundary");
        assert_eq!(
            boundary.faces().len(),
            10,
            "holes must NOT be flattened into separate faces"
        );
        assert_eq!(boundary.faces()[0].holes().len(), 1);
        assert_eq!(boundary.faces()[1].holes().len(), 1);

        // Verify spade CDT triangulation and exact volume: 10*10*10 - 4*4*10 = 840.
        let survey = super::result_survey(boundary);
        assert!(survey.closed_ok);
        assert_eq!(survey.faces, 10);
        assert_eq!(survey.vertices, 16);
        assert_eq!(survey.edges, 24);
        assert_eq!(survey.euler, 0, "genus-1 torus-like solid has chi = 0");
        assert!(
            (survey.volume - 840.0).abs() < 1e-9,
            "expected exact volume 840.0, got {}",
            survey.volume
        );
    }
}
