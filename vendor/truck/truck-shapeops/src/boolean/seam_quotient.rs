#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M1 Certified Seam Quotient — Post-R5 Face-Patch Transaction.
//!
//! Implements §8 of `docs/MULTI_SPAN_SPLINE_CARRIERS_BUILD_SPEC.md`: merges
//! adjacent retained fragments belonging to the same `(source_leaf, carrier_id, flip)`
//! smooth carrier strip across interior `VirtualComputationalSeam` edges as an
//! atomic **Certified Face-Patch Transaction** verifying:
//!
//! 1. **Retained region invariance:** Exact 2D carrier UV signed-area conservation
//!    between input fragments and output `(outer, holes)` face components.
//! 2. **Computational-only removal:** Only opposite half-edge pairs between distinct
//!    computational spans of the same `(source_leaf, carrier_id, flip)`, never a
//!    `Trace` intersection edge, never a genuine `CreaseC0`, and never a
//!    `PeriodicChartSeam` (verified by matching global `(u, v)` on both sides).
//! 3. **External boundary preservation:** Surviving directed half-edges equal the
//!    exact symmetric cancellation of opposite virtual seam half-edges.
//! 4. **Local manifoldness & embedded topology:** Pinch-vertex guard (`out_deg == 1`),
//!    exact `point_strictly_inside` hole-to-outer assignment (supporting multiple
//!    holes and islands inside holes), and certified `spade` CDT validation
//!    (`chi_face = 1 - h_face`, exact boundary match, connected dual graph) in
//!    flat 2D carrier UV space.
//! 5. **Exact Euler accounting:** `ΔV_dropped - ΔE_canceled + Σ Δ(1 - h_f) == 0`.
//! 6. **Independent postconditions:** Shell-wide `LeafBoundary::audit` and
//!    `nassemble::homology_passes` (`mod2_homology` + `chi_homology_gate`).

use std::collections::BTreeMap;

use rustc_hash::{FxHashMap, FxHashSet};
use truck_certified::formal::planar_holes::{
    point_strictly_inside, triangulate_polygon_with_holes_2d,
};
use truck_geometry::prelude::Point2;

use super::geomap::dist3;

use super::nary::{
    assembled_carriers, CarrierId, CarrierProjection, FaceProvenance, Fragments, LeafBoundary,
    LeafFaceInput, LeafSolid, Selected,
};
use super::nassemble::homology_passes;

type UvSample = ([f64; 3], [f64; 2]);
type UvSampleMap = FxHashMap<(usize, u32), Vec<UvSample>>;
type MergedFace = (LeafFaceInput, FaceProvenance);

struct AttachedUv {
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
}

fn closed_pairs<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    slice
        .iter()
        .copied()
        .zip(slice.iter().copied().cycle().skip(1))
}

