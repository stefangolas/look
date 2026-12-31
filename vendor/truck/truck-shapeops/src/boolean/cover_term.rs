#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! COVER-1: cover termination for a proven non-contacting face.
//!
//! An excluded cell with no grade used to refuse the whole row. This module
//! decides that cell whole when the strict predicate holds:
//!
//! 1. every R2 pair touching the face is proven no-contact (`Refused`; no pair
//!    at all also qualifies) - no certified, search-budget or unknown pair;
//! 2. the face has no usable trace arc (implied by 1: no touching certified
//!    pair means no trace crosses the face);
//! 3. the three-axis point oracle at the authored face's interior sample is
//!    unanimous, outside the other leaves' boundary band, and recorded.
//!
//! The emitted fragment takes the face's own authored loop and vertex ids
//! through [`FragmentGeometry`], never a coordinate-derived identity. The grade
//! is [`P2Grade::FloatDecided`], never certified; the decision records the
//! sample, the three votes, the answer and the exclusion cause. A cell outside
//! the predicate keeps its typed refusal.
//!
//! The point test is the landed [`seed_float::point_in_solid`] oracle, reused
//! unchanged. The three votes are the per-axis parity over every other leaf,
//! which is the census's independent fan oracle.

use std::collections::BTreeMap;

use truck_epistemics::P2Grade;

use super::boolfn::Signature;
use super::nary::{
    CellSegmentSource, Contacts, FaceRef, FragmentGeometry, LeafSolid, PairOutcome,
    WholeFaceDecision,
};
use super::seed_float::point_in_solid;
use super::select::Fragment;

/// Every excluded cell of `contacts` that the strict predicate decides whole,
/// paired with the whole-face fragment that materializes it.
pub fn whole_face_fragments(
    leaves: &[LeafSolid],
    contacts: &Contacts,
) -> Vec<(WholeFaceDecision, Fragment)> {
    // The identity table's authored-vertex classes (S9a): the whole face's
    // corners are references like any other consumer's, so two leaves that
    // meet at a corner name it one shared identity (the gridcaps flush rim).
    let (vertex_ids, vertex_points) = super::identity_table::authored_vertex_classes(leaves);
    let mut decided = Vec::new();
    for cell in contacts.cover().excluded() {
        // A cell the band producer already graded is not this rule's remainder.
        if cell.grade().is_some() {
            continue;
        }
        let Some(entry) = decide_one(
            // @allow(R2-silent-loss): decide_one None means the cell is outside the strict whole-face predicate and keeps its landed typed refusal
            leaves,
            contacts,
            (&vertex_ids, &vertex_points),
            cell.leaf(),
            cell.face(),
            cell.witness().detail(),
        ) else {
            continue;
        };
        decided.push(entry);
    }
    decided
}

/// The strict predicate's verdict for one excluded cell, or `None` when the
/// cell is outside it (and therefore keeps its typed refusal).
type VertexClasses<'a> = (
    &'a BTreeMap<(usize, usize), u64>,
    &'a BTreeMap<(usize, usize), [f64; 3]>,
);

