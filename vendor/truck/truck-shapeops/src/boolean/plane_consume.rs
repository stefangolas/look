//! Straight-plane consumers. On by default since 2026-11-21 (809/815 F1
//! members, known-answer set 0 wrong); `LOOK_OVERLAY=0` turns them off.
//!
//! Region outlines are geometric cuts. Authored fan diagonals are only chart
//! seams: their intersections subdivide an outline, but never become cuts.
//! The registry is built before any consumer reads it. All numerical decisions
//! in this first consumer are FloatDecided; the normal construction gates remain.

use std::collections::{BTreeMap, BTreeSet};

/// The per-plane overlay switch, read by every gate: on unless
/// `LOOK_OVERLAY=0`.
pub(super) fn overlay_on() -> bool {
    std::env::var("LOOK_OVERLAY").as_deref() != Ok("0")
}

use truck_base::cgmath64::Vector4;
use truck_epistemics::P2Grade;
use truck_geometry::prelude::{NurbsSurface, ParametricSurface};

use super::float_cover::{
    affine_chart_uv, authored_loop_uv, face_trim, point_segment_gap_uv, FaceArc,
};
use super::identity_table::{IdentityTable, CROSSING_CLASS_BASE};
use super::nary::{FaceRef, LeafSolid};
use super::plane_overlay::{self, Name};

type Face = (usize, u32);
type Edge = (usize, usize, usize);
type Point = [f64; 3];
const ON: f64 = plane_overlay::SAME_POINT;
/// The graded join band for a trace endpoint adopting a seed identity on the
/// same authored support. This is the existing overlay seed-join band; it is
/// reused, not widened.
const SEED_JOIN: f64 = 1.0e-2;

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
    /// The curve parameter (from `lo` to `hi`) of each point on a CURVED
    /// support (LOOK_OVERLAY_CURVED): both faces of an authored edge restrict
    /// to one curve with one parameterization (invariant E1), so this names
    /// the point's uv on every face of the edge by construction.
    support_params: BTreeMap<(Edge, u64), f64>,
    /// Every unambiguous crossing identity of the plan, one model point each,
    /// indexed once so an endpoint lookup does not rescan every face's nodes.
    /// An identity found at two model points is omitted: it must not be
    /// claimed by an endpoint.
    crossings: Vec<(u64, Point)>,
}

/// One face's parameter realization of an event, with its model residual.
/// Identity and realization stay separate: two faces may realize one identity
/// within `ON` each, so their mutual discrepancy can reach `2 * ON`.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct EndpointRealization {
    pub(super) uv: [f64; 2],
    pub(super) residual: f64,
}

/// An existing overlay event adopted by a trace endpoint. The identity and
/// model point are the event's; both uv images are realizations of that one
/// point, each verified on its own face surface.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct EndpointEvent {
    pub(super) id: u64,
    pub(super) point: Point,
    pub(super) left: EndpointRealization,
    pub(super) right: EndpointRealization,
    /// Whether the identity came from the support index or the incidence-
    /// checked proximity fallback (missing support information).
    pub(super) via_support: bool,
    pub(super) grade: P2Grade,
}

/// The outcome of looking for an event on the authored side(s) an endpoint
/// touches. The variants are distinct evidence states and are never merged.
enum SupportLookup {
    /// One crossing event, named by the support index.
    Event { id: u64, point: Point },
    /// The endpoint is not on an authored side: no support applies.
    NoSide,
    /// The endpoint is on authored side(s), none of which carries a support.
    NoSupport,
    /// A support exists on a side the endpoint touches but names no crossing
    /// at this point. This is evidence of absence, not missing information;
    /// no proximity fallback is allowed.
    NoEvent,
    /// More than one crossing identity, or one identity at two points.
    Ambiguous,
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
    pub(super) fn crossing_at(&self, point: Point) -> Option<(u64, Point)> {
        let mut found = None;
        for &(id, event) in &self.crossings {
            if gap(event, point) > ON {
                continue;
            }
            if found.is_some_and(|(other, _)| other != id) {
                return None;
            }
            found = Some((id, event));
        }
        found
    }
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

