//! Experimental straight-plane consumers, enabled only by LOOK_OVERLAY=1.
//!
//! Region outlines are geometric cuts. Authored fan diagonals are only chart
//! seams: their intersections subdivide an outline, but never become cuts.
//! The registry is built before any consumer reads it. All numerical decisions
//! in this first consumer are FloatDecided; the normal construction gates remain.

use std::collections::{BTreeMap, BTreeSet};
use truck_epistemics::P2Grade;

use super::float_cover::{affine_chart_uv, FaceArc};
use super::identity_table::{IdentityTable, CROSSING_CLASS_BASE};
use super::nary::LeafSolid;
use super::plane_overlay::{self, Name};

type Face = (usize, u32);
type Edge = (usize, usize, usize);
type Point = [f64; 3];
const ON: f64 = plane_overlay::SAME_POINT;

#[derive(Clone, Debug)]
struct Node {
    id: u64,
    point: Point,
    grade: P2Grade,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Plan {
    pub(super) faces: BTreeSet<Face>,
    boundary: BTreeSet<Edge>,
    nodes: BTreeMap<Face, Vec<Node>>,
    /// One ordered split list per region-boundary support: every resolved
    /// point lying strictly inside that authored edge. Every face carrying
    /// the edge must name those points, not only the group's own faces.
    supports: BTreeMap<Edge, Vec<(u64, Point)>>,
}

fn gap(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1]).hypot(a[2] - b[2])
}

/// Moves every authored vertex of a two-leaf-or-more plane group into the
/// shared identity namespace, in the caller's one class map. An imprint may
/// carry such a vertex onto another leaf's face, where I-ID admits only the
/// hosting leaf's own ids and shared ids. Coordinates and grades are unchanged.
pub(super) fn promote_group_vertices(
    leaves: &[LeafSolid],
    ids: &mut BTreeMap<(usize, usize), u64>,
) {
    let overlay = plane_overlay::build_with(leaves, Some(ids));
    for group in overlay.groups {
        if group.refused.is_some()
            || group
                .regions
                .iter()
                .map(|r| r.leaf)
                .collect::<BTreeSet<_>>()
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
        for &(leaf, face) in &faces {
            for &vertex in leaves[leaf].boundary().faces()[face as usize].loop_() {
                let key = (leaf, vertex);
                let id = ids[&key];
                if !super::nassemble::is_shared_identity(id) {
                    ids.insert(key, 0x7600_0000_0000_0000 | id);
                }
            }
        }
    }
}

