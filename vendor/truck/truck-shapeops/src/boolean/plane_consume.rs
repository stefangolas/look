//! Straight-plane consumers. On by default since 2026-11-21 (809/815 F1
//! members, known-answer set 0 wrong); `LOOK_OVERLAY=0` turns them off.
//!
//! Region outlines are geometric cuts. Authored fan diagonals are only chart
//! seams: their intersections subdivide an outline, but never become cuts.
//! The registry is built before any consumer reads it. All numerical decisions
//! in this first consumer are FloatDecided; the normal construction gates remain.

use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The per-plane overlay switch, read by every gate: on unless
/// `LOOK_OVERLAY=0`.
pub(super) fn overlay_on() -> bool {
    std::env::var("LOOK_OVERLAY").as_deref() != Ok("0")
}

use super::float_cover::{affine_chart_uv, FaceArc};
use super::identity_table::{IdentityTable, CROSSING_CLASS_BASE};
use super::nary::LeafSolid;
use super::plane_overlay::{self, Name};
use truck_epistemics::P2Grade;

type Face = (usize, u32);
type Edge = (usize, usize, usize);
type Point = [f64; 3];
/// "On" (one point) in the consumer: the identity band at the points
/// compared.
fn on(points: &[Point]) -> f64 {
    super::incidence::exact_at(points)
}

#[derive(Clone, Debug)]
struct Node {
    id: u64,
    point: Point,
    grade: P2Grade,
}

#[derive(Clone, Debug)]
struct GroupNodes {
    nodes: Vec<Node>,
    by_x: Vec<(f64, usize)>,
}

impl GroupNodes {
    fn from_nodes(nodes: Vec<Node>) -> Self {
        let mut by_x: Vec<(f64, usize)> = nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.point[0], i))
            .collect();
        by_x.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        Self { nodes, by_x }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    pub(super) faces: BTreeSet<Face>,
    boundary: BTreeSet<Edge>,
    nodes: BTreeMap<Face, Arc<GroupNodes>>,
    /// One ordered split list per region-boundary support: every resolved
    /// point lying strictly inside that authored edge. Every face carrying
    /// the edge must name those points, not only the group's own faces.
    supports: BTreeMap<Edge, Vec<(u64, Point)>>,
    /// The curve parameter (from `lo` to `hi`) of each point on a CURVED
    /// support (LOOK_OVERLAY_CURVED): both faces of an authored edge restrict
    /// to one curve with one parameterization (invariant E1), so this names
    /// the point's uv on every face of the edge by construction.
    support_params: BTreeMap<(Edge, u64), f64>,
    /// Every unambiguous crossing identity of the plan, one model point each,
    /// sorted by X coordinate so endpoint lookup is O(log C).
    crossings: Vec<(u64, Point)>,
}

/// A finite model-space gap. Non-finite input never passes a tolerance test.
fn gap(a: Point, b: Point) -> f64 {
    let distance = (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2]);
    if distance.is_finite() {
        distance
    } else {
        f64::INFINITY
    }
}

/// Moves every authored vertex of a two-leaf-or-more plane group into the
/// shared identity namespace, in the caller's one class map. An imprint may
/// carry such a vertex onto another leaf's face, where I-ID admits only the
/// hosting leaf's own ids and shared ids. Coordinates and grades are unchanged.
pub(super) fn promote_group_vertices(
    leaves: &[LeafSolid],
    ids: &mut BTreeMap<(usize, usize), u64>,
) {
    for faces in plane_overlay::multi_leaf_group_faces(leaves) {
        for (leaf, face) in faces {
            let Some(face_data) = leaves
                .get(leaf)
                .and_then(|l| l.boundary().faces().get(face as usize))
            else {
                continue;
            };
            for &vertex in face_data.loop_() {
                let key = (leaf, vertex);
                let Some(&id) = ids.get(&key) else {
                    continue;
                };
                if !super::nassemble::is_shared_identity(id) {
                    ids.insert(key, 0x7600_0000_0000_0000 | id);
                }
            }
        }
    }
}

impl Plan {
    pub(super) fn chart_uv(
        &self,
        owned: &super::realization::Realizations,
        leaves: &[LeafSolid],
        face: Face,
        id: u64,
        point: Point,
    ) -> Option<[f64; 2]> {
        owned
            .uv(id, face)
            .or_else(|| affine_chart_uv(leaves, face, point))
    }