    /// The crossing or seed event(s) named by the authored side(s) the
    /// endpoint touches. Every qualifying side is accumulated first: at a
    /// corner two sides may qualify, and their claims must agree before an
    /// identity is accepted. Crossings are exact and take precedence over
    /// graded seed joins; a support with no event is evidence of absence,
    /// never missing information, so it forbids a proximity fallback.
    fn support_event(
        &self,
        leaves: &[LeafSolid],
        face: Face,
        uv: [f64; 2],
        point: Point,
    ) -> SupportLookup {
        let Some(leaf) = leaves.get(face.0) else {
            return SupportLookup::NoSide;
        };
        let Some(authored) = leaf.boundary().faces().get(face.1 as usize) else {
            return SupportLookup::NoSide;
        };
        let loop_ = authored.loop_();
        let Some(corners) = authored_loop_uv(leaf, FaceRef::new(face.0, face.1)) else {
            return SupportLookup::NoSide;
        };
        if corners.len() != loop_.len() || loop_.len() < 2 {
            return SupportLookup::NoSide;
        }
        let count = loop_.len();
        let mut on_side = false;
        let mut supported = false;
        let mut claims: BTreeMap<u64, Point> = BTreeMap::new();
        for index in 0..count {
            if point_segment_gap_uv(uv, corners[index], corners[(index + 1) % count]) > 1.0e-9 {
                continue;
            }
            on_side = true;
            let edge = (
                face.0,
                loop_[index].min(loop_[(index + 1) % count]),
                loop_[index].max(loop_[(index + 1) % count]),
            );
            let Some(nodes) = self.supports.get(&edge) else {
                continue;
            };
            supported = true;
            if super::diag::face("LOOK_ENDPOINT_TRACE", face.0, face.1) {
                let near: Vec<String> = nodes
                    .iter()
                    .filter(|(_, event)| gap(*event, point) <= ON)
                    .map(|(id, event)| format!("{id:#x}@{event:.9?} d={:.3e}", gap(*event, point)))
                    .collect();
                eprintln!("ENDPOINT_TRACE face={face:?} uv={uv:?} edge={edge:?} near={near:?}");
            }
            for &(id, event) in nodes {
                if id & 0xff00_0000_0000_0000 != CROSSING_CLASS_BASE || gap(event, point) > ON {
                    continue;
                }
                match claims.get(&id) {
                    None => {
                        claims.insert(id, event);
                    }
                    Some(&existing) if gap(existing, event) > ON => {
                        return SupportLookup::Ambiguous;
                    }
                    Some(_) => {}
                }
            }
        }
        if !on_side {
            return SupportLookup::NoSide;
        }
        if !claims.is_empty() {
            return match claims.len() {
                1 => {
                    let (&id, &event) = claims.iter().next().expect("one crossing claim");
                    SupportLookup::Event { id, point: event }
                }
                _ => SupportLookup::Ambiguous,
            };
        }
        if supported {
            SupportLookup::NoEvent
        } else {
            SupportLookup::NoSupport
        }
    }

    /// Realizes `point` on `face` from a supplied parameter hint through the
    /// shared realization validator. The image must be finite, within the
    /// rounding band of `point`, and inside the authored trim (or on its
    /// boundary). The residual is kept explicit so identity and geometric
    /// realization are never conflated.
    fn realize_on_face(
        leaves: &[LeafSolid],
        surfaces: &BTreeMap<Face, NurbsSurface<Vector4>>,
        face: Face,
        point: Point,
        hint: [f64; 2],
    ) -> Option<EndpointRealization> {
        let surface = surfaces.get(&face)?;
        let leaf = leaves.get(face.0)?;
        let trim = face_trim(leaf, FaceRef::new(face.0, face.1))?;
        if trim.polygon.len() < 3 {
            return None;
        }
        let realized =
            super::realization::project_and_validate(surface, &trim.polygon, point, hint, ON)
                .ok()?;
        Some(EndpointRealization {
            uv: realized.uv,
            residual: realized.residual,
        })
    }