/// Runs the Certified Seam Quotient transaction over an assembled boundary.
///
/// Returns `Some((new_boundary, new_provenance))` when one or more smooth
/// virtual seams were eliminated and all transaction invariants + independent
/// postconditions passed; returns `None` when no smooth carrier seams are
/// eligible, or if any postcondition fails
/// (fail-safe rollback to the original boundary).
pub(crate) fn apply_seam_quotient(
    leaves: &[LeafSolid],
    fragments: Option<(&Fragments, &Selected)>,
    boundary: &LeafBoundary,
    provenance: &[FaceProvenance],
    face_flips: &[bool],
    trace_edges: &FxHashSet<(usize, usize)>,
    cut_edges: &FxHashSet<(usize, usize)>,
) -> Option<(LeafBoundary, Vec<FaceProvenance>)> {
    if boundary.faces().len() != provenance.len() || provenance.len() != face_flips.len() {
        return None;
    }

    // Group assembled faces by `(source_leaf, carrier_id, flip)`.
    let mut groups: BTreeMap<(usize, CarrierId, bool), Vec<usize>> = BTreeMap::new();
    let mut needs_uv_attach: Vec<usize> = Vec::new();
    for (fi, (prov, &flip)) in provenance.iter().zip(face_flips.iter()).enumerate() {
        let Some(src_leaf) = leaves.get(prov.source_leaf()) else {
            continue;
        };
        let Some(src_face) = src_leaf.boundary().faces().get(prov.source_face() as usize) else {
            continue;
        };
        if let (Some(cid), Some(dom), Some(face)) = (
            src_face.carrier_id(),
            src_face.span_uv_domain(),
            boundary.faces().get(fi),
        ) {
            groups
                .entry((prov.source_leaf(), cid, flip))
                .or_default()
                .push(fi);
            if matches!(dom, CarrierProjection::SpanUv { .. })
                && face.outer_uv().is_empty()
                && (face.outer_loop().len() > 4 || !face.holes().is_empty())
            {
                needs_uv_attach.push(fi);
            }
        }
    }
    if !groups.values().any(|list| list.len() >= 2) && needs_uv_attach.is_empty() {
        return None;
    }

    // Index recorded R3 fragment UVs per `(source_leaf, source_face)` when available.
    let mut uv_samples: UvSampleMap = FxHashMap::default();
    if let Some((frags, sel)) = fragments {
        for (frag_idx, _) in sel.kept() {
            let Some(geom) = frags.get(frag_idx).and_then(|f| f.geometry()) else {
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
    }

    let vertices = boundary.vertices();
    let faces = boundary.faces();
    // Precompute how many total boundary faces reference each vertex (for exact ΔV accounting).
    let mut global_vertex_face_count: Vec<usize> = vec![0; vertices.len()];
    for face in faces {
        let mut seen: FxHashSet<usize> = FxHashSet::default();
        for lp in face.all_loops() {
            for &v in lp {
                if !seen.insert(v) {
                    continue;
                }
                if let Some(slot) = global_vertex_face_count.get_mut(v) {
                    *slot += 1;
                }
            }
        }
    }

    let mut replaced: Vec<bool> = vec![false; faces.len()];
    let mut merged_outputs: Vec<(usize, LeafFaceInput, FaceProvenance)> = Vec::new();
    let mut total_seams_eliminated = 0usize;

    for ((src_leaf_idx, carrier_id, _flip), group_faces) in groups {
        if group_faces.len() < 2 {
            continue;
        }
        let Some(src_leaf) = leaves.get(src_leaf_idx) else {
            continue;
        };
        let Some(face_uvs) = recover_group_uvs(
            src_leaf,
            src_leaf_idx,
            vertices,
            faces,
            provenance,
            &group_faces,
            &uv_samples,
        ) else {
            continue;
        };

        // Identify candidate opposite half-edge pairs between distinct spans of this carrier.
        // Map directed half-edge `(a, b)` -> owning assembled face index `fi`.
        let mut dir_owner: FxHashMap<(usize, usize), usize> = FxHashMap::default();
        for &fi in &group_faces {
            let Some(face) = faces.get(fi) else {
                continue;
            };
            for lp in face.all_loops() {
                for (a, b) in closed_pairs(lp) {
                    dir_owner.insert((a, b), fi);
                }
            }
        }

        // Build adjacency over eligible virtual seam pairs so we process each
        // edge-connected merge cluster independently (an obstacle in one cluster
        // never blocks clean merges in another).
        let mut eligible_pairs: FxHashSet<(usize, usize)> = FxHashSet::default();
        let mut adj: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        for (&(a, b), &fi) in &dir_owner {
            if a >= b {
                continue;
            }
            let Some(&fj) = dir_owner.get(&(b, a)) else {
                continue;
            };
            if fi == fj {
                continue;
            }
            // Precondition 2: distinct computational spans OR a DCEL hole-cut bridge
            // (`CellSegmentSource::Cut`) inside one carrier face, never a Trace edge.
            if let (Some(pi), Some(pj)) = (provenance.get(fi), provenance.get(fj)) {
                if pi.source_face() == pj.source_face() && !cut_edges.contains(&(a, b)) {
                    continue;
                }
            }
            if trace_edges.contains(&(a, b)) {
                continue;
            }
            // Precondition 2b: matching global UV on both sides (automatically
            // refuses PeriodicChartSeam where u_min != u_max!).
            let (Some(&uva_i), Some(&uvb_i)) = (face_uvs.get(&(fi, a)), face_uvs.get(&(fi, b)))
            else {
                continue;
            };
            let (Some(&uva_j), Some(&uvb_j)) = (face_uvs.get(&(fj, a)), face_uvs.get(&(fj, b)))
            else {
                continue;
            };
            let uv_scale = 1.0_f64
                .max(uva_i[0].abs())
                .max(uva_i[1].abs())
                .max(uvb_i[0].abs())
                .max(uvb_i[1].abs());
            let uv_tol = 1.0e-4 * uv_scale;
            if dist2d(uva_i, uva_j) > uv_tol || dist2d(uvb_i, uvb_j) > uv_tol {
                continue;
            }
            eligible_pairs.insert((a, b));
            adj.entry(fi).or_default().push(fj);
            adj.entry(fj).or_default().push(fi);
        }
        if eligible_pairs.is_empty() {
            continue;
        }

        // Partition `group_faces` into connected clusters across eligible virtual seam edges.
        let mut visited: FxHashSet<usize> = FxHashSet::default();
        for &seed in &group_faces {
            if visited.contains(&seed) || !adj.contains_key(&seed) {
                continue;
            }
            let mut cluster = Vec::new();
            let mut stack = vec![seed];
            visited.insert(seed);
            while let Some(cur) = stack.pop() {
                cluster.push(cur);
                if let Some(nbrs) = adj.get(&cur) {
                    for &nb in nbrs {
                        if visited.insert(nb) {
                            stack.push(nb);
                        }
                    }
                }
            }
            cluster.sort_unstable();
            if cluster.len() < 2 {
                continue;
            }

            if let Some((emitted, seams_removed)) = run_cluster_transaction(
                src_leaf_idx,
                carrier_id,
                &cluster,
                &ClusterInputs {
                    faces,
                    provenance,
                    face_uvs: &face_uvs,
                    eligible_pairs: &eligible_pairs,
                    global_vertex_face_count: &global_vertex_face_count,
                },
            ) {
                for &fi in &cluster {
                    if let Some(slot) = replaced.get_mut(fi) {
                        *slot = true;
                    }
                }
                let Some(&anchor) = cluster.first() else {
                    continue;
                };
                for (input, prov) in emitted {
                    merged_outputs.push((anchor, input, prov));
                }
                total_seams_eliminated += seams_removed;
            }
        }
    }

    // Attach flat 2D carrier UV polygons to unmerged native multi-span curved
    // faces (`SpanUv`) so `triangulate_leaf_face` runs certified 2D `spade` CDT
    // instead of 3D Newell-plane projection (which folds curved C-shaped strips).
    let mut attached_uvs: BTreeMap<usize, AttachedUv> = BTreeMap::new();
    for fi in needs_uv_attach {
        if replaced.get(fi).copied() == Some(true) {
            continue;
        }
        let (Some(&prov), Some(face)) = (provenance.get(fi), faces.get(fi)) else {
            continue;
        };
        let Some(src_leaf) = leaves.get(prov.source_leaf()) else {
            continue;
        };
        let Some(face_uvs) = recover_group_uvs(
            src_leaf,
            prov.source_leaf(),
            vertices,
            faces,
            provenance,
            &[fi],
            &uv_samples,
        ) else {
            continue;
        };
        let Some(outer_uv): Option<Vec<[f64; 2]>> = face
            .outer_loop()
            .iter()
            .map(|&v| face_uvs.get(&(fi, v)).copied())
            .collect()
        else {
            continue;
        };
        let Some(hole_uvs): Option<Vec<Vec<[f64; 2]>>> = face
            .holes()
            .iter()
            .map(|h| h.iter().map(|&v| face_uvs.get(&(fi, v)).copied()).collect())
            .collect()
        else {
            continue;
        };
        let area = signed_area_2d(&outer_uv);
        let holes_valid = hole_uvs.iter().all(|h| {
            h.len() >= 3 && signed_area_2d(h).is_finite() && signed_area_2d(h).abs() > 1.0e-12
        });
        if outer_uv.len() >= 3 && area.is_finite() && area.abs() > 1.0e-12 && holes_valid {
            attached_uvs.insert(
                fi,
                AttachedUv {
                    outer: outer_uv,
                    holes: hole_uvs,
                },
            );
        }
    }

    if total_seams_eliminated == 0 && attached_uvs.is_empty() {
        return None;
    }

    // Assemble replacement face list in deterministic anchor order.
    let mut by_anchor: BTreeMap<usize, Vec<MergedFace>> = BTreeMap::new();
    for (anchor, input, prov) in merged_outputs {
        by_anchor.entry(anchor).or_default().push((input, prov));
    }

    let mut raw_faces: Vec<LeafFaceInput> = Vec::with_capacity(faces.len());
    let mut raw_prov: Vec<FaceProvenance> = Vec::with_capacity(faces.len());
    for (fi, face) in faces.iter().enumerate() {
        if replaced.get(fi).copied() == Some(true) {
            if let Some(list) = by_anchor.remove(&fi) {
                for (input, prov) in list {
                    let result_face = u32::try_from(raw_faces.len()).ok()?;
                    raw_faces.push(input);
                    raw_prov.push(FaceProvenance::new(
                        result_face,
                        prov.source_leaf(),
                        prov.source_face(),
                    ));
                }
            }
        } else {
            let result_face = u32::try_from(raw_faces.len()).ok()?;
            let AttachedUv {
                outer: outer_uv,
                holes: hole_uvs,
            } = attached_uvs.remove(&fi).unwrap_or_else(|| AttachedUv {
                outer: face.outer_uv().to_vec(),
                holes: face.hole_uvs().to_vec(),
            });
            let prov = provenance.get(fi)?;
            raw_faces.push(LeafFaceInput {
                loop_: face.outer_loop().to_vec(),
                carriers: face.carriers().to_vec(),
                holes: face.holes().to_vec(),
                hole_carriers: face.hole_carriers().to_vec(),
                net: face.net().cloned(),
                outer_uv,
                hole_uvs,
                carrier_id: face.carrier_id(),
                span_uv_domain: face.span_uv_domain(),
            });
            raw_prov.push(FaceProvenance::new(
                result_face,
                prov.source_leaf(),
                prov.source_face(),
            ));
        }
    }

    // Compact vertex table: drop vertices strictly interior to eliminated virtual seams.
    let mut remap: Vec<usize> = vec![usize::MAX; vertices.len()];
    let mut new_vertices: Vec<[f64; 3]> = Vec::with_capacity(vertices.len());
    for face in &mut raw_faces {
        for v in face.loop_.iter_mut().chain(face.holes.iter_mut().flatten()) {
            let idx = *v;
            let slot = remap.get_mut(idx)?;
            let mapped = if *slot != usize::MAX {
                *slot
            } else {
                let next = new_vertices.len();
                *slot = next;
                new_vertices.push(*vertices.get(idx)?);
                next
            };
            *v = mapped;
        }
    }

    // Independent postconditions: full boundary incidence audit + mod2_homology gate.
    // When `total_seams_eliminated == 0`, only `outer_uv` metadata was attached
    // without changing any vertex, edge, or loop; `boundary` already passed
    // `homology_passes` in `nassemble.rs`.
    let new_boundary = LeafBoundary::from_face_inputs(new_vertices, raw_faces)?;
    if total_seams_eliminated > 0 && !homology_passes(&new_boundary) {
        return None;
    }
    super::witness::event_by("r6", "seam_quotient_merged", total_seams_eliminated as u64);
    Some((new_boundary, raw_prov))
}

struct ClusterInputs<'a> {
    faces: &'a [super::nary::LeafFace],
    provenance: &'a [FaceProvenance],
    face_uvs: &'a FxHashMap<(usize, usize), [f64; 2]>,
    eligible_pairs: &'a FxHashSet<(usize, usize)>,
    global_vertex_face_count: &'a [usize],
}

/// Executes one Certified Face-Patch Transaction on an edge-connected cluster of
/// faces sharing `(src_leaf_idx, carrier_id, flip)`.
fn run_cluster_transaction(
    src_leaf_idx: usize,
    carrier_id: CarrierId,
    cluster: &[usize],
    inputs: &ClusterInputs<'_>,
) -> Option<(Vec<MergedFace>, usize)> {
    let ClusterInputs {
        faces,
        provenance,
        face_uvs,
        eligible_pairs,
        global_vertex_face_count,
    } = *inputs;
    let cluster_set: FxHashSet<usize> = cluster.iter().copied().collect();

    // Canonical vertex UV inside this cluster (verified consistent across canceled edges).
    let mut vertex_uv: FxHashMap<usize, [f64; 2]> = FxHashMap::default();
    let mut cluster_vertex_face_count: FxHashMap<usize, usize> = FxHashMap::default();
    let mut input_signed_area = 0.0_f64;
    let mut input_holes = 0usize;

    for &fi in cluster {
        let face = faces.get(fi)?;
        input_holes += face.holes().len();
        let mut seen: FxHashSet<usize> = FxHashSet::default();
        for lp in face.all_loops() {
            let mut uv_poly = Vec::with_capacity(lp.len());
            for &v in lp {
                let &uv = face_uvs.get(&(fi, v))?;
                vertex_uv.entry(v).or_insert(uv);
                uv_poly.push(uv);
                if seen.insert(v) {
                    *cluster_vertex_face_count.entry(v).or_insert(0) += 1;
                }
            }
            input_signed_area += signed_area_2d(&uv_poly);
        }
    }
    if !input_signed_area.is_finite() || input_signed_area.abs() <= 1.0e-12 {
        return None;
    }
    let outer_sign = if input_signed_area >= 0.0 { 1.0 } else { -1.0 };

    // Symmetric cancellation of eligible opposite virtual seam half-edges within this cluster.
    let mut dir_owner: FxHashMap<(usize, usize), usize> = FxHashMap::default();
    let mut all_dir_edges: Vec<(usize, usize)> = Vec::new();
    for &fi in cluster {
        for lp in faces.get(fi)?.all_loops() {
            for e in closed_pairs(lp) {
                dir_owner.insert(e, fi);
                all_dir_edges.push(e);
            }
        }
    }

    let mut canceled: FxHashSet<(usize, usize)> = FxHashSet::default();
    let mut seams_removed = 0usize;
    for &(a, b) in &all_dir_edges {
        let key = (a.min(b), a.max(b));
        if !eligible_pairs.contains(&key) {
            continue;
        }
        if let (Some(&fi), Some(&fj)) = (dir_owner.get(&(a, b)), dir_owner.get(&(b, a))) {
            if cluster_set.contains(&fi)
                && cluster_set.contains(&fj)
                && fi != fj
                && canceled.insert((a, b))
            {
                canceled.insert((b, a));
                seams_removed += 1;
            }
        }
    }
    if seams_removed == 0 {
        return None;
    }

    // Build surviving directed half-edge graph and enforce local manifoldness
    // (pinch-vertex guard: every surviving vertex must have out_deg == in_deg == 1).
    let mut next_edge: FxHashMap<usize, usize> = FxHashMap::default();
    let mut in_deg: FxHashMap<usize, usize> = FxHashMap::default();
    for &(a, b) in &all_dir_edges {
        if canceled.contains(&(a, b)) {
            continue;
        }
        if next_edge.insert(a, b).is_some() {
            // Pinch vertex (out_deg > 1): refuse to merge across this pinch conservatively.
            return None;
        }
        *in_deg.entry(b).or_insert(0) += 1;
    }
    if next_edge.is_empty() || next_edge.len() != in_deg.len() {
        return None;
    }
    for (&v, &deg) in &in_deg {
        if deg != 1 || !next_edge.contains_key(&v) {
            return None;
        }
    }

    // Walk unique disjoint simple cycles deterministically (sorted start vertices).
    let mut starts: Vec<usize> = next_edge.keys().copied().collect();
    starts.sort_unstable();
    let mut used: FxHashSet<usize> = FxHashSet::default();
    struct WalkedCycle {
        verts: Vec<usize>,
        uvs: Vec<[f64; 2]>,
        signed_area: f64,
    }
    let mut outers: Vec<WalkedCycle> = Vec::new();
    let mut inners: Vec<WalkedCycle> = Vec::new();

    for start in starts {
        if used.contains(&start) {
            continue;
        }
        let mut verts = Vec::new();
        let mut uvs = Vec::new();
        let mut cur = start;
        while used.insert(cur) {
            verts.push(cur);
            uvs.push(*vertex_uv.get(&cur)?);
            cur = *next_edge.get(&cur)?;
        }
        if cur != start || verts.len() < 3 {
            return None;
        }
        let area = signed_area_2d(&uvs);
        if !area.is_finite() || area.abs() <= 1.0e-12 {
            return None;
        }
        let cycle = WalkedCycle {
            verts,
            uvs,
            signed_area: area,
        };
        if area * outer_sign > 0.0 {
            outers.push(cycle);
        } else {
            inners.push(cycle);
        }
    }
    if outers.is_empty() {
        return None;
    }

    // Assign each hole cycle to the innermost outer cycle strictly containing it.
    let mut assigned_holes: Vec<Vec<usize>> = vec![Vec::new(); outers.len()];
    let outer_pt2s: Vec<Vec<Point2>> = outers
        .iter()
        .map(|o| o.uvs.iter().map(|&[x, y]| Point2::new(x, y)).collect())
        .collect();
    for (hi, hole) in inners.iter().enumerate() {
        let first_uv = hole.uvs.first()?;
        let rep = Point2::new(first_uv[0], first_uv[1]);
        let mut best_outer: Option<(f64, usize)> = None;
        for ((oi, outer), o_pts) in outers.iter().enumerate().zip(outer_pt2s.iter()) {
            if point_strictly_inside(rep, o_pts) == Some(true) {
                let o_area = outer.signed_area.abs();
                if best_outer.is_none_or(|(best_a, _)| o_area < best_a) {
                    best_outer = Some((o_area, oi));
                }
            }
        }
        let (_, oi) = best_outer?;
        assigned_holes.get_mut(oi)?.push(hi);
    }

    // Transaction Invariant 1: retained UV signed area invariance.
    let mut merged_signed_area = 0.0_f64;
    for (outer, hole_ids) in outers.iter().zip(assigned_holes.iter()) {
        merged_signed_area += outer.signed_area;
        for &hi in hole_ids {
            merged_signed_area += inners.get(hi)?.signed_area;
        }
    }
    let area_tol = 1.0e-5 * input_signed_area.abs().max(1.0);
    if (merged_signed_area - input_signed_area).abs() > area_tol {
        if std::env::var_os("LOOK_SEAM_QUOTIENT_TRACE").is_some() {
            eprintln!(
                "SEAM_QUOTIENT reject leaf={src_leaf_idx} carrier={} area mismatch {merged_signed_area} vs {input_signed_area}",
                carrier_id.0
            );
        }
        return None;
    }

    // Transaction Invariant 5: exact Euler accounting ΔV_drop - ΔE_canceled + Σ Δ(1 - h_f) == 0.
    // A vertex disappears from the shell iff it is absent from `next_edge` AND all
    // global faces referencing it belonged to `cluster`.
    let mut dropped_vertices = 0usize;
    for (&v, &c_count) in &cluster_vertex_face_count {
        if !next_edge.contains_key(&v) {
            let g_count = global_vertex_face_count
                .get(v)
                .copied()
                .unwrap_or(usize::MAX);
            if g_count != c_count {
                // External face still references a vertex whose edges in this cluster vanished!
                return None;
            }
            dropped_vertices += 1;
        }
    }
    let f_in = cluster.len() as i64;
    let h_in = input_holes as i64;
    let f_out = outers.len() as i64;
    let h_out = inners.len() as i64;
    let delta_chi_shell =
        -(dropped_vertices as i64) + (seams_removed as i64) + ((f_out - h_out) - (f_in - h_in));
    if delta_chi_shell != 0 {
        return None;
    }

    // Transaction Invariant 4: validate every emitted face in flat 2D carrier UV space
    // via certified `spade` CDT + `chi_face = 1 - h_face` + containment + boundary equality.
    let canonical_src_face = cluster
        .iter()
        .filter_map(|&fi| provenance.get(fi).map(FaceProvenance::source_face))
        .min()
        .unwrap_or(0);
    let mut emitted: Vec<MergedFace> = Vec::with_capacity(outers.len());
    for (outer, hole_ids) in outers.iter().zip(assigned_holes.iter()) {
        let hole_cycles: Vec<&WalkedCycle> = hole_ids
            .iter()
            .map(|&hi| inners.get(hi))
            .collect::<Option<Vec<_>>>()?;
        let hole_uv_slices: Vec<&[[f64; 2]]> =
            hole_cycles.iter().map(|c| c.uvs.as_slice()).collect();
        if let Err(exit) = triangulate_polygon_with_holes_2d(&outer.uvs, &hole_uv_slices) {
            if std::env::var_os("LOOK_SEAM_QUOTIENT_TRACE").is_some() {
                eprintln!(
                    "SEAM_QUOTIENT reject leaf={src_leaf_idx} carrier={} cluster={} cdt_exit={exit:?}",
                    carrier_id.0,
                    cluster.len()
                );
            }
            return None;
        }
        let holes: Vec<Vec<usize>> = hole_cycles.iter().map(|c| c.verts.clone()).collect();
        let hole_uvs: Vec<Vec<[f64; 2]>> = hole_cycles.iter().map(|c| c.uvs.clone()).collect();
        let hole_carriers = holes.iter().map(|h| assembled_carriers(h.len())).collect();
        emitted.push((
            LeafFaceInput {
                carriers: assembled_carriers(outer.verts.len()),
                loop_: outer.verts.clone(),
                holes,
                hole_carriers,
                net: None,
                outer_uv: outer.uvs.clone(),
                hole_uvs,
                carrier_id: Some(carrier_id),
                span_uv_domain: None,
            },
            FaceProvenance::new(0, src_leaf_idx, canonical_src_face),
        ));
    }

    Some((emitted, seams_removed))
}

/// Recovers global carrier `(u, v)` coordinates for every vertex of every
/// assembled face in `group_faces`.
fn recover_group_uvs(
    src_leaf: &LeafSolid,
    src_leaf_idx: usize,
    vertices: &[[f64; 3]],
    faces: &[super::nary::LeafFace],
    provenance: &[FaceProvenance],
    group_faces: &[usize],
    uv_samples: &UvSampleMap,
) -> Option<FxHashMap<(usize, usize), [f64; 2]>> {
    let src_boundary = src_leaf.boundary();
    let src_verts = src_boundary.vertices();
    let mut out: FxHashMap<(usize, usize), [f64; 2]> = FxHashMap::default();

    for &fi in group_faces {
        let face = faces.get(fi)?;
        let src_face_idx = provenance.get(fi)?.source_face();
        let src_face = src_boundary.faces().get(src_face_idx as usize)?;
        let projection = src_face.span_uv_domain()?;
        match projection {
            CarrierProjection::PlanarFrame { origin, e1, e2 } => {
                for lp in face.all_loops() {
                    for &vi in lp {
                        if out.contains_key(&(fi, vi)) {
                            continue;
                        }
                        let p = *vertices.get(vi)?;
                        let d = [p[0] - origin[0], p[1] - origin[1], p[2] - origin[2]];
                        let u = d[0] * e1[0] + d[1] * e1[1] + d[2] * e1[2];
                        let v = d[0] * e2[0] + d[1] * e2[1] + d[2] * e2[2];
                        if !(u.is_finite() && v.is_finite()) {
                            return None;
                        }
                        out.insert((fi, vi), [u, v]);
                    }
                }
            }
            CarrierProjection::SpanUv {
                lo: dom_lo,
                hi: dom_hi,
            } => {
                let src_loop = src_face.outer_loop();
                let src_loop_uv: Option<&[[f64; 2]]> = src_face.net().map(|n| n.loop_uv());
                let samples = uv_samples
                    .get(&(src_leaf_idx, src_face_idx))
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let mut exact_samples: FxHashMap<[u64; 3], [f64; 2]> =
                    FxHashMap::with_capacity_and_hasher(samples.len(), Default::default());
                for &(sp, uv) in samples {
                    exact_samples
                        .entry([sp[0].to_bits(), sp[1].to_bits(), sp[2].to_bits()])
                        .or_insert(uv);
                }
                if let Some(loop_uv) = src_loop_uv {
                    for (&sv, &uv) in src_loop.iter().zip(loop_uv.iter()) {
                        if let Some(&sp) = src_verts.get(sv) {
                            exact_samples
                                .entry([sp[0].to_bits(), sp[1].to_bits(), sp[2].to_bits()])
                                .or_insert(uv);
                        }
                    }
                }

                for lp in face.all_loops() {
                    for &vi in lp {
                        if out.contains_key(&(fi, vi)) {
                            continue;
                        }
                        let p = *vertices.get(vi)?;
                        let local_uv = if let Some(&uv) =
                            exact_samples.get(&[p[0].to_bits(), p[1].to_bits(), p[2].to_bits()])
                        {
                            uv
                        } else {
                            let scale = 1.0 + p[0].abs().max(p[1].abs()).max(p[2].abs());
                            let tol = 1.0e-4 * scale;
                            let mut best: Option<(f64, [f64; 2])> = None;

                            // 1. Check recorded R3 fragment UVs.
                            for &(sp, uv) in samples {
                                let d = dist3(sp, p);
                                if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                                    best = Some((d, uv));
                                }
                            }
                            // 2. Check authored source-face corner UVs.
                            if let Some(loop_uv) = src_loop_uv {
                                for (&sv, &uv) in src_loop.iter().zip(loop_uv.iter()) {
                                    let Some(&sp) = src_verts.get(sv) else {
                                        continue;
                                    };
                                    let d = dist3(sp, p);
                                    if d <= tol && best.is_none_or(|(bd, _)| d < bd) {
                                        best = Some((d, uv));
                                    }
                                }
                            }
                            best?.1
                        };
                        if !(local_uv[0].is_finite() && local_uv[1].is_finite()) {
                            return None;
                        }
                        let xi = local_uv[0].clamp(0.0, 1.0);
                        let eta = local_uv[1].clamp(0.0, 1.0);
                        let global_uv = [
                            dom_lo[0] + xi * (dom_hi[0] - dom_lo[0]),
                            dom_lo[1] + eta * (dom_hi[1] - dom_lo[1]),
                        ];
                        if !(global_uv[0].is_finite() && global_uv[1].is_finite()) {
                            return None;
                        }
                        out.insert((fi, vi), global_uv);
                    }
                }
            }
        }
    }
    Some(out)
}

fn signed_area_2d(poly: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0_f64;
    for (a, b) in closed_pairs(poly) {
        sum += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * sum
}

fn dist2d(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}