fn decide_one(
    leaves: &[LeafSolid],
    contacts: &Contacts,
    classes: VertexClasses<'_>,
    leaf_index: usize,
    face: u32,
    detail: &str,
) -> Option<(WholeFaceDecision, Fragment)> {
    // A cover-level structural refusal (the contact graph is not one closed
    // cover, or two leaves coincide) is not a per-face no-contact proof: it
    // keeps its landed typed refusal. The census's coarse rows are outside the
    // strict predicate for this reason.
    let cause = cause_label(detail);
    if cause == "disconnected" || cause == "coincident" {
        return None;
    }

    // No arc the cover carried on the face splits its interior (each is a
    // single point, or lies on the face's own border): the contact has zero
    // measure on the face by construction, whatever the surfaces, like (1').
    // @allow(R2-prose-classify): stable producer-owned detail vocabulary (float_cover, arcs.is_empty())
    let point_arcs = detail.contains(super::float_cover::NO_INTERIOR_SPLIT);

    let leaf = leaves.get(leaf_index)?;
    let boundary = leaf.boundary();
    let authored = boundary.faces().get(face as usize)?;

    // (1) Every R2 pair touching the face must be proven no-contact. A
    // certified pair is a trace failure (START-1/TRACE-1), an unresolved pair
    // is an unknown (CONTACT-1); neither is this rule's population.
    for pair in contacts.pairs() {
        let touches = (pair.left().leaf() == leaf_index && pair.left().face() == face)
            || (pair.right().leaf() == leaf_index && pair.right().face() == face);
        if !touches {
            continue;
        }
        if matches!(pair.outcome(), PairOutcome::Refused(_)) {
            continue;
        }
        if point_arcs {
            crate::boolean::witness::event("cover", "whole_face_point_arcs");
            // @witness(cover.whole_face_point_arcs)
            continue;
        }
        // (1') A touching pair whose contact has zero measure (a corner, an
        // edge, or coplanar faces sharing no area) cannot split the face's
        // interior: with no arc on the face, the face is still decided whole.
        // Exact contact of two boxes (the synthetic grid, d = 0) failed only
        // here. Planar convex faces only; anything else keeps its refusal.
        let other = if pair.left().leaf() == leaf_index && pair.left().face() == face {
            pair.right()
        } else {
            pair.left()
        };
        let zero = zero_measure_contact(leaves, (leaf_index, face), (other.leaf(), other.face()));
        // (1'') Or the other leaf only touches the face from one side: every
        // face of it that meets this face through its interior lies in one
        // closed half-space of this face's plane, the same one for all of
        // them, so the leaf's interior never reaches this face (an edge or a
        // face resting on it; synthetic grid ef d = 0). A leaf straddling the
        // plane there cuts the face and keeps the refusal.
        let touching = !zero
            && cause == "no_arcs"
            && one_sided_touch(leaves, (leaf_index, face), other.leaf());
        if touching {
            crate::boolean::witness::event("cover", "whole_face_one_sided_touch");
            // @witness(cover.whole_face_one_sided_touch)
            continue;
        }
        if cause != "no_arcs" || !zero {
            if crate::boolean::diag::on("LOOK_COVER1_TRACE") {
                eprintln!(
                    "COVER1 face=({leaf_index},{face}) cause={cause} detail={detail:?} pair_other=({},{}) zero_measure={}",
                    other.leaf(),
                    other.face(),
                    zero_measure_contact(leaves, (leaf_index, face), (other.leaf(), other.face()))
                );
            }
            return None;
        }
        crate::boolean::witness::event("cover", "whole_face_zero_measure_contact");
        // @witness(cover.whole_face_zero_measure_contact)
    }

    let loop_ = authored.loop_();
    if loop_.len() < 3 {
        return None;
    }

    // The interior sample: the authored loop's vertex centroid (the census
    // sample model). The point oracle is only a membership test for the grade.
    let mut sum = [0.0_f64; 3]; // H-3: running vertex sum
    let mut count = 0_usize;
    for &vertex in loop_ {
        let point = boundary.vertices().get(vertex)?;
        for (total, coordinate) in sum.iter_mut().zip(point.iter()) {
            *total += *coordinate;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let pts: Vec<P3> = loop_
        .iter()
        .filter_map(|&vertex| boundary.vertices().get(vertex).copied())
        .collect();
    let scale = count as f64; // H-3: sample divisor
    let sample = [sum[0] / scale, sum[1] / scale, sum[2] / scale]; // H-3: sample
    if !sample.iter().all(|coordinate| coordinate.is_finite()) {
        return None;
    }

    // (3) The three-axis oracle over every other leaf. A boundary-band hit is
    // `None` and refuses; the axis votes combine by parity exactly as the
    // census's fan-triangle cast does.
    let votes_at = |sample: P3, on_boundary_fallback: bool| -> Option<[bool; 3]> {
        let mut combined = [false; 3];
        for (index, other) in leaves.iter().enumerate() {
            if index == leaf_index {
                continue;
            }
            let (answer, mut votes) = point_in_solid(sample, other);
            // `point_in_solid` returns `Some` only when all three axes agree
            // and none is in the boundary band. A planar face lying on the
            // other leaf's boundary (a wall flush on a base, sharing the
            // base's edges) is decided like an on-boundary seed: one step off
            // the face to the outside of its own leaf, ties broken by leaf
            // index.
            if answer.is_none() {
                if !on_boundary_fallback {
                    return None;
                }
                let inside = on_boundary_vote(leaves, leaf_index, face, index, sample, &pts)?;
                crate::boolean::witness::event("cover", "whole_face_on_boundary");
                // @witness(cover.whole_face_on_boundary)
                votes = [Some(inside); 3];
            }
            for axis in 0..3 {
                let vote = votes.get(axis).copied().flatten()?;
                let slot = combined.get_mut(axis)?;
                *slot = *slot != vote;
            }
        }
        Some(combined)
    };
    // No other leaf means no membership oracle was evaluated; the record would
    // claim three votes that were never cast, so the cell keeps its refusal.
    if leaves.len() < 2 {
        return None;
    }
    // A centroid the membership authority puts on another leaf's boundary (a
    // cylinder resting along a line through the face's middle) is
    // undecidable there; on a planar convex face every point between the
    // centroid and a corner is interior, and the first such sample every
    // other leaf decides outside its band is used instead. A split vote or a
    // shapeless leaf keeps the refusal.
    let (sample, combined) = match votes_at(sample, true) {
        Some(c) => (sample, c),
        None => {
            let on_other_boundary = leaves.iter().enumerate().any(|(index, other)| {
                index != leaf_index
                    && super::membership::classify_point(sample, other)
                        == super::membership::Membership::Boundary
            });
            if !on_other_boundary {
                return None;
            }
            planar_convex(leaves, (leaf_index, face))?;
            pts.iter()
                .map(|p| {
                    [
                        0.5 * (sample[0] + p[0]),
                        0.5 * (sample[1] + p[1]),
                        0.5 * (sample[2] + p[2]),
                    ]
                })
                .find_map(|alt| votes_at(alt, false).map(|c| (alt, c)))
                .inspect(|_| {
                    crate::boolean::witness::event("cover", "whole_face_offset_sample");
                    // @witness(cover.whole_face_offset_sample)
                })?
        }
    };
    let votes = [Some(combined[0]), Some(combined[1]), Some(combined[2])];
    let decision = WholeFaceDecision::decided(leaf_index, face, cause, sample, votes)?;

    // Identity by construction: the face's own authored loop, named through
    // the identity table's classes (S9a) and each class's one position.
    let (vertex_ids, vertex_points) = classes;
    let mut ids = Vec::with_capacity(loop_.len());
    let mut vertices = Vec::with_capacity(loop_.len());
    for &vertex in loop_ {
        let own = *boundary.vertices().get(vertex)?;
        let id = vertex_ids
            .get(&(leaf_index, vertex))
            .copied()
            .unwrap_or(vertex as u64);
        ids.push(id);
        vertices.push(
            vertex_points
                .get(&(leaf_index, vertex))
                .copied()
                .unwrap_or(own),
        );
    }
    let loops = vec![(0..ids.len()).collect::<Vec<usize>>()];
    let sources = vec![CellSegmentSource::FaceBoundary; ids.len()];
    let partners = vec![None; ids.len()];
    let geometry = FragmentGeometry::from_parts_with_sources_and_partners(
        FaceRef::new(leaf_index, face),
        0,
        vertices,
        loops,
        ids,
        sources,
        partners,
    )?;
    let geometry = geometry.with_seed(Some(sample));
    let incident = Signature::from_bits(&incidence_bits(leaves.len(), leaf_index));
    let fragment = Fragment::graded(incident, geometry, P2Grade::FloatDecided)?;
    Some((decision, fragment))
}

type P3 = [f64; 3];

/// The membership vote of a face sample lying on leaf `other`'s boundary:
///
/// - back to back with it: one step off the face to the outside of its own
///   leaf (`seed_float::on_boundary_inside`) lands inside `other` (`Some(true)`);
/// - same-facing coplanar whole face strictly contained in `other`'s boundary:
///   outside probe is outside `other`, opposite (inward) probe is inside
///   `other`, every corner of the planar convex face lies on `other`'s
///   boundary, and no non-coplanar face of `other` cuts its interior; R4's
///   coincident-face rule then selects the single lowest-index copy.
///
/// `None` when the sample is not on the boundary, the face is degenerate, or a
/// probe is undecided.
fn on_boundary_vote(
    leaves: &[LeafSolid],
    owner: usize,
    face: u32,
    other: usize,
    sample: P3,
    loop_points: &[P3],
) -> Option<bool> {
    let owner_leaf = leaves.get(owner)?;
    let other_leaf = leaves.get(other)?;
    if !super::membership::on_boundary(sample, other_leaf) {
        return None;
    }
    let mut normal = [0.0f64; 3];
    for (position, a) in loop_points.iter().enumerate() {
        let b = loop_points.get((position + 1) % loop_points.len())?;
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let length = dot(normal, normal).sqrt();
    if length.is_nan() || length <= 0.0 {
        return None;
    }
    let unit = [normal[0] / length, normal[1] / length, normal[2] / length];
    let delta = super::seed_float::ON_BOUNDARY_OFFSET
        * super::geomap::leaf_extent(std::slice::from_ref(other_leaf));
    let (inside, probe) = super::seed_float::on_boundary_inside(
        sample, unit, delta, owner_leaf, owner, other_leaf, other,
    )?;
    match point_in_solid(probe, other_leaf).0 {
        Some(true) => Some(true),
        Some(false) => {
            // Same-facing coplanar face enclosed in `other`'s boundary: check
            // that the inward side is inside `other`, every corner lies on
            // `other`'s boundary, and no non-coplanar face of `other` crosses
            // this face's interior.
            let inward = [
                2.0 * sample[0] - probe[0],
                2.0 * sample[1] - probe[1],
                2.0 * sample[2] - probe[2],
            ];
            if point_in_solid(inward, other_leaf).0 != Some(true) {
                return None;
            }
            let (_, na, oa) = planar_convex(leaves, (owner, face))?;
            if !loop_points
                .iter()
                .all(|&p| super::membership::on_boundary(p, other_leaf))
            {
                return None;
            }
            let other_faces = other_leaf.boundary().faces().len();
            for other_face in 0..other_faces {
                let key = (other, other_face as u32);
                let (_, nb, ob) = planar_convex(leaves, key)?;
                let parallel = dot(na, nb).abs() >= 1.0 - 1.0e-6;
                let same_plane = parallel
                    && ((dot(na, nb) >= 0.0 && (oa - ob).abs() <= 1.0e-6)
                        || (dot(na, nb) < 0.0 && (oa + ob).abs() <= 1.0e-6));
                if same_plane {
                    continue;
                }
                if !zero_measure_contact(leaves, (owner, face), key) {
                    return None;
                }
            }
            crate::boolean::witness::event("cover", "whole_face_coplanar_enclosed");
            // @witness(cover.whole_face_coplanar_enclosed)
            Some(inside)
        }
        None => None,
    }
}

fn closed_edges_3d(points: &[P3]) -> impl Iterator<Item = (P3, P3)> + '_ {
    points.iter().copied().zip(
        points
            .iter()
            .copied()
            .skip(1)
            .chain(points.first().copied()),
    )
}

/// An authored face as a planar convex polygon (to rounding, 1e-6 mm), with
/// its unit normal and plane offset; `None` otherwise.
fn planar_convex(leaves: &[LeafSolid], key: (usize, u32)) -> Option<(Vec<P3>, P3, f64)> {
    let leaf = leaves.get(key.0)?;
    let boundary = leaf.boundary();
    let face = boundary.faces().get(key.1 as usize)?;
    let points: Vec<P3> = face
        .loop_()
        .iter()
        .map(|&v| boundary.vertices().get(v).copied())
        .collect::<Option<Vec<_>>>()?;
    if points.len() < 3 {
        return None;
    }
    let mut n = [0.0f64; 3];
    for (p, q) in closed_edges_3d(&points) {
        n[0] += (p[1] - q[1]) * (p[2] + q[2]);
        n[1] += (p[2] - q[2]) * (p[0] + q[0]);
        n[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    let length = dot(n, n).sqrt();
    if length.is_nan() || length <= 0.0 {
        return None;
    }
    let n = [n[0] / length, n[1] / length, n[2] / length];
    let p0 = points.first().copied()?;
    let offset = dot(n, p0);
    if points.iter().any(|p| (dot(n, *p) - offset).abs() > 1.0e-6) {
        return None;
    }
    // Convex: every turn has the same sense as the normal.
    const CONVEX_TURN_EPS: f64 = -1.0e-12; // H-3: dimensionless planar convexity turn floor
    let convex = closed_edges_3d(&points)
        .zip(points.iter().copied().cycle().skip(2))
        .all(|((a, b), c)| dot(cross(sub(b, a), sub(c, b)), n) >= CONVEX_TURN_EPS);
    convex.then_some((points, n, offset))
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The parameter interval of the line `origin + t dir` inside a convex
/// planar polygon (the line lies in the polygon's plane), or `None` if empty.
fn line_interval(points: &[P3], normal: P3, origin: P3, dir: P3) -> Option<(f64, f64)> {
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for (a, b) in closed_edges_3d(points) {
        let inward = cross(normal, sub(b, a));
        let num = dot(inward, sub(origin, a));
        let den = dot(inward, dir);
        if den.abs() <= 1.0e-15 {
            if num < -1.0e-9 {
                return None;
            }
            continue;
        }
        let t = -num / den;
        if den > 0.0 {
            lo = lo.max(t);
        } else {
            hi = hi.min(t);
        }
    }
    (lo <= hi).then_some((lo, hi))
}

/// Whether two planar convex faces meet only in a set of zero measure: a
/// point or a segment for transversal planes counts as zero only when the
/// shared segment has length <= 1e-6 mm; coplanar faces count as zero only
/// when their overlap has zero area (they share at most an edge or point).
fn zero_measure_contact(leaves: &[LeafSolid], a: (usize, u32), b: (usize, u32)) -> bool {
    let (Some((pa, na, oa)), Some((pb, nb, ob))) =
        (planar_convex(leaves, a), planar_convex(leaves, b))
    else {
        return false;
    };
    let axis = cross(na, nb);
    let sine = dot(axis, axis).sqrt();
    if sine <= 1.0e-9 {
        // Parallel planes: distinct planes never touch; coplanar faces touch
        // in zero measure only if their overlap area is zero.
        let same = if dot(na, nb) > 0.0 {
            (oa - ob).abs()
        } else {
            (oa + ob).abs()
        };
        if same > 1.0e-6 {
            return true;
        }
        // Overlap area: clip pb against pa (both convex, in pa's plane).
        let mut poly = pb.clone();
        for (p, q) in closed_edges_3d(&pa) {
            let inward = cross(na, sub(q, p));
            let side = |x: P3| dot(inward, sub(x, p));
            let mut next = Vec::new();
            for (s, e) in closed_edges_3d(&poly) {
                let (ds, de) = (side(s), side(e));
                if ds >= 0.0 {
                    next.push(s);
                }
                if (ds >= 0.0) != (de >= 0.0) {
                    let t = ds / (ds - de);
                    next.push([
                        s[0] + t * (e[0] - s[0]),
                        s[1] + t * (e[1] - s[1]),
                        s[2] + t * (e[2] - s[2]),
                    ]);
                }
            }
            poly = next;
            if poly.len() < 3 {
                return true;
            }
        }
        let mut area = [0.0f64; 3];
        for (p, q) in closed_edges_3d(&poly) {
            let c = cross(p, q);
            area = [area[0] + c[0], area[1] + c[1], area[2] + c[2]];
        }
        return dot(area, na).abs() / 2.0 <= 1.0e-9;
    }
    // Transversal planes: the shared segment on their intersection line.
    let dir = [axis[0] / sine, axis[1] / sine, axis[2] / sine];
    // A point on both planes: solve with the line direction as third row.
    let (n1, n2) = (na, nb);
    let det = dot(dir, cross(n1, n2));
    if det.abs() <= 1.0e-15 {
        return false;
    }
    let origin = {
        let t1 = cross(n2, dir);
        let t2 = cross(dir, n1);
        [
            (oa * t1[0] + ob * t2[0]) / det,
            (oa * t1[1] + ob * t2[1]) / det,
            (oa * t1[2] + ob * t2[2]) / det,
        ]
    };
    match (
        line_interval(&pa, na, origin, dir),
        line_interval(&pb, nb, origin, dir),
    ) {
        (Some((a0, a1)), Some((b0, b1))) => {
            let (lo, hi) = (a0.max(b0), a1.min(b1));
            if hi - lo <= 1.0e-6 {
                return true;
            }
            // A shared segment on a's own boundary (b's edge lying along a's
            // edge, e.g. a box's bottom edge on another box's top) does not
            // enter a's interior: a is not split by it.
            let middle = 0.5 * (lo + hi);
            let point = [
                origin[0] + middle * dir[0],
                origin[1] + middle * dir[1],
                origin[2] + middle * dir[2],
            ];
            closed_edges_3d(&pa).any(|(p, q)| {
                let e = sub(q, p);
                let e2 = dot(e, e);
                if e2.is_nan() || e2 <= 0.0 {
                    return false;
                }
                let t = (dot(sub(point, p), e) / e2).clamp(0.0, 1.0);
                let foot = [p[0] + t * e[0], p[1] + t * e[1], p[2] + t * e[2]];
                let gap = sub(point, foot);
                dot(gap, gap).sqrt() <= 1.0e-6
            })
        }
        _ => true,
    }
}

/// Whether leaf `other` touches planar convex face `a` only from one side:
/// every face of `other` that meets `a` other than in zero measure has all
/// its vertices (a curved face: its control points) in the same closed
/// half-space of `a`'s plane, not all on the plane. A point is on the plane
/// only when it coincides with it exactly (`incidence::exact_at`); a point
/// within the band but not exactly on it is real geometry on its side.
fn one_sided_touch(leaves: &[LeafSolid], a: (usize, u32), other: usize) -> bool {
    let Some((_, na, oa)) = planar_convex(leaves, a) else {
        return false;
    };
    let Some(leaf) = leaves.get(other) else {
        return false;
    };
    let mut sense = 0i8;
    for face in 0..leaf.boundary().faces().len() {
        let key = (other, face as u32);
        let points = match planar_convex(leaves, key) {
            Some((points, _, _)) => {
                if zero_measure_contact(leaves, a, key) {
                    continue;
                }
                points
            }
            // A curved face with positive weights lies in the convex hull of
            // its control points, so their side bounds the face's side.
            None => match leaf.boundary().faces().get(face).and_then(|f| f.net()) {
                Some(net) if net.weights().iter().all(|w| *w > 0.0) => net.points().to_vec(),
                _ => return false,
            },
        };
        let on = |p: &P3| super::incidence::exact_at(&[*p]);
        let above = points.iter().any(|p| dot(na, *p) - oa > on(p));
        let below = points.iter().any(|p| dot(na, *p) - oa < -on(p));
        let here = match (above, below) {
            (true, false) => 1,
            (false, true) => -1,
            _ => return false,
        };
        if sense != 0 && sense != here {
            return false;
        }
        sense = here;
    }
    sense != 0
}

/// The stable label of the exclusion cause the decision resolved.
fn cause_label(detail: &str) -> String {
    if detail.contains("no_arcs") {
        "no_arcs".to_string()
    } else if detail.contains("coincides with another input leaf") {
        "coincident".to_string()
    } else if detail.contains("disconnected cover component") {
        "disconnected".to_string()
    } else if detail.contains("singular") {
        "singular".to_string()
    } else if detail.contains("trace crosses the cell") {
        "trace-crossed".to_string()
    } else {
        "carrier-refused".to_string()
    }
}

/// The incident-leaf indicator `I(F)`: the single bit of the leaf whose
/// authored boundary the whole face lies on.
fn incidence_bits(leaves: usize, leaf: usize) -> Vec<bool> {
    (0..leaves).map(|index| index == leaf).collect()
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
    use super::*;
    use crate::boolean::nary::{CarrierClass, LeafBoundary};

    fn cube(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> Result<LeafSolid, String> {
        let corners = vec![
            [lo[0], lo[1], lo[2]],
            [hi[0], lo[1], lo[2]],
            [hi[0], hi[1], lo[2]],
            [lo[0], hi[1], lo[2]],
            [lo[0], lo[1], hi[2]],
            [hi[0], lo[1], hi[2]],
            [hi[0], hi[1], hi[2]],
            [lo[0], hi[1], hi[2]],
        ];
        let quads = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ];
        let boundary = LeafBoundary::from_parts(
            corners,
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .must("closed oriented box")?;
        Ok(LeafSolid::from_boundary(leaf as u64, boundary))
    }

    #[test]
    fn zero_measure_contact_separates_touching_from_overlapping() -> Result<(), String> {
        // Faces: 1 = top (z = hi), 3 = x = hi side, 5 = x = lo side.
        // Corner touch: box 1 starts exactly at box 0's (1,1,1) corner.
        let corner = [cube(0, [0.0; 3], [1.0; 3])?, cube(1, [1.0; 3], [2.0; 3])?];
        // Box 0's top (z = 1) and box 1's bottom (face 0, z = 1) are coplanar
        // and share only the corner point: zero measure.
        assert!(zero_measure_contact(&corner, (0, 1), (1, 0)));
        // Box 0's x = 1 side and box 1's x = 1 side (face 5): coplanar, one point.
        assert!(zero_measure_contact(&corner, (0, 3), (1, 5)));
        // Flush with a shared area: box 1 sits on half of box 0's top.
        let flush = [
            cube(0, [0.0; 3], [1.0; 3])?,
            cube(1, [0.5, 0.5, 1.0], [1.5, 1.5, 2.0])?,
        ];
        assert!(
            !zero_measure_contact(&flush, (0, 1), (1, 0)),
            "a shared area is not zero measure"
        );
        // An edge of box 1 lying on box 0's top: box 1's x = lo side (face 5)
        // meets box 0's top along a segment on face 5's own bottom edge, so
        // face 5's interior is untouched; box 0's top IS crossed (the segment
        // runs through its interior).
        let edge_on = [
            cube(0, [0.0; 3], [1.0; 3])?,
            cube(1, [0.5, 0.2, 1.0], [1.5, 0.8, 2.0])?,
        ];
        assert!(
            zero_measure_contact(&edge_on, (1, 5), (0, 1)),
            "a contact on the face's own edge"
        );
        assert!(
            !zero_measure_contact(&edge_on, (0, 1), (1, 5)),
            "the same segment crosses the top's interior"
        );
        // Box 1 rotated 45 degrees about z with its vertical edge in box 0's
        // x = 1 side: it touches from outside (one-sided); moved 0.1 inward
        // it cuts the side (straddles).
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let diamond = |shift: f64| -> Result<LeafSolid, String> {
            let c = 1.0 + h - shift;
            let corners = vec![
                [c - h, 0.5, 0.2],
                [c, 0.5 - h, 0.2],
                [c + h, 0.5, 0.2],
                [c, 0.5 + h, 0.2],
                [c - h, 0.5, 0.8],
                [c, 0.5 - h, 0.8],
                [c + h, 0.5, 0.8],
                [c, 0.5 + h, 0.8],
            ];
            let quads = [
                [0, 3, 2, 1],
                [4, 5, 6, 7],
                [0, 1, 5, 4],
                [1, 2, 6, 5],
                [2, 3, 7, 6],
                [3, 0, 4, 7],
            ];
            let boundary = LeafBoundary::from_parts(
                corners,
                quads
                    .iter()
                    .map(|q| (q.to_vec(), vec![CarrierClass::Line; 4]))
                    .collect(),
            )
            .must("closed oriented prism")?;
            Ok(LeafSolid::from_boundary(1, boundary))
        };
        let touch = [cube(0, [0.0; 3], [1.0; 3])?, diamond(0.0)?];
        assert!(
            one_sided_touch(&touch, (0, 3), 1),
            "an edge resting on the face"
        );
        let cut = [cube(0, [0.0; 3], [1.0; 3])?, diamond(0.1)?];
        assert!(
            !one_sided_touch(&cut, (0, 3), 1),
            "a prism cutting the face"
        );
        // Transversal crossing: a side of box 1 cuts box 0's top through its interior.
        let crossing = [
            cube(0, [0.0; 3], [1.0; 3])?,
            cube(1, [0.5, 0.2, 0.5], [1.5, 0.8, 1.5])?,
        ];
        assert!(
            !zero_measure_contact(&crossing, (0, 1), (1, 5)),
            "an interior crossing is not zero measure"
        );
        Ok(())
    }
}