    /// Fits an existing overlay event to a trace endpoint. Identity claims
    /// from both face copies are collected before any decision; conflicting
    /// claims are ambiguous, not resolved by order. Only after consensus is
    /// the event realized on both faces, and only then is replacement at the
    /// endpoint considered (identity equality, not proximity, suppresses it).
    pub(super) fn reconcile_endpoint(
        &self,
        leaves: &[LeafSolid],
        surfaces: &BTreeMap<Face, NurbsSurface<Vector4>>,
        pair: (Face, Face),
        raw: ([f64; 2], [f64; 2]),
        prior_id: u64,
    ) -> Option<EndpointEvent> {
        let mut support_claims: BTreeMap<u64, Point> = BTreeMap::new();
        let mut proximity_claims: BTreeMap<u64, Point> = BTreeMap::new();
        for (index, face) in [pair.0, pair.1].into_iter().enumerate() {
            let Some(surface) = surfaces.get(&face) else {
                continue;
            };
            let candidate = if index == 0 { raw.0 } else { raw.1 };
            let image = surface.subs(candidate[0], candidate[1]);
            let point = [image.x, image.y, image.z];
            let claim =
                |claims: &mut BTreeMap<u64, Point>, id: u64, event: Point| match claims.get(&id) {
                    Some(&existing) if gap(existing, event) > ON => false,
                    _ => {
                        claims.entry(id).or_insert(event);
                        true
                    }
                };
            match self.support_event(leaves, face, candidate, point) {
                SupportLookup::Event { id, point: event } => {
                    if !claim(&mut support_claims, id, event) {
                        super::witness::event("cover", "endpoint_event_ambiguous"); // @witness(cover.endpoint_event_ambiguous)
                        return None;
                    }
                }
                SupportLookup::Ambiguous => {
                    super::witness::event("cover", "endpoint_event_ambiguous"); // @witness(cover.endpoint_event_ambiguous)
                    return None;
                }
                SupportLookup::NoEvent => {
                    super::witness::event("cover", "endpoint_event_support_without_event");
                    // @witness(cover.endpoint_event_support_without_event)
                }
                SupportLookup::NoSide => {}
                SupportLookup::NoSupport => {
                    super::witness::event("cover", "endpoint_event_no_support"); // @witness(cover.endpoint_event_no_support)
                    if let Some((id, event)) = self.crossing_at(point) {
                        // The endpoint is on an authored side and the crossing
                        // lies within the rounding band of that same surface
                        // point: an incidence check, but not support evidence.
                        super::witness::event("cover", "endpoint_event_proximity_fallback"); // @witness(cover.endpoint_event_proximity_fallback)
                        if !claim(&mut proximity_claims, id, event) {
                            super::witness::event("cover", "endpoint_event_ambiguous"); // @witness(cover.endpoint_event_ambiguous)
                            return None;
                        }
                    }
                }
            }
        }
        let via_support = !support_claims.is_empty();
        let claims = if via_support {
            if !proximity_claims.is_empty() {
                super::witness::event("cover", "endpoint_event_proximity_superseded");
                // @witness(cover.endpoint_event_proximity_superseded)
            }
            support_claims
        } else {
            proximity_claims
        };
        let Some((&id, &event)) = claims.iter().next() else {
            return None;
        };
        if claims.len() > 1 {
            super::witness::event("cover", "endpoint_event_ambiguous"); // @witness(cover.endpoint_event_ambiguous)
            return None;
        }
        if id == prior_id {
            // The endpoint already names this identity: there is nothing to
            // reconcile, regardless of how close the prior realization was.
            return None;
        }
        let Some(left) = Self::realize_on_face(leaves, surfaces, pair.0, event, raw.0) else {
            super::witness::event("cover", "endpoint_event_projection_refused"); // @witness(cover.endpoint_event_projection_refused)
            return None;
        };
        let Some(right) = Self::realize_on_face(leaves, surfaces, pair.1, event, raw.1) else {
            super::witness::event("cover", "endpoint_event_projection_refused"); // @witness(cover.endpoint_event_projection_refused)
            return None;
        };
        Some(EndpointEvent {
            id,
            point: event,
            left,
            right,
            via_support,
            grade: P2Grade::FloatDecided,
        })
    }
    pub(super) fn build(leaves: &[LeafSolid], table: &mut IdentityTable) -> Self {
        let overlay = plane_overlay::build_with(leaves, Some(&table.vertex_ids));
        let mut result = Self::default();
        let mut resolved_aliases = BTreeMap::<u64, (u64, Point)>::new();
        // The exact edge curves, built on first use by a curved support.
        let exact_curved = std::env::var_os("LOOK_NO_CURVED_EXACT").is_none();
        let mut incidence: Option<super::incidence::Incidence> = None;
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
                    .any(|n| matches!(n, Name::Crossing { .. } | Name::Sample { .. }))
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
            // A curved support's chord is not the edge (audit 2026-11-22 item
            // 7): its crossings with other leaves' sides are the overlay's
            // piece crossings, already nodes from the group classes.
            let mut piece_count = BTreeMap::<(Edge, (usize, u32)), usize>::new();
            for side in group.regions.iter().flat_map(|region| region.sides.iter()) {
                *piece_count.entry((side.edge, side.face)).or_default() += 1;
            }
            let curved_edges: BTreeSet<Edge> = piece_count
                .into_iter()
                .filter(|(_, count)| *count > 1)
                .map(|((edge, _), _)| edge)
                .collect();
            let cross = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
            for region in &group.regions {
                for side in &region.sides {
                    result.boundary.insert(side.edge);
                    let r = [side.b[0] - side.a[0], side.b[1] - side.a[1]];
                    for (&edge, &(a, b)) in &edges {
                        if edge.0 == region.leaf || curved_edges.contains(&edge) {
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
                    if std::env::var_os("LOOK_SEED_JOIN_TRACE").is_some() && !near.is_empty() {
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
            let sample_only: BTreeSet<u64> = if std::env::var_os("LOOK_SAMPLE_SUPPORTS").is_some() {
                BTreeSet::new()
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
                if !(length > 0.0) {
                    continue;
                }
                let mut list: Vec<(f64, u64, Point)> = Vec::new();
                let candidates = points
                    .iter()
                    .filter(|node| !sample_only.contains(&node.id))
                    .map(|node| (node.id, node.point))
                    .chain(seed_nodes.iter().map(|(&id, &point)| (id, point)));
                // A curved support (LOOK_OVERLAY_CURVED) is its sampled pieces,
                // never its chord: a point on the chord of a curved cap rim is
                // off the curve by the sag (hypercar body 0.55 mm and 14 mm),
                // and spiking it onto the band sharing the rim left it unmapped.
                // The pieces of one face, ordered from `lo` to `hi`.
                let pieces: Vec<([f64; 2], [f64; 2])> = {
                    let mut chosen: Option<((usize, u32), bool)> = None;
                    let mut out = Vec::new();
                    for side in group.regions.iter().flat_map(|region| region.sides.iter()) {
                        if side.edge != edge || chosen.is_some_and(|(face, _)| face != side.face) {
                            continue;
                        }
                        chosen = Some((side.face, side.from == lo));
                        out.push(if side.from == lo {
                            (side.a, side.b)
                        } else {
                            (side.b, side.a)
                        });
                    }
                    // Pushed in loop order: from `hi` when the face runs hi -> lo.
                    if chosen.is_some_and(|(_, forward)| !forward) {
                        out.reverse();
                    }
                    out
                };
                let curved =
                    pieces.len() > 1 && std::env::var_os("LOOK_NO_CURVED_SUPPORT").is_none();
                // A curved support names its points by the exact curve
                // parameter (EdgeCurve::project), and the point moves onto
                // the curve: the chord-piece foot left a crossing computed on
                // a piece up to CURVE_TOL off the rim, so the other face's
                // copy of the rim missed it (hypercar body m0 vertex 1734,
                // r = 42.9992 on the r = 43 rim). `LOOK_NO_CURVED_EXACT=1` = old.
                // Stage 1 (one chord piece) on a curved edge: points ON the
                // exact curve (within ON, never moved) are supports too; the
                // chord alone admitted only the ends, so a crossing exactly on
                // a curved rim imprinted from a coplanar cap never split it
                // (gridshell capcut_flat_bare: the cutter line met the inner
                // rim's chord at an unnamed vertex 0.14 mm from the exact
                // crossing). `LOOK_NO_DEFAULT_CURVE_SUPPORT=1` = old.
                let default_curve = !curved
                    && pieces.len() == 1
                    && std::env::var_os("LOOK_NO_DEFAULT_CURVE_SUPPORT").is_none();
                let curve = if (curved && exact_curved) || default_curve {
                    incidence
                        .get_or_insert_with(|| super::incidence::Incidence::build(leaves))
                        .edge(super::incidence::EdgeKey::new(leaf_index, lo, hi))
                        .filter(|curve| !curve.is_straight())
                        .cloned()
                } else {
                    None
                };
                let candidates: Vec<(u64, Point)> = candidates.collect();
                for (id, point) in candidates {
                    if let Some(curve) = &curve {
                        let projection = curve.project(point);
                        let admit = if curved {
                            ON + plane_overlay::CURVE_TOL
                        } else {
                            ON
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
                        let on_curve = if seed_nodes.contains_key(&id) || !curved {
                            point
                        } else {
                            projection.point
                        };
                        super::witness::event("cover", "overlay_curved_exact"); // @witness(cover.overlay_curved_exact)
                        if gap(on_curve, point) > ON {
                            moved.insert(id, on_curve);
                        }
                        list.push((t, id, on_curve));
                        result.support_params.insert((edge, id), t);
                        if seed_nodes.contains_key(&id) {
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
                        // Pieces are chords within CURVE_TOL of the curve.
                        if best.0 > ON + plane_overlay::CURVE_TOL {
                            continue;
                        }
                        best.1
                    } else {
                        let ap = [point[0] - a[0], point[1] - a[1], point[2] - a[2]];
                        let t = (ap[0] * ab[0] + ap[1] * ab[1] + ap[2] * ab[2]) / length;
                        let foot = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
                        if gap(foot, point) > ON {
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
            let mut seen = BTreeSet::new();
            list.retain(|(id, _)| seen.insert(*id));
        }
        result.support_params = params;
        // Index every unambiguous crossing identity once. A same-identity
        // two-point contradiction is omitted entirely: no endpoint may claim
        // it, and the proximity scan must not return either place.
        let mut crossing_points: BTreeMap<u64, Point> = BTreeMap::new();
        let mut conflicted: BTreeSet<u64> = BTreeSet::new();
        for node in result.nodes.values().flatten() {
            if node.id & 0xff00_0000_0000_0000 != CROSSING_CLASS_BASE {
                continue;
            }
            match crossing_points.get(&node.id) {
                Some(&existing) if gap(existing, node.point) > ON => {
                    conflicted.insert(node.id);
                }
                _ => {
                    crossing_points.entry(node.id).or_insert(node.point);
                }
            }
        }
        result.crossings = crossing_points
            .into_iter()
            .filter(|(id, _)| !conflicted.contains(id))
            .collect();
        result
    }

    /// Section 11.6 consumer 3/4 for arcs off the group: when every point of a
    /// traced arc lies on one straight region-boundary support (within `ON`),
    /// the support's named points strictly between the arc's two ends, in
    /// order from the first end. The arc and the coincident copy kept by R4
    /// then share one vertex sequence along the support (drivetrain m022: the
    /// wall was cut along the bolt cap's traced points while R4 kept the
    /// cone cap's copy bounded by its rim support). `None` when no support,
    /// or more than one, carries the whole arc.
    pub(super) fn along_support(
        &self,
        leaves: &[LeafSolid],
        canonical: &[Point],
    ) -> Option<Vec<(u64, Point)>> {
        let (Some(&first), Some(&last)) = (canonical.first(), canonical.last()) else {
            return None;
        };
        let mut found: Option<Vec<(u64, Point)>> = None;
        for (&(leaf_index, lo, hi), list) in &self.supports {
            let vertices = leaves.get(leaf_index)?.boundary().vertices();
            let (Some(a), Some(b)) = (vertices.get(lo), vertices.get(hi)) else {
                continue;
            };
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let length = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
            if !(length > 0.0) {
                continue;
            }
            let param = |p: Point| {
                ((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / length
            };
            let on = |p: Point| {
                let t = param(p);
                let foot = [a[0] + t * ab[0], a[1] + t * ab[1], a[2] + t * ab[2]];
                (-1.0e-9..=1.0 + 1.0e-9).contains(&t) && gap(foot, p) <= ON
            };
            if !canonical.iter().all(|&p| on(p)) {
                continue;
            }
            if found.is_some() {
                return None;
            }
            let (t0, t1) = (param(first), param(last));
            let (low, high) = (t0.min(t1), t0.max(t1));
            let mut inner: Vec<(f64, u64, Point)> = list
                .iter()
                .map(|&(id, point)| (param(point), id, point))
                .filter(|(t, _, point)| {
                    *t > low + 1.0e-12
                        && *t < high - 1.0e-12
                        && gap(*point, first) > ON
                        && gap(*point, last) > ON
                })
                .collect();
            inner.sort_by(|x, y| x.0.total_cmp(&y.0));
            if t0 > t1 {
                inner.reverse();
            }
            found = Some(inner.into_iter().map(|(_, id, p)| (id, p)).collect());
        }
        found
    }

    /// The one ordered split list per region-boundary support (authored edge).
    /// The curve parameter of `id` on the curved support `edge`, if any.
    pub(super) fn support_param(&self, edge: Edge, id: u64) -> Option<f64> {
        self.support_params.get(&(edge, id)).copied()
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
                    if let Some(uv) = self.chart_uv(owned, leaves, host, node.id, node.point) {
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