    pub(super) fn build(leaves: &[LeafSolid], table: &mut IdentityTable) -> Self {
        let overlay = plane_overlay::build_with(leaves, Some(&table.vertex_ids));
        let mut result = Self::default();
        let mut group_entries: Vec<(Vec<Face>, Vec<Node>)> = Vec::new();
        let mut resolved_aliases = FxHashMap::<u64, (u64, Point)>::default();
        // Reuse the cached incidence table on first curved-support lookup.
        let mut incidence: Option<Arc<super::incidence::Incidence>> = None;
        for group in overlay.groups {
            if group.refused.is_some()
                || group
                    .regions
                    .iter()
                    .map(|r| r.leaf)
                    .collect::<FxHashSet<_>>()
                    .len()
                    < 2
            {
                continue;
            }
            let faces: BTreeSet<_> = group
                .regions
                .iter()
                .flat_map(|r| r.faces.iter().copied())
                .collect();
            let mut points = Vec::<Node>::new();
            let mut point_ids: FxHashSet<u64> = FxHashSet::default();
            // The table's group vertices are already in the shared namespace
            // (promote_group_vertices), so the plan and the whole-face cells
            // name one identity.
            for &(leaf, face) in &faces {
                let Some(face_data) = leaves
                    .get(leaf)
                    .and_then(|l| l.boundary().faces().get(face as usize))
                else {
                    continue;
                };
                for &vertex in face_data.loop_() {
                    let key = (leaf, vertex);
                    let (Some(&id), Some(&pt), Some(grade)) = (
                        table.vertex_ids.get(&key),
                        table.vertex_points.get(&key),
                        table.vertex_grades.get(&key),
                    ) else {
                        continue;
                    };
                    if point_ids.insert(id) {
                        points.push(Node {
                            id,
                            point: pt,
                            grade: grade.clone(),
                        });
                    }
                }
            }
            let lift = |p: [f64; 2]| -> Point {
                [
                    group.origin[0] + p[0] * group.e1[0] + p[1] * group.e2[0],
                    group.origin[1] + p[0] * group.e1[1] + p[1] * group.e2[1],
                    group.origin[2] + p[0] * group.e1[2] + p[1] * group.e2[2],
                ]
            };
            // Spatial hash over `points` with cell >= max `on(&[p, q])` in the
            // group so any point within `on(&[node.point, p])` lies in the
            // 3x3x3 neighborhood.
            let grid_cell = (super::incidence::same_point_cell(points.iter().map(|n| &n.point))
                * 2.0)
                .max(1.0e-12); // H-3: non-zero spatial hash cell floor
            let cell_of = |p: Point| -> [i64; 3] {
                [
                    (p[0] / grid_cell).floor() as i64,
                    (p[1] / grid_cell).floor() as i64,
                    (p[2] / grid_cell).floor() as i64,
                ]
            };
            let mut point_grid: FxHashMap<[i64; 3], Vec<usize>> =
                FxHashMap::with_capacity_and_hasher(points.len() * 2, Default::default());
            for (idx, node) in points.iter().enumerate() {
                point_grid.entry(cell_of(node.point)).or_default().push(idx);
            }
            let has_near_point =
                |point_grid: &FxHashMap<[i64; 3], Vec<usize>>, points: &[Node], p: Point| -> bool {
                    let c = cell_of(p);
                    for dx in -1..=1 {
                        for dy in -1..=1 {
                            for dz in -1..=1 {
                                if let Some(bucket) =
                                    point_grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz])
                                {
                                    for &idx in bucket {
                                        let Some(node) = points.get(idx) else {
                                            continue;
                                        };
                                        let q = node.point;
                                        if gap(q, p) <= on(&[q, p]) {
                                            return true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                };
            for class in &group.classes {
                if class
                    .members
                    .iter()
                    .any(|n| matches!(n, Name::Crossing { .. } | Name::Sample { .. }))
                {
                    let p = lift(class.point);
                    if !has_near_point(&point_grid, &points, p) {
                        let idx = points.len();
                        point_ids.insert(class.id);
                        point_grid.entry(cell_of(p)).or_default().push(idx);
                        points.push(Node {
                            id: class.id,
                            point: p,
                            grade: P2Grade::FloatDecided,
                        });
                    }
                }
            }
            // Outline/chart-seam crossings are computed once per support pair.
            // A seam shared by two authored faces receives one node, so both
            // restrictions of the imprint end at the same point and identity.
            let mut edges = BTreeMap::<Edge, ([f64; 2], [f64; 2])>::new();
            for &(leaf, face) in &faces {
                let Some(leaf_solid) = leaves.get(leaf) else {
                    continue;
                };
                let boundary = leaf_solid.boundary();
                let Some(face_data) = boundary.faces().get(face as usize) else {
                    continue;
                };
                let ring = face_data.loop_();
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let (a, b) = (a.min(b), a.max(b));
                    let (Some(&va), Some(&vb)) =
                        (boundary.vertices().get(a), boundary.vertices().get(b))
                    else {
                        continue;
                    };
                    edges
                        .entry((leaf, a, b))
                        .or_insert_with(|| (group.project(va), group.project(vb)));
                }
            }
            // A curved support's chord is not the edge (audit 2026-11-22 item
            // 7): its crossings with other leaves' sides are the overlay's
            // piece crossings, already nodes from the group classes.
            let mut piece_count = BTreeMap::<(Edge, (usize, u32)), usize>::new();
            for side in group.regions.iter().flat_map(|region| region.sides.iter()) {
                *piece_count.entry((side.edge, side.face)).or_default() += 1;
            }
            let curved_edges: std::collections::HashSet<Edge> = piece_count
                .into_iter()
                .filter(|(_, count)| *count > 1)
                .map(|((edge, _), _)| edge)
                .collect();
            // Index straight edges by 2D X-interval with prefix max X1 so
            // side x edge crossing search is O((S + E) log E + K) instead of O(S * E).
            type StraightEdgeEntry = (Edge, [f64; 2], [f64; 2], [f64; 4]);
            let straight_edges: Vec<StraightEdgeEntry> = edges
                .into_iter()
                .filter(|(edge, _)| !curved_edges.contains(edge))
                .map(|(edge, (a, b))| {
                    let bb = [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[0].max(b[0]),
                        a[1].max(b[1]),
                    ];
                    (edge, a, b, bb)
                })
                .collect();
            let mut edge_sweep: Vec<(f64, f64, f64, usize)> = straight_edges
                .iter()
                .enumerate()
                .map(|(i, (_, _, _, bb))| (bb[0], bb[2], bb[2], i))
                .collect();
            edge_sweep.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.3.cmp(&y.3)));
            let mut run_max = f64::NEG_INFINITY;
            for entry in &mut edge_sweep {
                run_max = run_max.max(entry.1);
                entry.2 = run_max;
            }
            let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
            let mut edge_hits: Vec<usize> = Vec::new();
            for region in &group.regions {
                for side in &region.sides {
                    result.boundary.insert(side.edge);
                    let r = [side.b[0] - side.a[0], side.b[1] - side.a[1]];
                    let sx0 = side.a[0].min(side.b[0]);
                    let sy0 = side.a[1].min(side.b[1]);
                    let sx1 = side.a[0].max(side.b[0]);
                    let sy1 = side.a[1].max(side.b[1]);
                    let hi = edge_sweep.partition_point(|e| e.0 <= sx1);
                    edge_hits.clear();
                    for j in (0..hi).rev() {
                        let Some(&(_, ex1, pmax, idx)) = edge_sweep.get(j) else {
                            break;
                        };
                        if pmax < sx0 {
                            break;
                        }
                        if ex1 < sx0 {
                            continue;
                        }
                        let Some(&(edge, _, _, bb)) = straight_edges.get(idx) else {
                            continue;
                        };
                        if edge.0 != region.leaf && sy0 <= bb[3] && bb[1] <= sy1 {
                            edge_hits.push(idx);
                        }
                    }
                    edge_hits.sort_unstable();
                    for &idx in &edge_hits {
                        let Some(&(edge, a, b, _)) = straight_edges.get(idx) else {
                            continue;
                        };
                        let s = [b[0] - a[0], b[1] - a[1]];
                        let w = [a[0] - side.a[0], a[1] - side.a[1]];
                        let d = cross(r, s);
                        if d.abs() <= 1e-12 * r[0].hypot(r[1]) * s[0].hypot(s[1]) {
                            continue;
                        }
                        let t = cross(w, s) / d;
                        let u = cross(w, r) / d;
                        if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) {
                            continue;
                        }
                        let p = [side.a[0] + t * r[0], side.a[1] + t * r[1]];
                        let model = lift(p);
                        if has_near_point(&point_grid, &points, model) {
                            continue;
                        }
                        let id = plane_overlay::crossing_id(Name::Crossing {
                            first: side.edge.min(edge),
                            second: side.edge.max(edge),
                            at: [p[0].to_bits(), p[1].to_bits()],
                        });
                        if !point_ids.insert(id) {
                            continue;
                        }
                        let p_idx = points.len();
                        point_grid.entry(cell_of(model)).or_default().push(p_idx);
                        points.push(Node {
                            id,
                            point: model,
                            grade: P2Grade::FloatDecided,
                        });
                    }
                }
            }
            // Existing seed identities have priority at genuine crossings.
            // At authored vertices, rename every reference of the seed class
            // together; the authored point remains the canonical position.
            // A crossing near a trace seed takes the seed's identity instead of
            // minting a second point: the trace ends a curve a few microns
            // short of the exact in-plane crossing (corner_fl m009: 7e-3 mm),
            // and two ids on one point leave the faces subdivided differently.
            let mut models_by_x: Vec<(f64, u64, Point)> = Vec::with_capacity(table.models.len());
            let mut first_model_by_id: std::collections::HashMap<u64, Point> =
                std::collections::HashMap::new();
            for (seed, &p) in &table.models {
                let Some(&id) = table.ids.get(seed) else {
                    continue;
                };
                first_model_by_id.entry(id).or_insert(p);
                models_by_x.push((p[0], id, p));
            }
            models_by_x.sort_by(|a, b| a.0.total_cmp(&b.0));
            let seed_join_trace = crate::boolean::diag::on("LOOK_SEED_JOIN_TRACE");
            let mut aliases = BTreeMap::new();
            for node in &mut points {
                let tol_x = super::incidence::BroadPhasePad::from_band_and_arith(
                    on(&[node.point]) * 2.0,
                    super::incidence::ArithmeticBound::of_coords(&[node.point]),
                )
                .as_f64();
                let lo_i = models_by_x.partition_point(|m| m.0 < node.point[0] - tol_x);
                let mut seeds: BTreeSet<u64> = BTreeSet::new();
                for &(mx, sid, mp) in models_by_x.get(lo_i..).unwrap_or(&[]) {
                    if mx > node.point[0] + tol_x {
                        break;
                    }
                    if gap(mp, node.point) <= on(&[mp, node.point]) {
                        seeds.insert(sid);
                    }
                }
                if seeds.len() == 1 {
                    if let Some(&old) = seeds.first() {
                        if node.id & 0xff00_0000_0000_0000 == CROSSING_CLASS_BASE {
                            if let Some(&p) = first_model_by_id.get(&old) {
                                node.id = old;
                                node.point = p;
                                node.grade = P2Grade::FloatDecided;
                            }
                        } else {
                            aliases.insert(old, (node.id, node.point));
                        }
                    }
                    continue;
                }
                if !seeds.is_empty() || node.id & 0xff00_0000_0000_0000 != CROSSING_CLASS_BASE {
                    continue;
                }
                let seed_join = super::incidence::exact_at(&[node.point]).max(on(&[node.point]));
                let lo_j = models_by_x.partition_point(|m| m.0 < node.point[0] - seed_join);
                let mut near: BTreeMap<u64, [f64; 3]> = BTreeMap::new();
                for &(mx, sid, mp) in models_by_x.get(lo_j..).unwrap_or(&[]) {
                    if mx > node.point[0] + seed_join {
                        break;
                    }
                    if gap(mp, node.point) <= seed_join {
                        near.insert(sid, mp);
                    }
                }
                let single_near = if near.len() == 1 {
                    near.iter().next().map(|(&id, &p)| (id, p))
                } else {
                    None
                };
                if let Some((id, p)) = single_near {
                    node.id = id;
                    node.point = p;
                    node.grade = P2Grade::FloatDecided;
                    super::witness::event("cover", "overlay_seed_join");
                } else {
                    if seed_join_trace && !near.is_empty() {
                        eprintln!(
                            "SEEDJOIN ambiguous node {:#x} at {:?}: {:?}",
                            node.id,
                            node.point,
                            near.iter()
                                .map(|(id, p)| (format!("{id:#x}"), gap(*p, node.point)))
                                .collect::<Vec<_>>()
                        );
                    }
                    super::witness::event("cover", "overlay_seed_join_ambiguous");
                }
            }
            let mut seen = BTreeSet::new();
            points.retain(|node| seen.insert(node.id));
            for (seed, id) in &mut table.ids {
                if let Some(&(new, model)) = aliases.get(id) {
                    resolved_aliases.insert(*id, (new, model));
                    *id = new;
                    table.models.insert(*seed, model);
                }
            }
            // The support subdivision: every resolved point strictly inside a
            // region-boundary edge splits that authored edge on every face
            // carrying it, not only on the group's own faces.
            // A curve sample is the overlay's own discretisation of a curved
            // side, not an event: it never splits the authored edge on the
            // faces sharing it (spiking every sample onto the band left
            // hundreds of 1e-6 spikes per face, one crossing a trace that hugs
            // the rim: hypercar body 0:745). `LOOK_SAMPLE_SUPPORTS=1` = old.
            let sample_only: std::collections::HashSet<u64> =
                if crate::boolean::diag::on("LOOK_SAMPLE_SUPPORTS") {
                    std::collections::HashSet::new()
                } else {
                    group
                        .classes
                        .iter()
                        .filter(|class| {
                            class
                                .members
                                .iter()
                                .all(|member| matches!(member, Name::Sample { .. }))
                        })
                        .map(|class| class.id)
                        .collect()
                };
            let mut support_edges = BTreeSet::new();
            let mut sides_by_edge: std::collections::HashMap<Edge, Vec<&plane_overlay::Side>> =
                std::collections::HashMap::new();
            for region in &group.regions {
                for side in &region.sides {
                    support_edges.insert(side.edge);
                    sides_by_edge.entry(side.edge).or_default().push(side);
                }
            }
            // Seeds are another producer of support points. Keep their table
            // identities and canonical coordinates, without merging or moving
            // them. Both the border and imprint must consume these points.
            let seed_nodes: BTreeMap<u64, Point> = table
                .models
                .iter()
                .filter_map(|(seed, point)| table.ids.get(seed).map(|&id| (id, *point)))
                .collect();
            let seed_ids_set: std::collections::HashSet<u64> = seed_nodes.keys().copied().collect();
            let all_candidates: Vec<(u64, Point)> = points
                .iter()
                .filter(|node| !sample_only.contains(&node.id))
                .map(|node| (node.id, node.point))
                .chain(seed_nodes.iter().map(|(&id, &point)| (id, point)))
                .collect();
            let mut cand_by_x: Vec<(f64, usize)> = all_candidates
                .iter()
                .enumerate()
                .map(|(idx, &(_, pt))| (pt[0], idx))
                .collect();
            cand_by_x.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let mut cand_hits: Vec<usize> = Vec::new();
            let mut support_seeds = BTreeMap::new();
            let mut moved = BTreeMap::<u64, Point>::new();
            for edge in support_edges {
                let (leaf_index, lo, hi) = edge;
                let Some(leaf) = leaves.get(leaf_index) else {
                    continue;
                };
                let vertices = leaf.boundary().vertices();
                let (Some(a), Some(b)) = (vertices.get(lo), vertices.get(hi)) else {
                    continue;
                };
                let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let length = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
                if length.is_nan() || length <= 0.0 {
                    continue;
                }
                let mut list: Vec<(f64, u64, Point)> = Vec::new();
                // A curved support (LOOK_OVERLAY_CURVED) is its sampled pieces,
                // never its chord: a point on the chord of a curved cap rim is
                // off the curve by the sag (hypercar body 0.55 mm and 14 mm),
                // and spiking it onto the band sharing the rim left it unmapped.
                // The pieces of one face, ordered from `lo` to `hi`.
                let pieces: Vec<([f64; 2], [f64; 2])> = {
                    let mut chosen: Option<((usize, u32), bool)> = None;
                    let mut out = Vec::new();
                    if let Some(edge_sides) = sides_by_edge.get(&edge) {
                        for &side in edge_sides {
                            if chosen.is_some_and(|(face, _)| face != side.face) {
                                continue;
                            }
                            chosen = Some((side.face, side.from == lo));
                            out.push(if side.from == lo {
                                (side.a, side.b)
                            } else {
                                (side.b, side.a)
                            });
                        }
                    }
                    // Pushed in loop order: from `hi` when the face runs hi -> lo.
                    if chosen.is_some_and(|(_, forward)| !forward) {
                        out.reverse();
                    }
                    out
                };
                let curved = pieces.len() > 1;
                let default_curve = !curved && pieces.len() == 1;
                let curve = if curved || default_curve {
                    incidence
                        .get_or_insert_with(|| super::incidence::Incidence::cached(leaves))
                        .edge(super::incidence::EdgeKey::new(leaf_index, lo, hi))
                        .filter(|curve| !curve.is_straight())
                        .cloned()
                } else {
                    None
                };
                // Filter candidates by padded 3D AABB of the edge/curve via
                // X-sorted binary search; preserve original candidate order.
                let edge_box: Option<([f64; 3], [f64; 3])> = if let Some(curve) = &curve {
                    curve.certified_box().map(|(lo3, hi3)| {
                        let curve_tol = if curved {
                            super::incidence::coplanar_curve_tol(&[lo3, hi3])
                        } else {
                            0.0
                        };
                        let pad = super::incidence::BroadPhasePad::from_band_and_arith(
                            2.0 * on(&[lo3, hi3]) + curve_tol,
                            super::incidence::ArithmeticBound::of_coords(&[lo3, hi3]),
                        )
                        .as_f64();
                        (
                            [lo3[0] - pad, lo3[1] - pad, lo3[2] - pad],
                            [hi3[0] + pad, hi3[1] + pad, hi3[2] + pad],
                        )
                    })
                } else if curved {
                    let mut lo3 = [f64::INFINITY; 3];
                    let mut hi3 = [f64::NEG_INFINITY; 3];
                    for &(p0, p1) in &pieces {
                        for q in [lift(p0), lift(p1)] {
                            lo3 = [lo3[0].min(q[0]), lo3[1].min(q[1]), lo3[2].min(q[2])];
                            hi3 = [hi3[0].max(q[0]), hi3[1].max(q[1]), hi3[2].max(q[2])];
                        }
                    }
                    let pad = super::incidence::BroadPhasePad::from_band_and_arith(
                        2.0 * on(&[lo3, hi3]) + super::incidence::coplanar_curve_tol(&[lo3, hi3]),
                        super::incidence::ArithmeticBound::of_coords(&[lo3, hi3]),
                    )
                    .as_f64();
                    Some((
                        [lo3[0] - pad, lo3[1] - pad, lo3[2] - pad],
                        [hi3[0] + pad, hi3[1] + pad, hi3[2] + pad],
                    ))
                } else {
                    let lo3 = [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2])];
                    let hi3 = [a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])];
                    let pad = super::incidence::BroadPhasePad::from_band_and_arith(
                        2.0 * on(&[*a, *b]),
                        super::incidence::ArithmeticBound::of_coords(&[*a, *b]),
                    )
                    .as_f64();
                    Some((
                        [lo3[0] - pad, lo3[1] - pad, lo3[2] - pad],
                        [hi3[0] + pad, hi3[1] + pad, hi3[2] + pad],
                    ))
                };
                cand_hits.clear();
                if let Some((elo, ehi)) = edge_box {
                    let lo_i = cand_by_x.partition_point(|c| c.0 < elo[0]);
                    for &(cx, cidx) in cand_by_x.get(lo_i..).unwrap_or(&[]) {
                        if cx > ehi[0] {
                            break;
                        }
                        let Some(&(_, pt)) = all_candidates.get(cidx) else {
                            continue;
                        };
                        if pt[1] >= elo[1] && pt[1] <= ehi[1] && pt[2] >= elo[2] && pt[2] <= ehi[2]
                        {
                            cand_hits.push(cidx);
                        }
                    }
                    cand_hits.sort_unstable();
                } else {
                    cand_hits.extend(0..all_candidates.len());
                }
                for &cidx in &cand_hits {
                    let Some(&(id, point)) = all_candidates.get(cidx) else {
                        continue;
                    };
                    if let Some(curve) = &curve {
                        let projection = curve.project(point);
                        let admit = if curved {
                            on(&[point]) + super::incidence::coplanar_curve_tol(&[point])
                        } else {
                            on(&[point])
                        };
                        if projection.gap > admit {
                            continue;
                        }
                        let t = projection.t;
                        if !(1.0e-9..=1.0 - 1.0e-9).contains(&t) {
                            continue;
                        }
                        // Seeds keep their table coordinates (they are
                        // shared with traces); only overlay nodes move.
                        let is_seed = seed_ids_set.contains(&id);
                        let on_curve = if is_seed || !curved {
                            point
                        } else {
                            projection.point
                        };
                        super::witness::event("cover", "overlay_curved_exact"); // @witness(cover.overlay_curved_exact)
                        if gap(on_curve, point) > on(&[on_curve, point]) {
                            moved.insert(id, on_curve);
                        }
                        list.push((t, id, on_curve));
                        result.support_params.insert((edge, id), t);
                        if is_seed {
                            support_seeds.insert(id, on_curve);
                        }
                        continue;
                    }
                    let t = if curved {
                        let q = group.project(point);
                        let mut best = (f64::INFINITY, 0.0);
                        let count = pieces.len() as f64;
                        for (piece, (p0, p1)) in pieces.iter().enumerate() {
                            let d = [p1[0] - p0[0], p1[1] - p0[1]];
                            let dd = d[0] * d[0] + d[1] * d[1];
                            let s = if dd > 0.0 {
                                (((q[0] - p0[0]) * d[0] + (q[1] - p0[1]) * d[1]) / dd)
                                    .clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let foot = lift([p0[0] + s * d[0], p0[1] + s * d[1]]);
                            let g = gap(foot, point);
                            // Samples are uniform in the curve parameter.
                            if g < best.0 {
                                best = (g, (piece as f64 + s) / count);
                            }
                        }
                        // Pieces on curved arcs are chords within coplanar_curve_tol of the curve.
                        let admit_best = if curved {
                            on(&[point]) + super::incidence::coplanar_curve_tol(&[point])
                        } else {
                            on(&[point])
                        };
                        if best.0 > admit_best {
                            continue;
                        }
                        best.1
                    } else {
                        let ap = [point[0] - a[0], point[1] - a[1], point[2] - a[2]];
                        let t = (ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / length;
                        let foot = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
                        if gap(foot, point) > on(&[foot, point]) {
                            continue;
                        }
                        t
                    };
                    if !(1.0e-9..=1.0 - 1.0e-9).contains(&t) {
                        continue;
                    }
                    list.push((t, id, point));
                    if curved {
                        result.support_params.insert((edge, id), t);
                    }
                    if seed_ids_set.contains(&id) {
                        support_seeds.insert(id, point);
                    }
                }
                if list.is_empty() {
                    continue;
                }
                list.sort_by(|x, y| x.0.total_cmp(&y.0));
                list.dedup_by_key(|x| x.1);
                result
                    .supports
                    .entry(edge)
                    .or_default()
                    .extend(list.into_iter().map(|(_, id, p)| (id, p)));
            }
            // Every copy of a moved identity takes the curve point: the
            // group's nodes and every support list that names it.
            if !moved.is_empty() {
                super::witness::event_by("cover", "overlay_curved_moved", moved.len() as u64); // @witness(cover.overlay_curved_moved)
                for node in &mut points {
                    if let Some(&p) = moved.get(&node.id) {
                        node.point = p;
                    }
                }
                for list in result.supports.values_mut() {
                    for (id, p) in list.iter_mut() {
                        if let Some(&q) = moved.get(id) {
                            *p = q;
                        }
                    }
                }
            }
            let mut seen: BTreeSet<_> = points.iter().map(|node| node.id).collect();
            for (id, point) in support_seeds {
                if seen.insert(id) {
                    points.push(Node {
                        id,
                        point,
                        grade: P2Grade::FloatDecided,
                    });
                }
            }
            super::witness::event_by(
                "cover",
                "overlay_float_nodes",
                points
                    .iter()
                    .filter(|p| matches!(p.grade, P2Grade::FloatDecided))
                    .count() as u64,
            ); // @witness(cover.overlay_float_nodes)
            let mut face_list = Vec::with_capacity(faces.len());
            for face in faces {
                result.faces.insert(face);
                face_list.push(face);
            }
            group_entries.push((face_list, points));
        }
        // A seed shared by several plane groups can be resolved to an authored
        // vertex in a later group. Normalize earlier references once per group
        // before any consumer sees the plan, so group iteration cannot retain stale ids.
        let resolve = |id: &mut u64, point: &mut Point| {
            for _ in 0..resolved_aliases.len() {
                let Some(&(next, model)) = resolved_aliases.get(id) else {
                    break;
                };
                if next == *id {
                    break;
                }
                *id = next;
                *point = model;
            }
        };
        let mut crossing_points: FxHashMap<u64, Point> = FxHashMap::default();
        let mut conflicted: FxHashSet<u64> = FxHashSet::default();
        for (face_list, mut nodes) in group_entries {
            if !resolved_aliases.is_empty() {
                let mut seen = FxHashSet::default();
                for node in nodes.iter_mut() {
                    resolve(&mut node.id, &mut node.point);
                }
                nodes.retain(|node| seen.insert(node.id));
            }
            for node in &nodes {
                if node.id & 0xff00_0000_0000_0000 != CROSSING_CLASS_BASE {
                    continue;
                }
                match crossing_points.get(&node.id) {
                    Some(&existing) if gap(existing, node.point) > on(&[existing, node.point]) => {
                        conflicted.insert(node.id);
                    }
                    _ => {
                        crossing_points.entry(node.id).or_insert(node.point);
                    }
                }
            }
            let shared = Arc::new(GroupNodes::from_nodes(nodes));
            for face in face_list {
                result.nodes.insert(face, Arc::clone(&shared));
            }
        }
        let mut params = std::mem::take(&mut result.support_params);
        for (edge, list) in result.supports.iter_mut() {
            for (id, point) in list.iter_mut() {
                let old = *id;
                resolve(id, point);
                if *id != old {
                    if let Some(t) = params.remove(&(*edge, old)) {
                        params.insert((*edge, *id), t);
                    }
                }
            }
            let mut seen = FxHashSet::default();
            list.retain(|(id, _)| seen.insert(*id));
        }
        result.support_params = params;
        let mut crossings: Vec<(u64, Point)> = crossing_points
            .into_iter()
            .filter(|(id, _)| !conflicted.contains(id))
            .collect();
        crossings.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]).then(a.0.cmp(&b.0)));
        result.crossings = crossings;
        result
    }

    pub(super) fn support_nodes(&self) -> &BTreeMap<Edge, Vec<(u64, Point)>> {
        &self.supports
    }

    pub(super) fn boundary_side(&self, guest: Face, a: usize, b: usize) -> bool {
        !self.faces.contains(&guest) || self.boundary.contains(&(guest.0, a.min(b), a.max(b)))
    }

    pub(super) fn lookup(
        &self,
        owned: &super::realization::Realizations,
        leaves: &[LeafSolid],
        host: Face,
        point: Point,
    ) -> Option<(u64, [f64; 2], Point)> {
        let group = self.nodes.get(&host)?;
        let tol_x = super::incidence::BroadPhasePad::from_band_and_arith(
            on(&[point]) * 2.0,
            super::incidence::ArithmeticBound::of_coords(&[point]),
        )
        .as_f64();
        let lo = group.by_x.partition_point(|&(x, _)| x < point[0] - tol_x);
        let mut first: Option<&Node> = None;
        for &(x, idx) in group.by_x.get(lo..).unwrap_or(&[]) {
            if x > point[0] + tol_x {
                break;
            }
            let Some(n) = group.nodes.get(idx) else {
                continue;
            };
            if gap(n.point, point) <= on(&[n.point, point]) {
                match first {
                    None => first = Some(n),
                    Some(prev) if prev.id != n.id => return None,
                    Some(_) => {}
                }
            }
        }
        let first = first?;
        let uv = self.chart_uv(owned, leaves, host, first.id, first.point)?;
        Some((first.id, uv, first.point))
    }

    pub(super) fn subdivide(
        &self,
        owned: &super::realization::Realizations,
        leaves: &[LeafSolid],
        host: Face,
        start: (u64, [f64; 2], Point),
        end: (u64, [f64; 2], Point),
    ) -> FaceArc {
        let mut nodes = vec![(0.0, start), (1.0, end)];
        let d: Point = [
            end.2[0] - start.2[0],
            end.2[1] - start.2[1],
            end.2[2] - start.2[2],
        ];
        let dd: f64 = d.iter().map(|x| x * x).sum();
        if dd > 0.0 {
            if let Some(group) = self.nodes.get(&host) {
                let pad = super::incidence::BroadPhasePad::from_band_and_arith(
                    on(&[start.2, end.2]) * 2.0,
                    super::incidence::ArithmeticBound::of_coords(&[start.2, end.2]),
                )
                .as_f64();
                let x_lo = start.2[0].min(end.2[0]) - pad;
                let x_hi = start.2[0].max(end.2[0]) + pad;
                let y_lo = start.2[1].min(end.2[1]) - pad;
                let y_hi = start.2[1].max(end.2[1]) + pad;
                let z_lo = start.2[2].min(end.2[2]) - pad;
                let z_hi = start.2[2].max(end.2[2]) + pad;
                let lo = group.by_x.partition_point(|&(x, _)| x < x_lo);
                for &(x, idx) in group.by_x.get(lo..).unwrap_or(&[]) {
                    if x > x_hi {
                        break;
                    }
                    let Some(node) = group.nodes.get(idx) else {
                        continue;
                    };
                    if node.point[1] < y_lo
                        || node.point[1] > y_hi
                        || node.point[2] < z_lo
                        || node.point[2] > z_hi
                    {
                        continue;
                    }
                    let t: f64 = [
                        (node.point[0] - start.2[0]) * d[0],
                        (node.point[1] - start.2[1]) * d[1],
                        (node.point[2] - start.2[2]) * d[2],
                    ]
                    .into_iter()
                    .sum::<f64>()
                        / dd;
                    if !(1e-9..1.0 - 1e-9).contains(&t) {
                        continue;
                    }
                    let foot = [
                        start.2[0] + t * d[0],
                        start.2[1] + t * d[1],
                        start.2[2] + t * d[2],
                    ];
                    if gap(foot, node.point) <= on(&[foot, node.point]) {
                        if let Some(uv) = self.chart_uv(owned, leaves, host, node.id, node.point) {
                            nodes.push((t, (node.id, uv, node.point)));
                        }
                    }
                }
            }
        }
        nodes.sort_by(|a, b| a.0.total_cmp(&b.0));
        nodes.dedup_by(|a, b| a.1 .0 == b.1 .0);
        FaceArc {
            points: nodes.iter().map(|x| x.1 .1).collect(),
            ids: nodes.iter().map(|x| x.1 .0).collect(),
            canonical: nodes.iter().map(|x| x.1 .2).collect(),
            ..FaceArc::default()
        }
    }
}
