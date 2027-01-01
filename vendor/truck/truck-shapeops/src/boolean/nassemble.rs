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
use std::fmt::Write as _;

use truck_epistemics::realize::{Backing, Cause, Evidence, LocalCause, RefusalKind};
use truck_epistemics::P2Grade;
use truck_topology::{Edge, Face, Shell, Vertex, Wire};

use super::nary::FaceProvenance;
use super::nary::{
    assembled_carriers, carrier_tag, CellSegmentSource, Fragments, LeafBoundary, LeafFace,
    LeafFaceInput, LeafSolid, Realized, Selected,
};
use super::nclassify::classify_census;
use super::select::Signatures;

fn closed_pairs<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    slice
        .iter()
        .copied()
        .zip(slice.iter().copied().cycle().skip(1))
}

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
            for (a, b) in closed_pairs(loop_) {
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
            let tail = outer.get(1..).unwrap_or(&[]);
            for (&i0, &i1) in tail.iter().zip(tail.iter().skip(1)) {
                let (Some(&p), Some(&q)) = (vertices.get(i0), vertices.get(i1)) else {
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
                for (slot, ((&oc, &pc), &qc)) in centroid
                    .iter_mut()
                    .zip(o.iter().zip(p.iter()).zip(q.iter()))
                {
                    *slot += a * (oc + pc + qc) / 3.0;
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
        let _ = writeln!(
            text,
            "{{\"i\":{index},\"leaf\":{},\"face\":{},\"area\":{area:e},\"c\":[{:e},{:e},{:e}],\"ids\":[{}],\"keep\":{decision}{loops}}}",
            provenance.leaf(),
            provenance.face(),
            centroid[0],
            centroid[1],
            centroid[2],
            ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",")
        );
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
    for (index, signature) in signatures.iter().enumerate() {
        let _ = writeln!(
            text,
            "{{\"i\":{index},\"minus\":\"{}\",\"plus\":\"{}\"}}",
            bits(signature.minus()),
            bits(signature.plus())
        );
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
/// across smooth multi-span carrier strips using `leaves`.
pub fn nary_assemble_with_leaves(
    leaves: &[LeafSolid],
    fragments: &Fragments,
    selected: &Selected,
) -> Result<Realized, Cause> {
    super::incidence::with_leaves_extent(leaves, || {
        nary_assemble_inner(Some(leaves), fragments, selected)
    })
}

/// The largest offset of a detour vertex from the chord it splits, as a
/// fraction of the chord (H-3: the sag of an 11.25-degree arc station is
/// 4.9 % of its chord; a missing face would be a wide triangle).
const CURVED_TJ_SAG: f64 = 0.05;

type FaceLoopRings = (Vec<usize>, Vec<Vec<usize>>);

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
    let mut indices: std::collections::HashMap<(Option<usize>, u64), usize> =
        std::collections::HashMap::new();
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<FaceLoopRings> = Vec::new();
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
            let tip = (0..count)
                .find(|&i| mapped.get((i + count - 1) % count) == mapped.get((i + 1) % count));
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
                // Vertices pair by name: the identity table decided which
                // references are one point. A cross-operand vertex's name is
                // global; every authored (or face-local) vertex keeps the
                // owning leaf in its key.
                let key = vertex_key(leaf, identity);
                match indices.get(&key).copied() {
                    Some(global) => {
                        let Some(existing) = vertices.get(global) else {
                            return Err(assembly_error(format!(
                                "kept fragment {index} maps to an absent global vertex"
                            )));
                        };
                        if existing.map(f64::to_bits) != coordinate.map(f64::to_bits) {
                            return Err(assembly_error(format!(
                                "identity {:?} carries two different coordinates",
                                key
                            )));
                        }
                    }
                    None => {
                        indices.insert(key, vertices.len());
                        vertices.push(coordinate);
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
            let local_to_global: Vec<Option<usize>> = ids
                .iter()
                .map(|&identity| indices.get(&vertex_key(leaf, identity)).copied())
                .collect();
            let mut seg_idx = 0usize;
            let sources = geometry.edge_sources();
            for lp in geometry.loops() {
                for (la, lb) in closed_pairs(lp) {
                    let src = sources.get(seg_idx);
                    if src == Some(&CellSegmentSource::Trace)
                        || src == Some(&CellSegmentSource::Cut)
                    {
                        if let (Some(ga), Some(gb)) = (
                            local_to_global.get(la).copied().flatten(),
                            local_to_global.get(lb).copied().flatten(),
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
        // No kept face is the empty set (A - A, a disjoint intersection). That
        // is a valid result with no representation here, not a disproven
        // boundary.
        return Err(Cause::Local(Box::new(LocalCause {
            backing: Backing::NotBuilt,
            kind: RefusalKind::NotBuilt {
                link: "R6-assemble".to_string(),
            },
            leaves: Vec::new(),
            evidence: Evidence {
                residual: Some("R6-assemble".to_string()),
                predicate: Some("the kept set is empty: the result is the empty set".to_string()),
                ..Evidence::default()
            },
            partial: None,
        })));
    }

    super::witness::stage_time("R6.weld", weld_started, &format!("faces={}", faces.len()));
    let parts_started = std::time::Instant::now();
    if super::dlog::on() {
        // The decision log's form of the assembly check: every edge of the
        // kept faces not used exactly once each way, before any repair.
        let mut uses: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        for (outer, holes) in &faces {
            for loop_ in std::iter::once(outer).chain(holes.iter()) {
                for (a, b) in closed_pairs(loop_) {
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
                for (a, b) in closed_pairs(loop_) {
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
            for (step, (a, b)) in closed_pairs(outer).enumerate() {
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
    let make_face_inputs = |list: &[FaceLoopRings]| -> Vec<LeafFaceInput> {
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
    let mut construction_grade = super::nary::ConstructionGrade::CERTIFIED;
    for (frag_idx, _) in selected.kept() {
        if let Some(frag) = fragments.get(frag_idx) {
            construction_grade.join(frag.grade(), 0.0);
        }
    }
    let mut repair_max_eta = 0.0_f64;
    let boundary = match LeafBoundary::from_face_inputs(vertices.clone(), make_face_inputs(&faces))
        .or_else(|| {
            let rings: Vec<Vec<&[usize]>> = faces
                .iter()
                .map(|(outer, holes)| {
                    std::iter::once(outer.as_slice())
                        .chain(holes.iter().map(Vec::as_slice))
                        .collect()
                })
                .collect();
            let (points, separated) = super::shell_contact::separate_faces(&vertices, &rings)?;
            type SeparatedLoop = (Vec<usize>, Vec<Vec<usize>>);
            let separated: Vec<SeparatedLoop> = separated
                .into_iter()
                .map(|mut face_rings| {
                    let outer = face_rings.remove(0);
                    (outer, face_rings)
                })
                .collect();
            LeafBoundary::from_face_inputs(points, make_face_inputs(&separated))
        }) {
        Some(boundary) => boundary,
        None => {
            // Repair, only when assembly would otherwise refuse: an authored
            // vertex of one leaf that ends an unpaired edge and lies within
            // tau_in of a shared vertex that also ends an unpaired edge is
            // that vertex (a leaf corner a hair off the other leaf's
            // crossing, below the construction tolerance). It is merged, the
            // collapsed edges and faces drop out, and assembly is retried.
            let tau_in = super::incidence::default_scaled_tau_in();
            let mut uses: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
            for (outer, holes) in &faces {
                for loop_ in std::iter::once(outer).chain(holes.iter()) {
                    for (a, b) in closed_pairs(loop_) {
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
                    repair_max_eta = repair_max_eta.max(gap);
                    remap.insert(vertex, target);
                }
            }
            // Repair, likewise: one copy of a cut carries a point v the other
            // copy passes straight by (a vertex of one leaf that lies on the
            // other leaf's arc between two of its samples). The edge a-b used
            // once, beside the path a-v-b used once, with v within tau_in of
            // the segment a-b and strictly between its ends, is that path:
            // v is inserted into the loop that runs a-b.
            let once = |a: usize, b: usize| {
                uses.get(&(a.min(b), a.max(b)))
                    .is_some_and(|&(count, _)| count == 1)
            };
            let mut ends_of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for (&(a, b), &(count, _)) in &uses {
                if count == 1 {
                    ends_of.entry(a).or_default().push(b);
                    ends_of.entry(b).or_default().push(a);
                }
            }
            let mut splits: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
            for (&(a, b), &(count, _)) in &uses {
                if count != 1 {
                    continue;
                }
                let (Some(&pa), Some(&pb)) = (vertices.get(a), vertices.get(b)) else {
                    continue;
                };
                let d = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
                let length2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
                if length2.is_nan() || length2 <= 0.0 {
                    continue;
                }
                let length = length2.sqrt();
                // v is not a or b: those are one point, for the merge above.
                let margin = (super::incidence::exact_at(&[pa, pb]) / length).min(1.0e-3); // H-3: dimensionless parameter margin cap
                                                                                           // On a curved edge the two copies are chords of one arc with
                                                                                           // different stations: a copy's vertices lie on the arc, off
                                                                                           // the other copy's chord a-b by its sag (a ring's rim beside
                                                                                           // the finer stations of a sector standing on it). The detour
                                                                                           // a-v1-..-vk-b, each edge used once, beside a-b used once,
                                                                                           // is that chord's other copy when every v lies within the
                                                                                           // sag band and the path advances along a-b.
                let place = |v: usize| -> Option<(f64, f64)> {
                    let pv = vertices.get(v)?;
                    let r = [pv[0] - pa[0], pv[1] - pa[1], pv[2] - pa[2]];
                    let t = (r[0] * d[0] + r[1] * d[1] + r[2] * d[2]) / length2;
                    let off = [r[0] - t * d[0], r[1] - t * d[1], r[2] - t * d[2]];
                    let gap = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
                    let curved_cap = (CURVED_TJ_SAG * length).min(10.0 * tau_in);
                    let near = gap <= tau_in || gap <= curved_cap;
                    (t > margin && t < 1.0 - margin && near).then_some((t, gap))
                };
                // Depth-first along once-used edges, t strictly increasing.
                let mut found: Option<(Vec<usize>, f64)> = None;
                let mut nodes: Vec<(usize, Option<usize>)> = vec![(a, None)];
                let mut stack: Vec<(usize, usize, f64, f64, usize)> = vec![(0, a, 0.0, 0.0, 0)];
                let mut visits = 0usize;
                while let Some((node_idx, cur, t_cur, worst, depth)) = stack.pop() {
                    visits += 1;
                    if visits > 4096 {
                        break;
                    }
                    for &next in ends_of.get(&cur).into_iter().flatten() {
                        if next == b && cur != a && once(cur, b) {
                            let mut path = Vec::with_capacity(depth);
                            let mut cursor = Some(node_idx);
                            while let Some(idx) = cursor {
                                if let Some(&(v, parent)) = nodes.get(idx) {
                                    if parent.is_some() {
                                        path.push(v);
                                    }
                                    cursor = parent;
                                } else {
                                    break;
                                }
                            }
                            path.reverse();
                            found = Some((path, worst));
                            break;
                        }
                        if next == a || next == b || depth >= 256 {
                            continue;
                        }
                        let mut seen = false;
                        let mut cursor = Some(node_idx);
                        while let Some(idx) = cursor {
                            if let Some(&(v, parent)) = nodes.get(idx) {
                                if parent.is_some() && v == next {
                                    seen = true;
                                    break;
                                }
                                cursor = parent;
                            } else {
                                break;
                            }
                        }
                        if seen {
                            continue;
                        }
                        if let Some((t, gap)) = place(next) {
                            if t > t_cur {
                                let next_idx = nodes.len();
                                nodes.push((next, Some(node_idx)));
                                stack.push((next_idx, next, t, worst.max(gap), depth + 1));
                            }
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if let Some((chain, gap)) = found {
                    let point = chain
                        .first()
                        .and_then(|v| vertices.get(*v))
                        .copied()
                        .unwrap_or(pa);
                    super::dlog::record("R6", "t_junction_split")
                        .outcome(if gap <= tau_in {
                            "split"
                        } else {
                            "split_curved"
                        })
                        .gap(gap, "tau_in", tau_in)
                        .point(point)
                        .text(|| format!("assembly edge {a}-{b} split at {chain:?}"))
                        .emit();
                    repair_max_eta = repair_max_eta.max(gap);
                    splits.insert((a, b), chain);
                }
            }
            if remap.is_empty() && splits.is_empty() {
                return Err(assembly_error(
                    "the kept fragments do not form a closed, consistently oriented boundary",
                ));
            }
            super::witness::event_by("r6", "subtolerance_vertex_merged", remap.len() as u64); // @witness(r6.subtolerance_vertex_merged)
            super::witness::event_by("r6", "t_junction_split", splits.len() as u64); // @witness(r6.t_junction_split)
            construction_grade.join(
                &P2Grade::Snapped {
                    eta: repair_max_eta,
                },
                repair_max_eta,
            );
            let clean_remapped = |lp: &[usize]| -> Vec<usize> {
                let mut split_loop: Vec<usize> = Vec::with_capacity(lp.len() + 2);
                for (a, b) in closed_pairs(lp) {
                    split_loop.push(a);
                    if let Some(chain) = splits.get(&(a.min(b), a.max(b))) {
                        // The chain runs from the lower to the higher end.
                        if a < b {
                            split_loop.extend(chain.iter().copied());
                        } else {
                            split_loop.extend(chain.iter().rev().copied());
                        }
                    }
                }
                let mut cleaned: Vec<usize> = Vec::with_capacity(split_loop.len());
                for v in split_loop.iter().map(|v| *remap.get(v).unwrap_or(v)) {
                    // @allow(R2-semantic-default): an unmapped vertex keeps its own index
                    if cleaned.last() != Some(&v) {
                        cleaned.push(v);
                    }
                }
                while cleaned.len() > 1 && cleaned.first() == cleaned.last() {
                    cleaned.pop();
                }
                // Remove cyclic `a -> b -> a` zero-width spikes formed when
                // subtolerance vertex merges collapse a thin ear.
                let mut changed = true;
                while changed && cleaned.len() >= 3 {
                    changed = false;
                    let n = cleaned.len();
                    for i in 0..n {
                        let (Some(&prev), Some(&next)) =
                            (cleaned.get((i + n - 1) % n), cleaned.get((i + 1) % n))
                        else {
                            continue;
                        };
                        if prev == next {
                            let mut reduced = Vec::with_capacity(n - 2);
                            let drop_next = (i + 1) % n;
                            for (idx, &v) in cleaned.iter().enumerate() {
                                if idx != i && idx != drop_next {
                                    reduced.push(v);
                                }
                            }
                            cleaned = reduced;
                            changed = true;
                            break;
                        }
                    }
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
    Ok(Realized::from_assembly(witness, boundary, provenance)
        .with_lazy_result_table(hints)
        .with_construction_grade(&construction_grade))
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
                let samples = uv_samples.get(&key).map_or(&[][..], Vec::as_slice);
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
                            let dom = super::fast_surface::UvDomain::from_slices(
                                src_net.knots_u(),
                                src_net.knots_v(),
                            );
                            loop_uv.push(dom.clamp(uv));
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
            face.carriers().to_vec()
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
    let [p0, p1, p2, p3] = *net.points() else {
        return false;
    };
    let wts = net.weights();
    let [w0, ..] = *wts else {
        return false;
    };
    if wts.len() != 4 {
        return false;
    }
    const WEIGHT_UNIFORM_TOL: f64 = 1.0e-12; // H-3: dimensionless rational weight uniformity tolerance
    if wts
        .iter()
        .any(|w| (*w - w0).abs() > WEIGHT_UNIFORM_TOL * (1.0 + w0.abs()))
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
    let n = cross(sub(p1, p0), sub(p2, p0));
    let len = dot(n, n).sqrt();
    if len.is_nan() || len <= 0.0 {
        return false;
    }
    let scale = [p0, p1, p2, p3]
        .iter()
        .map(|p| p[0].abs().max(p[1].abs()).max(p[2].abs()))
        .fold(1.0_f64, f64::max);
    let dist = dot(sub(p3, p0), n).abs() / len;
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
    for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = dot(normal, normal).sqrt();
    if !(length > 0.0) {
        return None;
    }
    let normal = [normal[0] / length, normal[1] / length, normal[2] / length];
    let &origin = points.first()?;
    let mut e1 = None;
    for &p in points.get(1..).unwrap_or(&[]) {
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
    let planarity_tol = 1.0e-6 * size.max(1.0e-12); // H-3: relative planarity tolerance
    if points
        .iter()
        .any(|&p| dot(sub(p, origin), normal).abs() > planarity_tol)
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
            let global = if *remap.get(v)? != usize::MAX {
                *remap.get(v)?
            } else {
                let g = vertices.len();
                if let Some(slot) = remap.get_mut(v) {
                    *slot = g;
                }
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
            let tip = (0..count)
                .find(|&i| mapped.get((i + count - 1) % count) == mapped.get((i + 1) % count));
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
        let retained_net = face
            .net()
            .filter(|n| n.loop_uv().len() == mapped.len())
            .cloned();
        faces.push(LeafFaceInput {
            loop_: mapped,
            carriers,
            holes,
            hole_carriers,
            net: retained_net,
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
/// may belong to two closed shells or to two disjoint face umbrellas on one
/// shell (e.g. a pinched tangent contact): validate the unpinched manifold
/// components, not the homology of their vertex-glued quotient. Shared edges
/// remain shared and any open, irregular, or misoriented edge still fails the
/// unchanged gate.
pub(crate) fn homology_passes(boundary: &LeafBoundary) -> bool {
    let face_loops: Vec<Vec<&[usize]>> = boundary
        .faces()
        .iter()
        .map(|face| face.all_loops().collect())
        .collect();
    let unpinched = super::result_table::unpinch_vertex_umbrellas(&face_loops);
    if unpinched.irregular_vertex_links > 0 {
        if crate::boolean::diag::on("LOOK_ASSEMBLY_TRACE") {
            eprintln!(
                "ASSEMBLY gate: irregular_vertex_links={}",
                unpinched.irregular_vertex_links
            );
        }
        return false;
    }
    let mut vertices: Vec<Vertex<[f64; 3]>> =
        Vec::with_capacity(unpinched.unpinched_vertices.len());
    for &orig in &unpinched.unpinched_vertices {
        let Some(&point) = boundary.vertices().get(orig) else {
            return false;
        };
        vertices.push(Vertex::new(point));
    }
    let mut edges: rustc_hash::FxHashMap<(usize, usize), Edge<[f64; 3], ()>> =
        rustc_hash::FxHashMap::with_capacity_and_hasher(
            boundary.faces().len() * 2,
            Default::default(),
        );
    let mut shell: Shell<[f64; 3], (), ()> = Shell::new();
    for (fi, loops) in face_loops.iter().enumerate() {
        let mut wires: Vec<Wire<[f64; 3], ()>> = Vec::with_capacity(loops.len());
        for (li, loop_) in loops.iter().enumerate() {
            let Some(u_loop) = unpinched.corner_vertex.get(fi).and_then(|f| f.get(li)) else {
                return false;
            };
            let count = loop_.len();
            let mut wire_edges: Vec<Edge<[f64; 3], ()>> = Vec::with_capacity(count);
            let mut step = 0usize;
            while step < count {
                let (Some(&from), Some(&to)) = (u_loop.get(step), u_loop.get((step + 1) % count))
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
/// The assembly key of a vertex reference: a shared (cross-operand) name is
/// global, any other name is local to its leaf.
fn vertex_key(leaf: usize, identity: u64) -> (Option<usize>, u64) {
    if is_shared_identity(identity) {
        (None, identity)
    } else {
        (Some(leaf), identity)
    }
}

/// The typed assembly refusal (R6, §6.3 kind 6).
/// R6 sees only the kernel's own fragments failing to assemble, never a
/// proof that the result solid cannot exist, so the refusal is inconclusive.
fn assembly_error(detail: impl Into<String>) -> Cause {
    Cause::Local(Box::new(LocalCause {
        backing: Backing::Inconclusive,
        kind: RefusalKind::AssemblyNonManifold,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R6-assemble".to_string()),
            predicate: Some(detail.into()),
            ..Evidence::default()
        },
        partial: None,
    }))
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
        let seeded = kept_map.contains_key(&index);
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
    survey.skin_volume = leaves.first().map_or(0.0, leaf_volume);
    survey.cavity_volume = leaves.get(1).map_or(0.0, leaf_volume);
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
    type EdgeUseCounts = (usize, usize, usize, BTreeSet<usize>);
    let mut edge_uses: BTreeMap<(usize, usize), EdgeUseCounts> = BTreeMap::new();
    let mut face_edges: Vec<Vec<(usize, usize)>> = Vec::with_capacity(faces);
    let mut volume = 0.0;
    let mut total_holes = 0usize;
    let verts = boundary.vertices();
    for (face_index, face) in boundary.faces().iter().enumerate() {
        total_holes += face.holes().len();
        let mut keys = Vec::new();
        for loop_ in face.all_loops() {
            for (&from, &to) in loop_.iter().zip(loop_.iter().cycle().skip(1)) {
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
    for (_, _, _, incident) in edge_uses.values() {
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

/// Summary of an adaptive curved-surface tessellation over a [`LeafBoundary`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TessellationReport {
    /// Worst sampled deviation between any curved face's retained surface and
    /// its emitted triangles (model units).
    pub max_deviation: f64,
    /// Face index attaining `max_deviation`, if any curved face was refined.
    pub worst_face: Option<usize>,
    /// Number of faces carrying a non-planar curved `RationalNet`.
    pub curved_faces: usize,
    /// Number of faces on a curved carrier that were emitted flat without
    /// refinement; `max_deviation` does not bound them.
    pub unrefined_curved_faces: usize,
    /// Number of interior Steiner vertices inserted on curved face interiors.
    pub interior_points_added: usize,
    /// Number of shared topological edge subdivisions emitted across curved rims.
    pub edge_subdivisions: usize,
}

fn vec_sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn vec_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec_norm(a: [f64; 3]) -> f64 {
    vec_dot(a, a).sqrt()
}

fn point_triangle_dist(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let ab = vec_sub(b, a);
    let ac = vec_sub(c, a);
    let ap = vec_sub(p, a);
    let d1 = vec_dot(ab, ap);
    let d2 = vec_dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return vec_norm(ap);
    }
    let bp = vec_sub(p, b);
    let d3 = vec_dot(ab, bp);
    let d4 = vec_dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return vec_norm(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        let q = [a[0] + v * ab[0], a[1] + v * ab[1], a[2] + v * ab[2]];
        return vec_norm(vec_sub(p, q));
    }
    let cp = vec_sub(p, c);
    let d5 = vec_dot(ab, cp);
    let d6 = vec_dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return vec_norm(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        let q = [a[0] + w * ac[0], a[1] + w * ac[1], a[2] + w * ac[2]];
        return vec_norm(vec_sub(p, q));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        let bc = vec_sub(c, b);
        let q = [b[0] + w * bc[0], b[1] + w * bc[1], b[2] + w * bc[2]];
        return vec_norm(vec_sub(p, q));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    let q = [
        a[0] + ab[0] * v + ac[0] * w,
        a[1] + ab[1] * v + ac[1] * w,
        a[2] + ab[2] * v + ac[2] * w,
    ];
    vec_norm(vec_sub(p, q))
}

fn subdivide_curved_edge_uv(
    net: &super::nary::RationalNet,
    start: (f64, [f64; 2], [f64; 3]),
    end: (f64, [f64; 2], [f64; 3]),
    tol: f64,
    depth: usize,
    out: &mut Vec<(f64, [f64; 3])>,
) {
    if depth == 0 {
        return;
    }
    let (t0, uv0, p0) = start;
    let (t1, uv1, p1) = end;
    let tm = 0.5 * (t0 + t1);
    let uvm = [0.5 * (uv0[0] + uv1[0]), 0.5 * (uv0[1] + uv1[1])];
    let Some(pm) = net.eval_uv(uvm) else {
        return;
    };
    let mut dev = super::geomap::point_segment_distance(pm, p0, p1);
    for frac in [0.25_f64, 0.75_f64] {
        let uvq = [
            uv0[0] + frac * (uv1[0] - uv0[0]),
            uv0[1] + frac * (uv1[1] - uv0[1]),
        ];
        if let Some(pq) = net.eval_uv(uvq) {
            dev = dev.max(super::geomap::point_segment_distance(pq, p0, p1));
        }
    }
    if dev <= tol {
        return;
    }
    subdivide_curved_edge_uv(net, start, (tm, uvm, pm), tol, depth - 1, out);
    out.push((tm, pm));
    subdivide_curved_edge_uv(net, (tm, uvm, pm), end, tol, depth - 1, out);
}

/// Whether `face` lies on a curved surface: it carries a non-chord net, or
/// its loops are not coplanar.
fn lies_on_curved_carrier(verts: &[[f64; 3]], face: &LeafFace) -> bool {
    if let Some(net) = face.net() {
        if !super::incidence::is_chord_net(net) {
            return true;
        }
    }
    let rings = std::iter::once(face.outer_loop()).chain(face.holes().iter().map(|h| h.as_slice()));
    let points: Vec<[f64; 3]> = rings
        .flatten()
        .filter_map(|&i| verts.get(i).copied())
        .collect();
    if points.len() < 4 {
        return false;
    }
    let outer = face.outer_loop();
    let mut normal = [0.0_f64; 3];
    for (&vi, &vj) in outer.iter().zip(outer.iter().cycle().skip(1)) {
        let (Some(&a), Some(&b)) = (verts.get(vi), verts.get(vj)) else {
            return false;
        };
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = vec_norm(normal);
    let Some(&origin) = points.first() else {
        return false;
    };
    let extent = points
        .iter()
        .map(|&p| vec_norm(vec_sub(p, origin)))
        .fold(0.0_f64, f64::max);
    if length.is_nan() || length <= 0.0 || extent == 0.0 {
        return false;
    }
    let n = [normal[0] / length, normal[1] / length, normal[2] / length];
    points.iter().any(|&p| {
        let d = vec_sub(p, origin);
        (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]).abs() > 1.0e-9 * extent
    })
}

/// Flushes sub-`2^-142` (`spade::MIN_ALLOWED_VALUE`) residual noise around zero
/// before passing scaled UV coordinates to `spade` CDT.
#[inline]
fn sanitize_spade_uv(uv: [f64; 2]) -> [f64; 2] {
    const SPADE_MIN_ALLOWED: f64 = f64::from_bits(0x3710_0000_0000_0000);
    [
        if uv[0].abs() < SPADE_MIN_ALLOWED {
            0.0
        } else {
            uv[0]
        },
        if uv[1].abs() < SPADE_MIN_ALLOWED {
            0.0
        } else {
            uv[1]
        },
    ]
}

/// Adaptively tessellates a [`LeafBoundary`] so every curved face carrying a
/// non-planar [`super::nary::RationalNet`] meets `tol` across both shared
/// topological edges and curved face interiors, without cracking seams.
///
/// Shared topological edges are sampled **once** along the retained non-chord
/// surface and reused by every incident face. Curved face interiors are
/// refined by inserting interior UV Steiner points into a constrained Delaunay
/// triangulation (`spade` CDT) while keeping all boundary constraints intact.
pub fn tessellate_boundary_adaptive(
    boundary: &LeafBoundary,
    tol: f64,
) -> (Vec<[f64; 3]>, Vec<[usize; 3]>, TessellationReport) {
    let base_verts = boundary.vertices();
    let mut out_verts: Vec<[f64; 3]> = base_verts.to_vec();
    let mut out_tris: Vec<[usize; 3]> = Vec::new();
    let mut report = TessellationReport::default();

    if !(tol.is_finite() && tol > 0.0) {
        for face in boundary.faces() {
            out_tris.extend(triangulate_leaf_face(base_verts, face));
        }
        return (out_verts, out_tris, report);
    }

    // Pass 1: Sample every shared topological edge ONCE on its best non-chord
    // curved net so adjacent faces share identical boundary vertices (zero cracks).
    let edge_tol = 0.5 * tol;
    type SampledEdgeSpan = (usize, [f64; 2], [f64; 2]);
    let mut edge_carriers: BTreeMap<(usize, usize), SampledEdgeSpan> = BTreeMap::new();
    for (fi, face) in boundary.faces().iter().enumerate() {
        let Some(net) = face.net() else {
            continue;
        };
        if super::incidence::is_chord_net(net) || !face.holes().is_empty() || net.pole().is_some() {
            continue;
        }
        let outer = face.outer_loop();
        let luv = net.loop_uv();
        if outer.len() != luv.len() || outer.len() < 3 {
            continue;
        }
        for ((&a, &b), (&uv_cur, &uv_next)) in outer
            .iter()
            .zip(outer.iter().cycle().skip(1))
            .zip(luv.iter().zip(luv.iter().cycle().skip(1)))
        {
            let (lo, hi, uv_lo, uv_hi) = if a < b {
                (a, b, uv_cur, uv_next)
            } else {
                (b, a, uv_next, uv_cur)
            };
            edge_carriers.entry((lo, hi)).or_insert((fi, uv_lo, uv_hi));
        }
    }

    let mut edge_samples: BTreeMap<(usize, usize), Vec<(f64, usize)>> = BTreeMap::new();
    for ((lo, hi), (fi, uv_lo, uv_hi)) in edge_carriers {
        let Some(net) = boundary.faces().get(fi).and_then(|f| f.net()) else {
            continue;
        };
        let (Some(&p_lo), Some(&p_hi)) = (base_verts.get(lo), base_verts.get(hi)) else {
            continue;
        };
        let mut pts = Vec::new();
        subdivide_curved_edge_uv(
            net,
            (0.0, uv_lo, p_lo),
            (1.0, uv_hi, p_hi),
            edge_tol,
            7,
            &mut pts,
        );
        if !pts.is_empty() {
            let mut ids = Vec::with_capacity(pts.len());
            for (t, pt) in pts {
                let vid = out_verts.len();
                out_verts.push(pt);
                ids.push((t, vid));
                report.edge_subdivisions += 1;
            }
            edge_samples.insert((lo, hi), ids);
        }
    }

    let expand_loop = |lp: &[usize]| -> Vec<usize> {
        let mut expanded = Vec::with_capacity(lp.len());
        for (a, b) in closed_pairs(lp) {
            expanded.push(a);
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(samples) = edge_samples.get(&key) {
                if a < b {
                    for &(_, vid) in samples {
                        expanded.push(vid);
                    }
                } else {
                    for &(_, vid) in samples.iter().rev() {
                        expanded.push(vid);
                    }
                }
            }
        }
        expanded
    };

    // Pass 2: Triangulate each face, adaptively refining interiors of curved faces.
    for (fi, face) in boundary.faces().iter().enumerate() {
        let outer = face.outer_loop();
        let holes = face.holes();
        // A hole's vertices map onto the outer loop's chart; a face whose
        // holes do not is triangulated flat below.
        let hole_uvs: Option<Vec<Vec<[f64; 2]>>> = face.net().and_then(|net| {
            holes
                .iter()
                .map(|hole| super::result_table::loop_uv_on_net(base_verts, hole, net))
                .collect()
        });
        let curved_net = face.net().filter(|net| {
            !super::incidence::is_chord_net(net)
                && (holes.is_empty() || hole_uvs.is_some())
                && net.pole().is_none()
                && net.loop_uv().len() == outer.len()
        });

        if curved_net.is_none() && lies_on_curved_carrier(base_verts, face) {
            report.unrefined_curved_faces += 1;
        }
        if let Some(net) = curved_net {
            report.curved_faces += 1;
            let mut exp_ids = Vec::with_capacity(outer.len());
            let mut exp_uv = Vec::with_capacity(outer.len());
            // `[start, end)` of each loop in `exp_ids`: the outer loop, then
            // each hole, in the order the triangulation numbers them.
            let mut loop_ranges: Vec<(usize, usize)> = Vec::with_capacity(1 + holes.len());
            let no_holes = Vec::new();
            let hole_uvs = hole_uvs.as_ref().unwrap_or(&no_holes);
            let loops = std::iter::once((outer, net.loop_uv())).chain(
                holes
                    .iter()
                    .map(Vec::as_slice)
                    .zip(hole_uvs.iter().map(Vec::as_slice)),
            );
            for (ring, luv) in loops {
                let start = exp_ids.len();
                for ((&a, &b), (&uva, &uvb)) in ring
                    .iter()
                    .zip(ring.iter().cycle().skip(1))
                    .zip(luv.iter().zip(luv.iter().cycle().skip(1)))
                {
                    exp_ids.push(a);
                    exp_uv.push(uva);
                    let key = if a < b { (a, b) } else { (b, a) };
                    if let Some(samples) = edge_samples.get(&key) {
                        if a < b {
                            for &(t, vid) in samples {
                                exp_ids.push(vid);
                                exp_uv.push([
                                    uva[0] + t * (uvb[0] - uva[0]),
                                    uva[1] + t * (uvb[1] - uva[1]),
                                ]);
                            }
                        } else {
                            for &(t, vid) in samples.iter().rev() {
                                let s = 1.0 - t;
                                exp_ids.push(vid);
                                exp_uv.push([
                                    uva[0] + s * (uvb[0] - uva[0]),
                                    uva[1] + s * (uvb[1] - uva[1]),
                                ]);
                            }
                        }
                    }
                }
                loop_ranges.push((start, exp_ids.len()));
            }

            let boundary_count = exp_ids.len();
            let mut interior_uv: Vec<[f64; 2]> = Vec::new();
            let mut interior_ids: Vec<usize> = Vec::new();
            let mut seen_uv: BTreeSet<[i64; 2]> = BTreeSet::new();
            let mut u_min = f64::INFINITY;
            let mut u_max = f64::NEG_INFINITY;
            let mut v_min = f64::INFINITY;
            let mut v_max = f64::NEG_INFINITY;
            for &uv in &exp_uv {
                seen_uv.insert([
                    (uv[0] * 1.0e9).round() as i64,
                    (uv[1] * 1.0e9).round() as i64,
                ]);
                u_min = u_min.min(uv[0]);
                u_max = u_max.max(uv[0]);
                v_min = v_min.min(uv[1]);
                v_max = v_max.max(uv[1]);
            }

            // Estimate 3D arc-length metric along u and v so 2D Delaunay in
            // scaled UV builds 3D-isotropic triangles on high-aspect faces.
            let du_span = (u_max - u_min).max(1.0e-9);
            let dv_span = (v_max - v_min).max(1.0e-9);
            let mut len_u = 0.0_f64;
            let mut len_v = 0.0_f64;
            let metric_n = 8usize;
            for iv in [0.25_f64, 0.5, 0.75] {
                let v = v_min + iv * dv_span;
                let mut prev = net.eval_uv([u_min, v]);
                let mut acc = 0.0_f64;
                for k in 1..=metric_n {
                    let u = u_min + (k as f64 / metric_n as f64) * du_span;
                    let cur = net.eval_uv([u, v]);
                    if let (Some(p0), Some(p1)) = (prev, cur) {
                        acc += vec_norm(vec_sub(p1, p0));
                    }
                    prev = cur;
                }
                len_u = len_u.max(acc);
            }
            for iu in [0.25_f64, 0.5, 0.75] {
                let u = u_min + iu * du_span;
                let mut prev = net.eval_uv([u, v_min]);
                let mut acc = 0.0_f64;
                for k in 1..=metric_n {
                    let v = v_min + (k as f64 / metric_n as f64) * dv_span;
                    let cur = net.eval_uv([u, v]);
                    if let (Some(p0), Some(p1)) = (prev, cur) {
                        acc += vec_norm(vec_sub(p1, p0));
                    }
                    prev = cur;
                }
                len_v = len_v.max(acc);
            }
            let scale_u = if len_u > 1.0e-9 && len_v > 1.0e-9 {
                (len_u / du_span).max(1.0e-6)
            } else {
                1.0
            };
            let scale_v = if len_u > 1.0e-9 && len_v > 1.0e-9 {
                (len_v / dv_span).max(1.0e-6)
            } else {
                1.0
            };
            // Normalize metric scale so coordinates stay O(1) for spade robustness.
            let max_s = scale_u.max(scale_v).max(1.0e-9);
            let su = (scale_u / max_s).clamp(0.02, 1.0);
            let sv = (scale_v / max_s).clamp(0.02, 1.0);
            let exp_uv_scaled: Vec<[f64; 2]> = exp_uv
                .iter()
                .map(|&[u, v]| sanitize_spade_uv([u * su, v * sv]))
                .collect();

            // Seed a lightweight coarse interior lattice proportional to the 3D
            // aspect ratio so Round 0 avoids 100:1 sliver triangles. Points that
            // land outside the trimmed polygon are safely ignored by the CDT.
            if len_u > 1.0e-9 && len_v > 1.0e-9 {
                let ratio = (len_u / len_v).clamp(0.125, 8.0);
                let (nu, nv) = if ratio >= 1.0 {
                    (((4.0 * ratio).round() as usize).clamp(4, 24), 4usize)
                } else {
                    (4usize, ((4.0 / ratio).round() as usize).clamp(4, 24))
                };
                for iu in 1..nu {
                    let u = u_min + (iu as f64 / nu as f64) * du_span;
                    for iv in 1..nv {
                        let v = v_min + (iv as f64 / nv as f64) * dv_span;
                        let qk = [(u * 1.0e9).round() as i64, (v * 1.0e9).round() as i64];
                        if seen_uv.insert(qk) {
                            if let Some(pt) = net.eval_uv([u, v]) {
                                let vid = out_verts.len();
                                out_verts.push(pt);
                                interior_uv.push([u, v]);
                                interior_ids.push(vid);
                                report.interior_points_added += 1;
                            }
                        }
                    }
                }
            }

            let mut best_tris: Option<Vec<[usize; 3]>> = None;
            let mut face_max_dev = 0.0_f64;
            const MAX_ROUNDS: usize = 12;
            const MAX_INTERIOR: usize = 8192;

            let resolve_vid = |exp_ids: &[usize], interior_ids: &[usize], idx: usize| -> usize {
                if idx < boundary_count {
                    exp_ids.get(idx).copied().unwrap_or(0)
                } else {
                    interior_ids.get(idx - boundary_count).copied().unwrap_or(0)
                }
            };
            for round in 0..=MAX_ROUNDS {
                let interior_uv_scaled: Vec<[f64; 2]> = interior_uv
                    .iter()
                    .map(|&[u, v]| sanitize_spade_uv([u * su, v * sv]))
                    .collect();
                let outer_end = loop_ranges.first().map_or(0, |r| r.1);
                let hole_slices: Vec<&[[f64; 2]]> = loop_ranges
                    .get(1..)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|&(start, end)| exp_uv_scaled.get(start..end))
                    .collect();
                let Some(outer_uv_slice) = exp_uv_scaled.get(..outer_end) else {
                    break;
                };
                let Ok(tris) = truck_certified::formal::planar_holes::triangulate_polygon_with_holes_and_points_2d(
                    outer_uv_slice,
                    &hole_slices,
                    &interior_uv_scaled,
                ) else {
                    break;
                };
                let mut round_max_dev = 0.0_f64;
                let mut new_points: Vec<[f64; 2]> = Vec::new();

                let uv_of = |idx: usize| -> [f64; 2] {
                    if idx < boundary_count {
                        exp_uv.get(idx).copied().unwrap_or([0.0; 2])
                    } else {
                        interior_uv
                            .get(idx - boundary_count)
                            .copied()
                            .unwrap_or([0.0; 2])
                    }
                };
                let vid_of = |idx: usize| resolve_vid(&exp_ids, &interior_ids, idx);
                let is_boundary_edge = |i: usize, j: usize| -> bool {
                    loop_ranges.iter().any(|&(start, end)| {
                        let len = end - start;
                        let inside = |x: usize| (start..end).contains(&x);
                        inside(i)
                            && inside(j)
                            && ((i - start + 1) % len == j - start
                                || (j - start + 1) % len == i - start)
                    })
                };

                for &[ia, ib, ic] in &tris {
                    let (ua, ub, uc) = (uv_of(ia), uv_of(ib), uv_of(ic));
                    let (Some(&pa), Some(&pb), Some(&pc)) = (
                        out_verts.get(vid_of(ia)),
                        out_verts.get(vid_of(ib)),
                        out_verts.get(vid_of(ic)),
                    ) else {
                        continue;
                    };
                    let probes = [
                        (
                            [(ua[0] + ub[0] + uc[0]) / 3.0, (ua[1] + ub[1] + uc[1]) / 3.0],
                            false,
                        ),
                        (
                            [0.5 * (ua[0] + ub[0]), 0.5 * (ua[1] + ub[1])],
                            is_boundary_edge(ia, ib),
                        ),
                        (
                            [0.5 * (ub[0] + uc[0]), 0.5 * (ub[1] + uc[1])],
                            is_boundary_edge(ib, ic),
                        ),
                        (
                            [0.5 * (uc[0] + ua[0]), 0.5 * (uc[1] + ua[1])],
                            is_boundary_edge(ic, ia),
                        ),
                    ];
                    let mut worst_tri_dev = 0.0_f64;
                    let mut worst_uv = probes[0].0;
                    for (probe_uv, on_bdy) in probes {
                        let Some(q) = net.eval_uv(probe_uv) else {
                            continue;
                        };
                        let d = point_triangle_dist(q, pa, pb, pc);
                        if d > worst_tri_dev {
                            worst_tri_dev = d;
                            worst_uv = if on_bdy { probes[0].0 } else { probe_uv };
                        }
                    }
                    round_max_dev = round_max_dev.max(worst_tri_dev);
                    if round < MAX_ROUNDS
                        && worst_tri_dev > tol
                        && interior_uv.len() + new_points.len() < MAX_INTERIOR
                    {
                        let qk = [
                            (worst_uv[0] * 1.0e9).round() as i64,
                            (worst_uv[1] * 1.0e9).round() as i64,
                        ];
                        if seen_uv.insert(qk) {
                            new_points.push(worst_uv);
                        }
                    }
                }

                face_max_dev = round_max_dev;
                best_tris = Some(tris);
                if new_points.is_empty() || round_max_dev <= tol {
                    break;
                }
                for uv in new_points {
                    if let Some(pt) = net.eval_uv(uv) {
                        let vid = out_verts.len();
                        out_verts.push(pt);
                        interior_uv.push(uv);
                        interior_ids.push(vid);
                        report.interior_points_added += 1;
                    }
                }
            }

            if face_max_dev > report.max_deviation {
                report.max_deviation = face_max_dev;
                report.worst_face = Some(fi);
            }
            if let Some(tris) = best_tris {
                for [ia, ib, ic] in tris {
                    out_tris.push([
                        resolve_vid(&exp_ids, &interior_ids, ia),
                        resolve_vid(&exp_ids, &interior_ids, ib),
                        resolve_vid(&exp_ids, &interior_ids, ic),
                    ]);
                }
                continue;
            }
        }

        // Planar / holed / pole face: reuse expanded shared boundary vertices so
        // adjacent subdivided curved faces never crack.
        let exp_outer = expand_loop(outer);
        if exp_outer.len() == outer.len() && holes.iter().all(|h| expand_loop(h).len() == h.len()) {
            out_tris.extend(triangulate_leaf_face(&out_verts, face));
        } else {
            let exp_holes: Vec<Vec<usize>> = holes.iter().map(|h| expand_loop(h)).collect();
            out_tris.extend(triangulate_face(&out_verts, &exp_outer, &exp_holes));
        }
    }

    (out_verts, out_tris, report)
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
            .filter_map(|[a, b, c]| Some([*outer.get(a)?, *outer.get(b)?, *outer.get(c)?]))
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
    if let Some(tris) = try_cdt(&project_axis) {
        return tris;
    }
    bridge_holes_and_triangulate(vertices, outer, holes, &project_orthonormal)
}

/// Bridges holes into the outer loop (handling both holes that touch an outer
/// vertex/edge and strictly interior holes via Eberly's rightmost-vertex ray
/// bridge) and ear-clips the resulting simple loop. Only invoked when exact
/// 2D CDT refuses (e.g. a degenerate/touching hole vertex on an outer edge).
fn bridge_holes_and_triangulate(
    vertices: &[[f64; 3]],
    outer: &[usize],
    holes: &[Vec<usize>],
    proj: &dyn Fn([f64; 3]) -> [f64; 2],
) -> Vec<[usize; 3]> {
    let area2d = |loop_idx: &[usize]| -> f64 {
        let mut a = 0.0;
        for (&vi, &vj) in loop_idx.iter().zip(loop_idx.iter().cycle().skip(1)) {
            let (Some(&p), Some(&q)) = (vertices.get(vi), vertices.get(vj)) else {
                return 0.0;
            };
            let (u, v) = (proj(p), proj(q));
            a += u[0] * v[1] - v[0] * u[1];
        }
        0.5 * a
    };

    let mut merged: Vec<usize> = outer.to_vec();
    let outer_reversed = area2d(&merged) < 0.0;
    if outer_reversed {
        merged.reverse();
    }

    let mut hole_list: Vec<(f64, Vec<usize>)> = Vec::with_capacity(holes.len());
    for hole in holes {
        if hole.len() < 3 {
            continue;
        }
        let mut h = hole.clone();
        if area2d(&h) > 0.0 {
            h.reverse();
        }
        let max_x = h
            .iter()
            .filter_map(|&vi| vertices.get(vi).map(|&p| proj(p)[0]))
            .fold(f64::NEG_INFINITY, f64::max);
        hole_list.push((max_x, h));
    }
    hole_list.sort_by(|a, b| b.0.total_cmp(&a.0));

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
    );
    for &vi in &merged {
        if let Some(&p) = vertices.get(vi) {
            let q = proj(p);
            min_x = min_x.min(q[0]);
            max_x = max_x.max(q[0]);
            min_y = min_y.min(q[1]);
            max_y = max_y.max(q[1]);
        }
    }
    let span_x = if max_x >= min_x { max_x - min_x } else { 0.0 };
    let span_y = if max_y >= min_y { max_y - min_y } else { 0.0 };
    let scale = 1.0_f64.max(span_x.max(span_y));
    let touch_tol = 1.0e-9 * scale; // H-3: collinear/coincident touch band

    // Insert a returning twin bridge `(merged[mi], hole[hk])` /
    // `(hole[hk], merged[mi])` after `merged[mi]` without deleting
    // `merged[mi]` or splitting `(merged[mi], merged[mi+1])`, so every outer
    // and hole half-edge stays paired 1:1 with adjacent faces.
    let splice_bridge = |merged: &mut Vec<usize>, mi: usize, hole: &[usize], hk: usize| {
        let (Some(&hk_v), Some(&mi_v)) = (hole.get(hk), merged.get(mi)) else {
            return;
        };
        let hn = hole.len();
        let mut insert = Vec::with_capacity(hn + 2);
        insert.extend(hole.iter().copied().cycle().skip(hk).take(hn));
        insert.push(hk_v);
        insert.push(mi_v);
        merged.splice((mi + 1)..(mi + 1), insert);
    };

    for (_, hole) in hole_list {
        let hn = hole.len();
        let mn = merged.len();
        // 1a. Exact shared vertex index with outer loop.
        let mut spliced = false;
        for (hk, &hv) in hole.iter().enumerate() {
            if let Some(mi) = merged.iter().position(|&mv| mv == hv) {
                let mut insert = Vec::with_capacity(hn + 1);
                insert.extend(hole.iter().copied().cycle().skip(hk).take(hn));
                insert.push(hv);
                merged.splice(mi..=mi, insert);
                spliced = true;
                break;
            }
        }
        if spliced {
            continue;
        }

        // 1b. Near-coincident distinct vertex (`merged[mi] != hole[hk]`).
        'near_vertex: for (hk, &hv) in hole.iter().enumerate() {
            let Some(hp) = vertices.get(hv).map(|&p| proj(p)) else {
                continue;
            };
            for (mi, &mv) in merged.iter().enumerate() {
                let Some(mp) = vertices.get(mv).map(|&p| proj(p)) else {
                    continue;
                };
                if (hp[0] - mp[0]).hypot(hp[1] - mp[1]) <= touch_tol {
                    splice_bridge(&mut merged, mi, &hole, hk);
                    spliced = true;
                    break 'near_vertex;
                }
            }
        }
        if spliced {
            continue;
        }

        // 2. Hole vertex lying on the interior of an outer edge (T-junction touch).
        'edge_touch: for (hk, &hv) in hole.iter().enumerate() {
            let Some(hp) = vertices.get(hv).map(|&p| proj(p)) else {
                continue;
            };
            for (mi, (&m0, &m1)) in merged.iter().zip(merged.iter().cycle().skip(1)).enumerate() {
                let (Some(a), Some(b)) = (
                    vertices.get(m0).map(|&p| proj(p)),
                    vertices.get(m1).map(|&p| proj(p)),
                ) else {
                    continue;
                };
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len2 = dx * dx + dy * dy;
                if len2.is_nan() || len2 <= 0.0 {
                    continue;
                }
                let t = ((hp[0] - a[0]) * dx + (hp[1] - a[1]) * dy) / len2;
                if t > 0.0 && t < 1.0 {
                    let px = a[0] + t * dx;
                    let py = a[1] + t * dy;
                    if (hp[0] - px).hypot(hp[1] - py) <= touch_tol {
                        splice_bridge(&mut merged, mi, &hole, hk);
                        spliced = true;
                        break 'edge_touch;
                    }
                }
            }
        }
        if spliced {
            continue;
        }

        // 3. Strictly interior hole: Eberly rightmost-vertex +x visibility bridge.
        let mut best_hk = 0usize;
        let mut best_hx = f64::NEG_INFINITY;
        for (hk, &vi) in hole.iter().enumerate() {
            if let Some(&p) = vertices.get(vi) {
                let x = proj(p)[0];
                if x > best_hx {
                    best_hx = x;
                    best_hk = hk;
                }
            }
        }
        let Some(m_pt) = hole
            .get(best_hk)
            .and_then(|&vi| vertices.get(vi))
            .map(|&p| proj(p))
        else {
            return Vec::new();
        };
        let mut best_ix = f64::INFINITY;
        let mut best_edge: Option<(usize, usize)> = None;
        for (mi, (&m0, &m1)) in merged.iter().zip(merged.iter().cycle().skip(1)).enumerate() {
            let (Some(a), Some(b)) = (
                vertices.get(m0).map(|&p| proj(p)),
                vertices.get(m1).map(|&p| proj(p)),
            ) else {
                continue;
            };
            // Edge crossing horizontal ray y = m_pt[1] to the right of m_pt[0].
            let straddles =
                (a[1] <= m_pt[1] && b[1] > m_pt[1]) || (b[1] <= m_pt[1] && a[1] > m_pt[1]);
            if !straddles {
                continue;
            }
            let t = (m_pt[1] - a[1]) / (b[1] - a[1]);
            let ix = a[0] + t * (b[0] - a[0]);
            if (m_pt[0]..best_ix).contains(&ix) {
                best_ix = ix;
                best_edge = Some((mi, (mi + 1) % mn));
            }
        }
        let Some((ea, eb)) = best_edge else {
            return Vec::new();
        };
        let (Some(pa), Some(pb)) = (
            merged
                .get(ea)
                .and_then(|&vi| vertices.get(vi))
                .map(|&p| proj(p)),
            merged
                .get(eb)
                .and_then(|&vi| vertices.get(vi))
                .map(|&p| proj(p)),
        ) else {
            return Vec::new();
        };
        let mut bridge_mi = if pa[0] >= pb[0] { ea } else { eb };
        let mut bridge_pt = if pa[0] >= pb[0] { pa } else { pb };
        let i_pt = [best_ix, m_pt[1]];
        // Check if any reflex vertex of `merged` lies inside triangle (m_pt, i_pt, bridge_pt).
        let tri_ccw = cross2(m_pt, i_pt, bridge_pt) >= 0.0;
        let mut best_cos = f64::NEG_INFINITY;
        for (mi, &mv_cur) in merged.iter().enumerate() {
            if mi == bridge_mi {
                continue;
            }
            let (Some(prev), Some(curr), Some(next)) = (
                merged
                    .get((mi + mn - 1) % mn)
                    .and_then(|&vi| vertices.get(vi))
                    .map(|&p| proj(p)),
                vertices.get(mv_cur).map(|&p| proj(p)),
                merged
                    .get((mi + 1) % mn)
                    .and_then(|&vi| vertices.get(vi))
                    .map(|&p| proj(p)),
            ) else {
                continue;
            };
            if cross2(prev, curr, next) >= 0.0 {
                continue; // convex
            }
            let inside = if tri_ccw {
                point_in_triangle(curr, m_pt, i_pt, bridge_pt)
            } else {
                point_in_triangle(curr, m_pt, bridge_pt, i_pt)
            };
            if inside {
                let (dx, dy) = (curr[0] - m_pt[0], curr[1] - m_pt[1]);
                let d = dx.hypot(dy);
                if d > 0.0 {
                    let cos_a = dx / d;
                    if cos_a > best_cos {
                        best_cos = cos_a;
                        bridge_mi = mi;
                        bridge_pt = curr;
                    }
                }
            }
        }
        let _ = bridge_pt;
        splice_bridge(&mut merged, bridge_mi, &hole, best_hk);
    }

    if outer_reversed {
        merged.reverse();
    }
    let mut pts2d = Vec::with_capacity(merged.len());
    for &vi in &merged {
        let Some(&p) = vertices.get(vi) else {
            return Vec::new();
        };
        pts2d.push(proj(p));
    }
    ear_clip_2d(&pts2d)
        .into_iter()
        .filter_map(|[a, b, c]| Some([*merged.get(a)?, *merged.get(b)?, *merged.get(c)?]))
        .collect()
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
    let Some(&origin) = points.first() else {
        return Vec::new();
    };
    if points.len() < 3 {
        return Vec::new();
    }
    let shifted: Vec<[f64; 3]> = points
        .iter()
        .map(|&p| [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]])
        .collect();
    let normal = newell(&shifted);
    let components = [normal[0].abs(), normal[1].abs(), normal[2].abs()];
    let drop_axis = (0..3)
        .max_by(|left, right| components[*left].total_cmp(&components[*right]))
        .unwrap_or(2);
    let pts2d: Vec<[f64; 2]> = shifted
        .into_iter()
        .map(|point| match drop_axis {
            0 => [point[1], point[2]],
            1 => [point[0], point[2]],
            _ => [point[0], point[1]],
        })
        .collect();
    ear_clip_2d(&pts2d)
}

fn ear_clip_2d(pts: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let count = pts.len();
    if count < 3 {
        return Vec::new();
    }
    let mut indices: Vec<usize> = (0..count).collect();
    let reversed = signed_area_2d(pts, &indices) < 0.0;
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
            let (Some(&i0), Some(&i1), Some(&i2)) = (
                indices.get((position + length - 1) % length),
                indices.get(position),
                indices.get((position + 1) % length),
            ) else {
                continue;
            };
            let (Some(&a), Some(&b), Some(&c)) = (pts.get(i0), pts.get(i1), pts.get(i2)) else {
                continue;
            };
            if cross2(a, b, c) < 0.0 {
                continue;
            }
            let mut contains = false;
            for &other in &indices {
                if other == i0 || other == i1 || other == i2 {
                    continue;
                }
                let Some(&point) = pts.get(other) else {
                    continue;
                };
                if point == a || point == b || point == c {
                    continue;
                }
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

fn signed_area_2d(points: &[[f64; 2]], indices: &[usize]) -> f64 {
    let mut area = 0.0;
    for (&current, &next) in indices.iter().zip(indices.iter().cycle().skip(1)) {
        let (Some(&a), Some(&b)) = (points.get(current), points.get(next)) else {
            continue;
        };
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
    for (a, b) in closed_pairs(points) {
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
    ) -> Result<Fragment, String> {
        let geometry = FragmentGeometry::from_parts(
            FaceRef::new(leaf, face),
            0,
            coords.to_vec(),
            vec![loop_.to_vec()],
            ids.to_vec(),
        )
        .ok_or_else(|| "an audited cell geometry".to_string())?;
        Ok(Fragment::certified(Signature::from_bits(&[true]), geometry))
    }

    fn two_boxes(offset: [f64; 3], shared: &[(usize, usize)]) -> Result<Fragments, String> {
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
                .map(|p| {
                    [
                        p[0] + leaf as f64 * offset[0],
                        p[1] + leaf as f64 * offset[1],
                        p[2] + leaf as f64 * offset[2],
                    ]
                })
                .collect();
            let mut ids: Vec<u64> = (0..8)
                .map(|v| super::SHARED_ID_BASE + (leaf * 8 + v) as u64)
                .collect();
            if leaf == 1 {
                for &(a, b) in shared {
                    if let Some(slot) = ids.get_mut(b) {
                        *slot = super::SHARED_ID_BASE + a as u64;
                    }
                }
            }
            for (face, loop_) in loops.iter().enumerate() {
                fragments.push(certified_fragment(leaf, face as u32, &coords, loop_, &ids)?);
            }
        }
        Ok(Fragments::new(fragments))
    }

    #[test]
    fn closed_boxes_may_share_a_vertex_without_sharing_a_shell() -> Result<(), String> {
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        for (offset, shared) in [([1.0; 3], vec![(6, 0)]), ([2.0; 3], vec![])] {
            let fragments = two_boxes(offset, &shared)?;
            let result = nary_assemble(&fragments, &selected(&kept))
                .map_err(|e| format!("each edge-connected shell is closed: {e:?}"))?;
            let assembled = result
                .assembled()
                .ok_or_else(|| "assembled boxes".to_string())?;
            assert_eq!(assembled.faces().len(), 12);
        }
        Ok(())
    }

    #[test]
    fn shell_decomposition_does_not_admit_open_or_overlapping_shells() -> Result<(), String> {
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        let edge_touch = two_boxes([0.0; 3], &[(0, 0), (4, 4)])?;
        assert!(
            nary_assemble(&edge_touch, &selected(&kept)).is_err(),
            "overlapping closed boxes cannot be separated to hide edge over-use"
        );
        let point_touch = two_boxes([1.0; 3], &[(6, 0)])?;
        let mut open = kept;
        open[11] = FragmentDecision::Discard;
        assert!(
            nary_assemble(&point_touch, &selected(&open)).is_err(),
            "a closed neighbour cannot hide an open shell"
        );
        Ok(())
    }

    #[test]
    fn closed_boxes_touching_along_an_edge_keep_separate_shell_incidences() -> Result<(), String> {
        let fragments = two_boxes([1.0, 1.0, 0.0], &[(2, 0), (6, 4)])?;
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        let result = nary_assemble(&fragments, &selected(&kept))
            .map_err(|e| format!("line contact of closed shells: {e:?}"))?;
        let boundary = result
            .assembled()
            .ok_or_else(|| "assembled boxes".to_string())?;
        assert_eq!(boundary.faces().len(), 12);
        assert_eq!(
            boundary.vertices().len(),
            16,
            "distinct incidences, unchanged coordinates"
        );
        Ok(())
    }

    #[test]
    fn face_contact_with_both_internal_faces_kept_still_refuses() -> Result<(), String> {
        let fragments = two_boxes([1.0, 0.0, 0.0], &[(1, 0), (2, 3), (5, 4), (6, 7)])?;
        let kept = [FragmentDecision::Keep { flip: false }; 12];
        assert!(
            nary_assemble(&fragments, &selected(&kept)).is_err(),
            "a face overlap is not a line contact; selection must remove the internal faces"
        );
        Ok(())
    }

    #[test]
    fn a_kept_closed_tetra_assembles_with_its_provenance() -> Result<(), String> {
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
                .collect::<Result<Vec<_>, _>>()?,
        );
        let kept = [FragmentDecision::Keep { flip: false }; 4];
        let realized = nary_assemble(&fragments, &selected(&kept))
            .map_err(|e| format!("a closed tetra: {e:?}"))?;
        assert!(realized.assembled().is_some());
        assert_eq!(realized.provenance().len(), 4);
        assert!(realized
            .provenance()
            .iter()
            .all(|row| row.source_leaf() == 0));
        Ok(())
    }

    #[test]
    fn dropping_a_face_refuses_as_non_manifold() -> Result<(), String> {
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
                .collect::<Result<Vec<_>, _>>()?,
        );
        let kept = [
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Keep { flip: false },
            FragmentDecision::Discard,
        ];
        let Err(cause) = nary_assemble(&fragments, &selected(&kept)) else {
            return Err("an open shell must refuse".to_string());
        };
        assert_eq!(
            cause.kind(),
            truck_epistemics::realize::RefusalKind::AssemblyNonManifold
        );
        assert_eq!(
            cause.backing(),
            truck_epistemics::realize::Backing::Inconclusive
        );
        Ok(())
    }

    #[test]
    fn a_holed_shell_touching_another_along_an_edge_separates() -> Result<(), String> {
        // The tunnelled cube [0,10]^3 and the box [10,20]x[10,20]x[0,10]
        // share the vertical edge x = y = 10: four uses of one edge, two
        // shells, and two faces of the first carry holes.
        let mut coords: Vec<[f64; 3]> = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
            [3.0, 3.0, 0.0],
            [7.0, 3.0, 0.0],
            [7.0, 7.0, 0.0],
            [3.0, 7.0, 0.0],
            [3.0, 3.0, 10.0],
            [7.0, 3.0, 10.0],
            [7.0, 7.0, 10.0],
            [3.0, 7.0, 10.0],
        ];
        coords.extend([
            [20.0, 10.0, 0.0],
            [20.0, 20.0, 0.0],
            [10.0, 20.0, 0.0],
            [20.0, 10.0, 10.0],
            [20.0, 20.0, 10.0],
            [10.0, 20.0, 10.0],
        ]);
        let ids: Vec<u64> = (0..coords.len())
            .map(|v| super::SHARED_ID_BASE + v as u64)
            .collect();
        let make_frag =
            |leaf: usize, face: u32, loops: Vec<Vec<usize>>| -> Result<Fragment, String> {
                let geom = FragmentGeometry::from_parts(
                    FaceRef::new(leaf, face),
                    0,
                    coords.clone(),
                    loops,
                    ids.clone(),
                )
                .ok_or_else(|| "valid fragment geometry".to_string())?;
                Ok(Fragment::certified(Signature::from_bits(&[true]), geom))
            };
        let frags = vec![
            make_frag(0, 0, vec![vec![0, 3, 2, 1], vec![8, 9, 10, 11]])?,
            make_frag(0, 1, vec![vec![4, 5, 6, 7], vec![12, 15, 14, 13]])?,
            make_frag(0, 2, vec![vec![0, 1, 5, 4]])?,
            make_frag(0, 3, vec![vec![1, 2, 6, 5]])?,
            make_frag(0, 4, vec![vec![2, 3, 7, 6]])?,
            make_frag(0, 5, vec![vec![3, 0, 4, 7]])?,
            make_frag(0, 6, vec![vec![8, 12, 13, 9]])?,
            make_frag(0, 7, vec![vec![9, 13, 14, 10]])?,
            make_frag(0, 8, vec![vec![10, 14, 15, 11]])?,
            make_frag(0, 9, vec![vec![11, 15, 12, 8]])?,
            make_frag(1, 0, vec![vec![2, 18, 17, 16]])?,
            make_frag(1, 1, vec![vec![6, 19, 20, 21]])?,
            make_frag(1, 2, vec![vec![2, 16, 19, 6]])?,
            make_frag(1, 3, vec![vec![16, 17, 20, 19]])?,
            make_frag(1, 4, vec![vec![17, 18, 21, 20]])?,
            make_frag(1, 5, vec![vec![18, 2, 6, 21]])?,
        ];
        let fragments = Fragments::new(frags);
        let kept = [FragmentDecision::Keep { flip: false }; 16];
        let realized = nary_assemble(&fragments, &selected(&kept))
            .map_err(|e| format!("the edge contact separates into two shells: {e:?}"))?;
        let boundary = realized
            .assembled()
            .ok_or_else(|| "assembled boundary".to_string())?;
        assert_eq!(boundary.faces().len(), 16);
        assert_eq!(
            boundary.vertices().len(),
            24,
            "the shared edge's two vertices are copied"
        );
        let first_face = boundary
            .faces()
            .first()
            .ok_or_else(|| "first face present".to_string())?;
        assert_eq!(first_face.holes().len(), 1);
        Ok(())
    }

    #[test]
    fn cube_with_square_through_hole_assembles_and_triangulates_with_cdt() -> Result<(), String> {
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
        let make_frag = |face: u32, loops: Vec<Vec<usize>>| -> Result<Fragment, String> {
            let geom = FragmentGeometry::from_parts(
                FaceRef::new(0, face),
                0,
                coords.clone(),
                loops,
                ids.clone(),
            )
            .ok_or_else(|| "valid fragment geometry".to_string())?;
            Ok(Fragment::certified(Signature::from_bits(&[true]), geom))
        };
        let frags = vec![
            // Bottom face (outward -z): outer CW in XY [0,3,2,1], hole CCW in XY [8,9,10,11]
            make_frag(0, vec![vec![0, 3, 2, 1], vec![8, 9, 10, 11]])?,
            // Top face (outward +z): outer CCW in XY [4,5,6,7], hole CW in XY [12,15,14,13]
            make_frag(1, vec![vec![4, 5, 6, 7], vec![12, 15, 14, 13]])?,
            // 4 outer side walls (outward normals)
            make_frag(2, vec![vec![0, 1, 5, 4]])?,
            make_frag(3, vec![vec![1, 2, 6, 5]])?,
            make_frag(4, vec![vec![2, 3, 7, 6]])?,
            make_frag(5, vec![vec![3, 0, 4, 7]])?,
            // 4 inner tunnel walls (normals pointing INTO the tunnel, opposite to outer walls)
            make_frag(6, vec![vec![8, 12, 13, 9]])?,
            make_frag(7, vec![vec![9, 13, 14, 10]])?,
            make_frag(8, vec![vec![10, 14, 15, 11]])?,
            make_frag(9, vec![vec![11, 15, 12, 8]])?,
        ];
        let fragments = Fragments::new(frags);
        let kept = [FragmentDecision::Keep { flip: false }; 10];
        let realized = nary_assemble(&fragments, &selected(&kept))
            .map_err(|e| format!("genus-1 cube with through-hole assembles: {e:?}"))?;
        let boundary = realized
            .assembled()
            .ok_or_else(|| "assembled boundary".to_string())?;
        assert_eq!(
            boundary.faces().len(),
            10,
            "holes must NOT be flattened into separate faces"
        );
        let face0 = boundary
            .faces()
            .first()
            .ok_or_else(|| "face 0 present".to_string())?;
        let face1 = boundary
            .faces()
            .get(1)
            .ok_or_else(|| "face 1 present".to_string())?;
        assert_eq!(face0.holes().len(), 1);
        assert_eq!(face1.holes().len(), 1);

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
        Ok(())
    }

    #[test]
    fn adaptive_tessellation_refines_curved_face_interior_without_cracks() -> Result<(), String> {
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, RationalNet};
        // Closed 6-face B-rep box [0,10]x[0,10]x[0,2] whose top face carries a
        // bicubic Bezier dome bowing +0.8 mm in the interior while keeping flat
        // boundary edges matching the 4 planar side walls.
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 2.0],
            [10.0, 0.0, 2.0],
            [10.0, 10.0, 2.0],
            [0.0, 10.0, 2.0],
        ];
        let mut pts = Vec::with_capacity(16);
        for j in 0..4 {
            let v = j as f64 / 3.0;
            for i in 0..4 {
                let u = i as f64 / 3.0;
                let dome = if (i == 1 || i == 2) && (j == 1 || j == 2) {
                    1.6
                } else {
                    0.0
                };
                pts.push([10.0 * u, 10.0 * v, 2.0 + dome]);
            }
        }
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let weights = vec![1.0; 16];
        let loop_uv = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let net = RationalNet::from_parts(3, 3, knots.clone(), knots, pts, weights, loop_uv)
            .ok_or_else(|| "valid bicubic dome net".to_string())?;
        let face_in = |loop_: Vec<usize>, net: Option<RationalNet>| LeafFaceInput {
            carriers: vec![
                if net.is_some() {
                    CarrierClass::Spline
                } else {
                    CarrierClass::Line
                };
                loop_.len()
            ],
            loop_,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let boundary = LeafBoundary::from_face_inputs(
            vertices,
            vec![
                face_in(vec![0, 3, 2, 1], None),
                face_in(vec![4, 5, 6, 7], Some(net)),
                face_in(vec![0, 1, 5, 4], None),
                face_in(vec![1, 2, 6, 5], None),
                face_in(vec![2, 3, 7, 6], None),
                face_in(vec![3, 0, 4, 7], None),
            ],
        )
        .ok_or_else(|| "closed curved-top box".to_string())?;

        let (_verts, tris, report) = super::tessellate_boundary_adaptive(&boundary, 0.01);
        assert_eq!(report.curved_faces, 1);
        assert_eq!(report.unrefined_curved_faces, 0);
        assert!(
            report.interior_points_added > 0,
            "curved dome interior must insert Steiner points"
        );
        assert!(
            report.max_deviation <= 0.01,
            "adaptive deviation {} exceeded 0.01",
            report.max_deviation
        );
        // Verify zero cracks: every undirected edge appears exactly twice with
        // opposite half-edge orientations.
        let mut uses: std::collections::BTreeMap<(usize, usize), (usize, usize)> =
            std::collections::BTreeMap::new();
        for [a, b, c] in &tris {
            for &(u, v) in &[(*a, *b), (*b, *c), (*c, *a)] {
                let e = uses.entry((u.min(v), u.max(v))).or_default();
                e.0 += 1;
                if u < v {
                    e.1 += 1;
                }
            }
        }
        assert!(
            uses.values().all(|&(total, fwd)| total == 2 && fwd == 1),
            "adaptive mesh must remain closed, oriented, and crack-free"
        );
        Ok(())
    }

    #[test]
    fn adaptive_tessellation_refines_with_sub_spade_underflow_boundary_uv() -> Result<(), String> {
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput, RationalNet};
        // High-aspect curved-top box [0,10]x[0,40]x[0,2] (`su=0.25, sv=1.0`) with an
        // edge vertex whose boundary UV sits just above 2^-142 before metric scaling
        // (`3e-43 * 0.25 < 1.79366e-43`), reproducing STEP projection underflow.
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 40.0, 0.0],
            [0.0, 40.0, 0.0],
            [0.0, 0.0, 2.0],
            [10.0, 0.0, 2.0],
            [10.0, 40.0, 2.0],
            [0.0, 40.0, 2.0],
            [0.0, 20.0, 2.0],
        ];
        let mut pts = Vec::with_capacity(16);
        for j in 0..4 {
            let v = j as f64 / 3.0;
            for i in 0..4 {
                let u = i as f64 / 3.0;
                let dome = if (i == 1 || i == 2) && (j == 1 || j == 2) {
                    1.6
                } else {
                    0.0
                };
                pts.push([10.0 * u, 40.0 * v, 2.0 + dome]);
            }
        }
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let weights = vec![1.0; 16];
        let loop_uv = vec![
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [3.0e-43, 0.5], // H-3: synthetic boundary UV residual scaled below 2^-142
        ];
        let net = RationalNet::from_parts(3, 3, knots.clone(), knots, pts, weights, loop_uv)
            .ok_or_else(|| "valid bicubic dome net".to_string())?;
        let face_in = |loop_: Vec<usize>, net: Option<RationalNet>| LeafFaceInput {
            carriers: vec![
                if net.is_some() {
                    CarrierClass::Spline
                } else {
                    CarrierClass::Line
                };
                loop_.len()
            ],
            loop_,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let boundary = LeafBoundary::from_face_inputs(
            vertices,
            vec![
                face_in(vec![0, 3, 2, 1], None),
                face_in(vec![4, 5, 6, 7, 8], Some(net)),
                face_in(vec![0, 1, 5, 4], None),
                face_in(vec![1, 2, 6, 5], None),
                face_in(vec![2, 3, 7, 6], None),
                face_in(vec![3, 0, 4, 8, 7], None),
            ],
        )
        .ok_or_else(|| "closed curved-top box with split seam vertex".to_string())?;

        let (_verts, tris, report) = super::tessellate_boundary_adaptive(&boundary, 0.01);
        assert_eq!(report.curved_faces, 1);
        assert_eq!(report.unrefined_curved_faces, 0);
        assert!(
            report.interior_points_added > 0,
            "curved dome interior must insert Steiner points despite near-zero UV underflow"
        );
        assert!(
            report.max_deviation <= 0.01,
            "adaptive deviation {} exceeded 0.01",
            report.max_deviation
        );
        let mut uses: std::collections::BTreeMap<(usize, usize), (usize, usize)> =
            std::collections::BTreeMap::new();
        for [a, b, c] in &tris {
            for &(u, v) in &[(*a, *b), (*b, *c), (*c, *a)] {
                let e = uses.entry((u.min(v), u.max(v))).or_default();
                e.0 += 1;
                if u < v {
                    e.1 += 1;
                }
            }
        }
        assert!(
            uses.values().all(|&(total, fwd)| total == 2 && fwd == 1),
            "adaptive mesh must remain closed, oriented, and crack-free"
        );
        Ok(())
    }

    #[test]
    fn a_warped_face_without_a_net_is_counted_as_unrefined() -> Result<(), String> {
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput};
        // A box with one top corner raised: the side faces stay planar, the
        // top is a warped quad with no net, so it is emitted flat.
        let vertices = vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 2.0],
            [10.0, 0.0, 2.0],
            [10.0, 10.0, 3.0],
            [0.0, 10.0, 2.0],
        ];
        let face_in = |loop_: Vec<usize>| LeafFaceInput {
            carriers: vec![CarrierClass::Line; loop_.len()],
            loop_,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let boundary = LeafBoundary::from_face_inputs(
            vertices,
            vec![
                face_in(vec![0, 3, 2, 1]),
                face_in(vec![4, 5, 6, 7]),
                face_in(vec![0, 1, 5, 4]),
                face_in(vec![1, 2, 6, 5]),
                face_in(vec![2, 3, 7, 6]),
                face_in(vec![3, 0, 4, 7]),
            ],
        )
        .ok_or_else(|| "closed warped box".to_string())?;
        let (_verts, _tris, report) = super::tessellate_boundary_adaptive(&boundary, 0.01);
        assert_eq!(report.curved_faces, 0);
        assert_eq!(report.unrefined_curved_faces, 1);
        Ok(())
    }

    #[test]
    fn triangulate_face_recovers_hole_touching_outer_edge() -> Result<(), String> {
        // Reproduces grid.py ef -1e-7: a 10x10 face on x=5 with a 3-vertex
        // triangular hole touching the interior of the top edge z=5 at y=1+1e-7.
        let vertices = vec![
            [5.0, -5.0, -5.0],
            [5.0, 5.0, -5.0],
            [5.0, 5.0, 5.0],
            [5.0, -5.0, 5.0],
            [5.0, 1.000_000_1, 5.0],
            [5.0, 1.000_000_1, -3.0],
            [5.0, 0.999_999_9, -3.0],
        ];
        let outer = vec![0, 1, 2, 3];
        let holes = vec![vec![4, 5, 6]];
        let tris = super::triangulate_face(&vertices, &outer, &holes);
        assert!(
            !tris.is_empty(),
            "touching-edge hole must triangulate instead of dropping the face"
        );
        let mut area = 0.0;
        for &[a, b, c] in &tris {
            let va = vertices
                .get(a)
                .copied()
                .ok_or_else(|| "tri vertex a".to_string())?;
            let vb = vertices
                .get(b)
                .copied()
                .ok_or_else(|| "tri vertex b".to_string())?;
            let vc = vertices
                .get(c)
                .copied()
                .ok_or_else(|| "tri vertex c".to_string())?;
            let u = super::vec_sub(vb, va);
            let v = super::vec_sub(vc, va);
            let cr = super::cross(u, v);
            area += 0.5 * cr[0];
        }
        let expected = 100.0 - 0.5 * 2.0e-7 * 8.0;
        assert!(
            (area.abs() - expected).abs() <= 1.0e-9,
            "triangulated area {} vs expected {}",
            area,
            expected
        );
        Ok(())
    }

    #[test]
    fn triangulate_face_thin_annulus_preserves_manifold_half_edges_under_far_rotation() {
        use super::super::nary::{CarrierClass, LeafBoundary, LeafFaceInput};

        let d = 1.0e-9_f64; // H-3: synthetic thin-wall annulus gap
        let base_pts = vec![
            [0.0, 0.0, 0.0],
            [20.0, 0.0, 0.0],
            [20.0, 16.0, 0.0],
            [0.0, 16.0, 0.0],
            [0.0, 0.0, 10.0],
            [20.0, 0.0, 10.0],
            [20.0, 16.0, 10.0],
            [0.0, 16.0, 10.0],
            [d, d, d],
            [20.0 - d, d, d],
            [20.0 - d, 16.0 - d, d],
            [d, 16.0 - d, d],
            [d, d, 10.0],
            [20.0 - d, d, 10.0],
            [20.0 - d, 16.0 - d, 10.0],
            [d, 16.0 - d, 10.0],
        ];
        let rot_axis = [0.3_f64, -0.7_f64, 0.6_f64];
        let norm =
            (rot_axis[0] * rot_axis[0] + rot_axis[1] * rot_axis[1] + rot_axis[2] * rot_axis[2])
                .sqrt();
        let u = [rot_axis[0] / norm, rot_axis[1] / norm, rot_axis[2] / norm];
        let (s, c) = (1.1_f64).sin_cos();
        let t = [1234.5_f64, -987.25_f64, 456.75_f64];
        let pts: Vec<[f64; 3]> = base_pts
            .into_iter()
            .map(|p| {
                let dot_up = u[0] * p[0] + u[1] * p[1] + u[2] * p[2];
                let cross_up = [
                    u[1] * p[2] - u[2] * p[1],
                    u[2] * p[0] - u[0] * p[2],
                    u[0] * p[1] - u[1] * p[0],
                ];
                [
                    p[0] * c + cross_up[0] * s + u[0] * dot_up * (1.0 - c) + t[0],
                    p[1] * c + cross_up[1] * s + u[1] * dot_up * (1.0 - c) + t[1],
                    p[2] * c + cross_up[2] * s + u[2] * dot_up * (1.0 - c) + t[2],
                ]
            })
            .collect();

        let outer = vec![4, 5, 6, 7];
        let holes = vec![vec![12, 15, 14, 13]];
        let rim_tris = super::triangulate_face(&pts, &outer, &holes);
        assert!(
            !rim_tris.is_empty(),
            "thin sub-band annulus rim must triangulate under far + rotation"
        );

        let face_in = |loop_: Vec<usize>| LeafFaceInput {
            carriers: vec![CarrierClass::Line; loop_.len()],
            loop_,
            holes: Vec::new(),
            hole_carriers: Vec::new(),
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let mut inputs: Vec<LeafFaceInput> = vec![
            face_in(vec![0, 3, 2, 1]),
            face_in(vec![0, 1, 5, 4]),
            face_in(vec![1, 2, 6, 5]),
            face_in(vec![2, 3, 7, 6]),
            face_in(vec![3, 0, 4, 7]),
            face_in(vec![8, 9, 10, 11]),
            face_in(vec![8, 12, 13, 9]),
            face_in(vec![9, 13, 14, 10]),
            face_in(vec![10, 14, 15, 11]),
            face_in(vec![11, 15, 12, 8]),
        ];
        for [a, b, c] in rim_tris {
            inputs.push(face_in(vec![a, b, c]));
        }
        assert!(
            LeafBoundary::from_face_inputs(pts, inputs).is_some(),
            "triangulated thin-wall rim must preserve manifold half-edges for LeafBoundary::audit"
        );
    }
}