impl Plan {
    pub(super) fn build(leaves: &[LeafSolid], table: &mut IdentityTable) -> Self {
        let overlay = plane_overlay::build_with(leaves, Some(&table.vertex_ids));
        let mut result = Self::default();
        let mut resolved_aliases = BTreeMap::<u64, (u64, Point)>::new();
        for group in overlay.groups {
            if group.refused.is_some()
                || group
                    .regions
                    .iter()
                    .map(|r| r.leaf)
                    .collect::<BTreeSet<_>>()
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
            // The table's group vertices are already in the shared namespace
            // (promote_group_vertices), so the plan and the whole-face cells
            // name one identity.
            for &(leaf, face) in &faces {
                for &vertex in leaves[leaf].boundary().faces()[face as usize].loop_() {
                    let key = (leaf, vertex);
                    let id = table.vertex_ids[&key];
                    if !points.iter().any(|node| node.id == id) {
                        points.push(Node {
                            id,
                            point: table.vertex_points[&key],
                            grade: table.vertex_grades[&key].clone(),
                        });
                    }
                }
            }
            let lift = |p: [f64; 2]| -> Point {
                std::array::from_fn(|i| group.origin[i] + p[0] * group.e1[i] + p[1] * group.e2[i])
            };
            for class in &group.classes {
                if class
                    .members
                    .iter()
                    .any(|n| matches!(n, Name::Crossing { .. }))
                {
                    let p = lift(class.point);
                    if !points.iter().any(|node| gap(node.point, p) <= ON) {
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
                let boundary = leaves[leaf].boundary();
                let ring = boundary.faces()[face as usize].loop_();
                for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                    let (a, b) = (a.min(b), a.max(b));
                    edges.entry((leaf, a, b)).or_insert_with(|| {
                        (
                            group.project(boundary.vertices()[a]),
                            group.project(boundary.vertices()[b]),
                        )
                    });
                }
            }
            let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
            for region in &group.regions {
                for side in &region.sides {
                    result.boundary.insert(side.edge);
                    let r = [side.b[0] - side.a[0], side.b[1] - side.a[1]];
                    for (&edge, &(a, b)) in &edges {
                        if edge.0 == region.leaf {
                            continue;
                        }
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
                        if points.iter().any(|node| gap(node.point, model) <= ON) {
                            continue;
                        }
                        let id = plane_overlay::crossing_id(Name::Crossing {
                            first: side.edge.min(edge),
                            second: side.edge.max(edge),
                            at: [p[0].to_bits(), p[1].to_bits()],
                        });
                        if points.iter().any(|node| node.id == id) {
                            continue;
                        }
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
            const SEED_JOIN: f64 = 1.0e-2;
            let mut aliases = BTreeMap::new();
            for node in &mut points {
                let seeds: BTreeSet<_> = table
                    .models
                    .iter()
                    .filter(|(_, p)| gap(**p, node.point) <= ON)
                    .map(|(seed, _)| table.ids[seed])
                    .collect();
                if seeds.len() == 1 {
                    let old = *seeds.first().expect("one seed class");
                    if node.id & 0xff00_0000_0000_0000 == CROSSING_CLASS_BASE {
                        if let Some((_, p)) = table
                            .models
                            .iter()
                            .find(|(seed, _)| table.ids[*seed] == old)
                        {
                            node.id = old;
                            node.point = *p;
                            node.grade = P2Grade::FloatDecided;
                        }
                    } else {
                        aliases.insert(old, (node.id, node.point));
                    }
                    continue;
                }
                if !seeds.is_empty()
                    || node.id & 0xff00_0000_0000_0000 != CROSSING_CLASS_BASE
                    || std::env::var_os("LOOK_NO_OVERLAY_SEED_JOIN").is_some()
                {
                    continue;
                }
                let near: BTreeMap<u64, [f64; 3]> = table
                    .models
                    .iter()
                    .filter(|(_, p)| gap(**p, node.point) <= SEED_JOIN)
                    .map(|(seed, p)| (table.ids[seed], *p))
                    .collect();
                if near.len() == 1 {
                    let (id, p) = near.into_iter().next().expect("one seed class");
                    node.id = id;
                    node.point = p;
                    node.grade = P2Grade::FloatDecided;
                    super::witness::event("cover", "overlay_seed_join");
                } else {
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
            let mut support_edges = BTreeSet::new();
            for region in &group.regions {
                for side in &region.sides {
                    support_edges.insert(side.edge);
                }
            }
            // Seeds are another producer of support points. Keep their table
            // identities and canonical coordinates, without merging or moving
            // them. Both the border and imprint must consume these points.
            let seed_nodes: BTreeMap<u64, Point> = table
                .models
                .iter()
                .map(|(seed, point)| (table.ids[seed], *point))
                .collect();
            let mut support_seeds = BTreeMap::new();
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
                if !(length > 0.0) {
                    continue;
                }
                let mut list: Vec<(f64, u64, Point)> = Vec::new();
                let candidates = points
                    .iter()
                    .map(|node| (node.id, node.point))
                    .chain(seed_nodes.iter().map(|(&id, &point)| (id, point)));
                for (id, point) in candidates {
                    let ap = [point[0] - a[0], point[1] - a[1], point[2] - a[2]];
                    let t = (ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / length;
                    if !(1.0e-9..=1.0 - 1.0e-9).contains(&t) {
                        continue;
                    }
                    let foot = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
                    if gap(foot, point) > ON {
                        continue;
                    }
                    list.push((t, id, point));
                    if seed_nodes.contains_key(&id) {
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
            for face in faces {
                result.faces.insert(face);
                result.nodes.insert(face, points.clone());
            }
        }
        // A seed shared by several plane groups can be resolved to an authored
        // vertex in a later group. Normalize earlier references before any
        // consumer sees the plan, so group iteration cannot retain stale ids.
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
        for nodes in result.nodes.values_mut() {
            let mut seen = BTreeSet::new();
            for node in nodes.iter_mut() {
                resolve(&mut node.id, &mut node.point);
            }
            nodes.retain(|node| seen.insert(node.id));
        }
        for list in result.supports.values_mut() {
            for (id, point) in list.iter_mut() {
                resolve(id, point);
            }
            let mut seen = BTreeSet::new();
            list.retain(|(id, _)| seen.insert(*id));
        }
        result
    }

    /// The one ordered split list per region-boundary support (authored edge).
    pub(super) fn support_nodes(&self) -> &BTreeMap<Edge, Vec<(u64, Point)>> {
        &self.supports
    }

    pub(super) fn boundary_side(&self, guest: Face, a: usize, b: usize) -> bool {
        !self.faces.contains(&guest) || self.boundary.contains(&(guest.0, a.min(b), a.max(b)))
    }

    pub(super) fn lookup(
        &self,
        leaves: &[LeafSolid],
        host: Face,
        point: Point,
    ) -> Option<(u64, [f64; 2], Point)> {
        let matches: Vec<_> = self
            .nodes
            .get(&host)?
            .iter()
            .filter(|n| gap(n.point, point) <= ON)
            .collect();
        let first = *matches.first()?;
        if matches.iter().any(|n| n.id != first.id) {
            return None;
        }
        let uv = affine_chart_uv(leaves, host, first.point)?;
        Some((first.id, uv, first.point))
    }

    pub(super) fn subdivide(
        &self,
        leaves: &[LeafSolid],
        host: Face,
        start: (u64, [f64; 2], Point),
        end: (u64, [f64; 2], Point),
    ) -> FaceArc {
        let mut nodes = vec![(0.0, start), (1.0, end)];
        let d: Point = std::array::from_fn(|i| end.2[i] - start.2[i]);
        let dd: f64 = d.iter().map(|x| x * x).sum();
        if dd > 0.0 {
            for node in self.nodes.get(&host).into_iter().flatten() {
                let t: f64 = (0..3)
                    .map(|i| (node.point[i] - start.2[i]) * d[i])
                    .sum::<f64>()
                    / dd;
                if !(1e-9..1.0 - 1e-9).contains(&t) {
                    continue;
                }
                let foot = std::array::from_fn(|i| start.2[i] + t * d[i]);
                if gap(foot, node.point) <= ON {
                    if let Some(uv) = affine_chart_uv(leaves, host, node.point) {
                        nodes.push((t, (node.id, uv, node.point)));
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
