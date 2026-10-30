#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! R4-classify: the graph classification of the arrangement 2-cells
//! (`realize.yaml`, T3).
//!
//! RZ-38 lands the body. Every fragment is seeded by evaluating each leaf's
//! membership predicate on the fragment's recorded sub-loop: the owning leaf's
//! inward side is material by the outward-ordered authored loop, and every
//! other leaf contributes the strict inside/outside bit of the seed point.
//! Membership is a certified ray parity over the leaf's closed authored
//! boundary; a seed that lands on that boundary is uncertifiable and refuses
//! typed (`SeedUncertified`) rather than guessing.
//!
//! The classification then obeys T3's two invariants, checked over the
//! fragment adjacency R3's 1-cell records carry:
//!
//! * `σ⁺ = σ⁻ △ I(F)` for every fragment (the composition signature), and
//! * adjacent fragments of one leaf classify identically, so every cycle in
//!   the adjacency graph has zero net flip per bit (cycle parity zero).
//!
//! RZ-40 de-branching: the classifier consumes only the carrier-agnostic
//! `Fragments`/`LeafSolid` seam values. The carrier is consulted only through
//! [`super::nary::eval_fragment_face`], and the body never matches on a surface
//! kind: a spline trace and an analytic trace take the same classification
//! path.

use std::collections::BTreeMap;

use truck_epistemics::realize::{Backing, Cause, Evidence, RefusalKind};

use truck_base::cgmath64::Point3;
use truck_geometry::prelude::{ParametricSurface, SearchNearestParameter};

use super::boolfn::Signature;
use super::nary::{
    eval_fragment_face, CellSegmentSource, FragmentGeometry, Fragments, LeafBoundary, LeafSolid,
};
use super::select::{FragmentSignature, Signatures};

/// One point in the part-local frame.
type Point = [f64; 3];

/// The dimensionless ray direction (the same fixed non-axis direction R1 uses
/// so axis-aligned authored solids do not produce grazing hits).
const RAY_DIRECTION: Point = [1.0, 0.000_976_562_5, 0.000_244_140_625];

/// Dimensionless barycentric/plane slack for "the seed is on the boundary".
const BOUNDARY_SLACK: f64 = 1.0e-9;

/// Dimensionless ray/edge determinant floor.
const RAY_DETERMINANT_FLOOR: f64 = 1.0e-12;

/// The relative boundary-proximity band (H-3: dimensionless times the leaf's
/// own extent, never an absolute length interned in a tolerance table).
const BOUNDARY_BAND: f64 = 1.0e-9;

/// One side signature per arrangement 2-cell (T3).
///
/// Seeds every fragment from single-leaf membership over its recorded sub-loop,
/// proves the composition signature and the adjacency cycle parity, and returns
/// the `Signatures` view R5 consumes unchanged.
// @theorem T3
pub fn nary_classify(fragments: &Fragments, leaves: &[LeafSolid]) -> Result<Signatures, Cause> {
    let mut sides: Vec<FragmentSignature> = Vec::with_capacity(fragments.len());
    let pieces = fragment_pieces(fragments);
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            return Err(seed_uncertified(
                index,
                "the fragment carries no R3 geometry to seed",
            ));
        };
        let owner = geometry.provenance().leaf();
        let Some(leaf) = leaves.get(owner) else {
            return Err(seed_uncertified(
                index,
                "the fragment provenance names a leaf outside the input",
            ));
        };
        let split = pieces
            .get(&(owner, geometry.provenance().face()))
            .is_some_and(|count| *count > 1);
        let candidates = seed_candidates(leaf, geometry, split);
        if candidates.is_empty() {
            return Err(seed_uncertified(
                index,
                &format!(
                    "leaf {owner} face {} split={split} loops={} vertices={} has no interior seed candidate",
                    geometry.provenance().face(),
                    geometry.loops().len(),
                    geometry.vertices().len()
                ),
            ));
        }
        let incident = incident_signature(leaves.len(), owner);
        if !same_signature(fragment.incident(), &incident) {
            return Err(parity(
                index,
                index,
                "the fragment's incident indicator disagrees with its provenance",
            ));
        }
        let minus = seed_signature(index, owner, &candidates, leaves)?;
        let plus = xor_signature(&minus, &incident);
        sides.push(FragmentSignature::new(minus, plus));
    }

    let signatures = Signatures::new(sides);
    // T3's cycle condition: every 1-cell adjacency pair must carry the same
    // side classification, so the XOR of flips around any cycle is zero.
    for (left, right, shared) in adjacency_pairs(fragments) {
        let (Some(a), Some(b)) = (signatures.get(left), signatures.get(right)) else {
            return Err(parity(
                left,
                right,
                "an adjacency endpoint has no side signature",
            ));
        };
        if !same_signature(a.minus(), b.minus()) || !same_signature(a.plus(), b.plus()) {
            let census = classify_census(fragments, leaves);
            for index in [left, right] {
                if let Some(row) = census.fragments.get(index) {
                    eprintln!(
                        "G-2 debug pair {index}: leaf={} face={} seed={:?} minus={:?} plus={:?} inside={}",
                        row.owner, row.face, row.seed, row.minus, row.plus, row.inside_own_loop
                    );
                    if let Some(face) = leaves
                        .get(row.owner)
                        .and_then(|leaf| leaf.boundary().faces().get(row.face as usize))
                    {
                        let uvs = face.net().map(|net| net.loop_uv().to_vec());
                        eprintln!(
                            "G-2 debug face {} loop={:?} uv={:?}",
                            row.face,
                            face.loop_(),
                            uvs
                        );
                    }
                    if let Some(geometry) = fragments
                        .get(index)
                        .and_then(|fragment| fragment.geometry())
                    {
                        eprintln!(
                            "G-2 debug geom {} loops={:?} ids={:?} sources={:?} vertices={:?}",
                            index,
                            geometry.loops(),
                            geometry.ids(),
                            geometry.edge_sources(),
                            geometry.vertices()
                        );
                    }
                }
            }
            return Err(parity(
                left,
                right,
                &format!(
                    "adjacent fragments classify different sides across authored 1-cell {:?}",
                    shared
                ),
            ));
        }
    }
    Ok(signatures)
}

/// The incident-leaf indicator `I(F)` of a fragment on `owner`.
fn incident_signature(leaves: usize, owner: usize) -> Signature {
    let bits: Vec<bool> = (0..leaves).map(|index| index == owner).collect();
    Signature::from_bits(&bits)
}

/// The `σ⁻` side signature: the owning leaf's inward side is material, and
/// every other leaf contributes the strict membership of a certified seed.
fn seed_signature(
    fragment: usize,
    owner: usize,
    candidates: &[Point],
    leaves: &[LeafSolid],
) -> Result<Signature, Cause> {
    if candidates.is_empty() {
        return Err(seed_uncertified(
            fragment,
            "the fragment's recorded sub-loop has no finite seed point",
        ));
    }
    for &seed in candidates {
        let mut bits: Vec<bool> = Vec::with_capacity(leaves.len());
        let mut certified = true;
        for (index, leaf) in leaves.iter().enumerate() {
            if index == owner {
                bits.push(true);
                continue;
            }
            match leaf_membership(seed, leaf) {
                Some(inside) => bits.push(inside),
                None => {
                    certified = false;
                    break;
                }
            }
        }
        if certified {
            return Ok(Signature::from_bits(&bits));
        }
    }
    Err(seed_uncertified(
        fragment,
        "every candidate seed lies on, or cannot be certified against, another leaf boundary",
    ))
}

/// The ordered seed candidates of one fragment.
///
/// The carrier owns the face's parameterization: on a whole face its centre is
/// the first candidate. On a split face that centre can lie outside the
/// fragment, so the first candidate is an interior point of the fragment's own
/// sub-loop; the sub-loop centroids that fall outside the fragment are dropped.
/// A cell the carrier family does not cover still classifies from the recorded
/// sub-loop centroids (the membership predicate is the closed authored
/// boundary, not a surface-kind branch).
fn seed_candidates(leaf: &LeafSolid, geometry: &FragmentGeometry, split: bool) -> Vec<Point> {
    let mut candidates = Vec::new();
    if split {
        if let Some(seed) = geometry.seed() {
            candidates.push(seed);
        } else if let Some(seed) = interior_seed(leaf, geometry) {
            candidates.push(seed);
        }
        candidates.extend(
            candidate_seeds(geometry)
                .into_iter()
                .filter(|seed| point_in_fragment(*seed, geometry.vertices(), geometry.loops())),
        );
    } else {
        if let Ok(point) = eval_fragment_face(leaf, geometry.provenance(), [0.5, 0.5]) {
            if point.iter().all(|coordinate| coordinate.is_finite()) {
                candidates.push(point);
            }
        }
        candidates.extend(candidate_seeds(geometry));
    }
    candidates
}

/// The candidate seed points of a fragment: the centroid of each recorded
/// sub-loop. They are exact averages of the fragment's authored sub-vertices,
/// so no tolerance interning enters the identity.
fn candidate_seeds(geometry: &FragmentGeometry) -> Vec<Point> {
    let mut seeds = Vec::new();
    let vertices = geometry.vertices();
    for loop_ in geometry.loops() {
        let mut sum = [0.0f64; 3];
        let mut count = 0usize;
        let mut finite = true;
        for &index in loop_ {
            let Some(vertex) = vertices.get(index) else {
                finite = false;
                break;
            };
            if !vertex.iter().all(|coordinate| coordinate.is_finite()) {
                finite = false;
                break;
            }
            for (slot, coordinate) in sum.iter_mut().zip(vertex.iter()) {
                *slot += coordinate;
            }
            count += 1;
        }
        if finite && count > 0 {
            let scale = count as f64;
            seeds.push([sum[0] / scale, sum[1] / scale, sum[2] / scale]);
        }
    }
    seeds
}

/// Strict membership of one point in one closed authored leaf: `Some(true)` or
/// `Some(false)` when the ray parity is certified, `None` when the point lies
/// on the leaf boundary (the parity is undefined there, so the seed is
/// uncertifiable).
fn leaf_membership(point: Point, leaf: &LeafSolid) -> Option<bool> {
    let boundary = leaf.boundary();
    let band = BOUNDARY_BAND * boundary_extent(boundary);
    if point_on_boundary(point, boundary, band) {
        return None;
    }
    Some(ray_parity(point, boundary))
}

/// The closed authored leaf's extent scale (its bbox diagonal, at least one).
fn boundary_extent(boundary: &LeafBoundary) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for vertex in boundary.vertices() {
        for (axis, coordinate) in vertex.iter().enumerate() {
            if let (Some(low), Some(high)) = (lo.get_mut(axis), hi.get_mut(axis)) {
                *low = low.min(*coordinate);
                *high = high.max(*coordinate);
            }
        }
    }
    let mut squared = 0.0;
    for axis in 0..3 {
        let (Some(low), Some(high)) = (lo.get(axis), hi.get(axis)) else {
            return 1.0;
        };
        let span = high - low;
        if span.is_finite() {
            squared += span * span;
        }
    }
    squared.sqrt().max(1.0)
}

/// Whether `point` lies in the closed boundary surface within `band` (a
/// conservative test: the seed is refused if it cannot be strictly placed).
fn point_on_boundary(point: Point, boundary: &LeafBoundary, band: f64) -> bool {
    for face in boundary.faces() {
        let Some(points) = face_points(boundary, face.loop_()) else {
            continue;
        };
        let Some(&first) = points.first() else {
            continue;
        };
        let mut index = 1usize;
        while let (Some(&second), Some(&third)) = (points.get(index), points.get(index + 1)) {
            if point_near_triangle(point, first, second, third, band) {
                return true;
            }
            index += 1;
        }
    }
    false
}

/// The odd/even ray parity of one point against the closed boundary's fan
/// triangulation.
fn ray_parity(point: Point, boundary: &LeafBoundary) -> bool {
    let mut hits = 0usize;
    for face in boundary.faces() {
        let Some(points) = face_points(boundary, face.loop_()) else {
            continue;
        };
        let Some(&first) = points.first() else {
            continue;
        };
        let mut index = 1usize;
        while let (Some(&second), Some(&third)) = (points.get(index), points.get(index + 1)) {
            if ray_hits_triangle(point, RAY_DIRECTION, first, second, third) {
                hits += 1;
            }
            index += 1;
        }
    }
    hits % 2 == 1
}

/// The world points of one authored face loop.
fn face_points<'a>(boundary: &'a LeafBoundary, loop_: &'a [usize]) -> Option<Vec<Point>> {
    let mut points = Vec::with_capacity(loop_.len());
    for &index in loop_ {
        points.push(*boundary.vertices().get(index)?);
    }
    Some(points)
}

/// The fragment adjacency implied by R3's authored 1-cell records: two
/// fragments are adjacent when, within one owning leaf, they use the same
/// authored-boundary undirected 1-cell exactly once each.
///
/// Intersection-arc (`Trace`) 1-cells are deliberately excluded: across an arc
/// the other operand's membership bit legitimately flips, so an arc cannot be
/// a same-side adjacency edge. The census records the arc-flip check separately
/// (`arc_flip_ok`).
fn adjacency_pairs(fragments: &Fragments) -> Vec<(usize, usize, (u64, u64))> {
    let mut uses: BTreeMap<(usize, u64, u64), Vec<usize>> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let owner = geometry.provenance().leaf();
        for ((from, to), source) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter().copied())
        {
            if from == to || source != CellSegmentSource::FaceBoundary {
                continue;
            }
            let key = if from < to {
                (owner, from, to)
            } else {
                (owner, to, from)
            };
            uses.entry(key).or_default().push(index);
        }
    }
    let mut pairs = Vec::new();
    for (key, members) in uses {
        if members.len() != 2 {
            continue;
        }
        if let (Some(&left), Some(&right)) = (members.first(), members.get(1)) {
            if left != right {
                pairs.push((left, right, (key.1, key.2)));
            }
        }
    }
    pairs
}

/// The fragment pieces per `(leaf, face)`: how many fragments share one
/// authored face. A face with more than one piece needs an own-sub-loop seed.
fn fragment_pieces(fragments: &Fragments) -> BTreeMap<(usize, u32), usize> {
    let mut pieces: BTreeMap<(usize, u32), usize> = BTreeMap::new();
    for fragment in fragments.fragments() {
        if let Some(geometry) = fragment.geometry() {
            *pieces
                .entry((geometry.provenance().leaf(), geometry.provenance().face()))
                .or_insert(0) += 1;
        }
    }
    pieces
}

/// An interior point of a fragment's own outer sub-loop, evaluated back onto
/// the owning face's surface, together with the loop membership check.
///
/// The current centroid of the whole authored face (the pre-G-3 seed) lies
/// outside one piece of every split face. This picks the centroid of the
/// largest interior triangle of the fragment's own sub-loop triangulation, so
/// the point is strictly inside that sub-loop; it removes holes from the
/// candidate set. A point that does not project onto the face is still returned
/// (its membership is decided against the closed authored boundary, never a
/// surface-kind branch), but a projected point is preferred.
fn interior_seed(leaf: &LeafSolid, geometry: &FragmentGeometry) -> Option<Point> {
    let vertices = geometry.vertices();
    let Some(outer) = geometry.loops().first() else {
        return None;
    };
    let points: Vec<Point> = outer
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    if points.len() != outer.len() {
        return None;
    }
    let triangles = super::nassemble::triangulate_loop(&points);
    let mut best: Option<(f64, Point)> = None;
    for triangle in triangles {
        let (Some(&a), Some(&b), Some(&c)) = (
            points.get(triangle[0]),
            points.get(triangle[1]),
            points.get(triangle[2]),
        ) else {
            continue;
        };
        let area = triangle_area(a, b, c);
        if !area.is_finite() || area <= 0.0 {
            continue;
        }
        let centroid = [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ];
        if !point_in_fragment(centroid, vertices, geometry.loops()) {
            continue;
        }
        if best.is_none_or(|(current, _)| area > current) {
            best = Some((area, centroid));
        }
    }
    let raw = if let Some((_, point)) = best {
        point
    } else {
        eprintln!(
            "G-2 debug seed face {} points={:?} triangles={}",
            geometry.provenance().face(),
            points,
            super::nassemble::triangulate_loop(&points).len()
        );
        // A degenerate ear-clipping projection (a collinear or nearly planar
        // sliver): fall back to the loop centroid when it is inside.
        let mut sum = [0.0f64; 3];
        for point in &points {
            for (slot, coordinate) in sum.iter_mut().zip(point.iter()) {
                *slot += coordinate;
            }
        }
        let scale = points.len() as f64;
        let centroid = [sum[0] / scale, sum[1] / scale, sum[2] / scale];
        if !point_in_fragment(centroid, vertices, geometry.loops()) {
            return None;
        }
        centroid
    };
    Some(project_seed(leaf, geometry.provenance(), raw).unwrap_or(raw))
}

/// Evaluate one model point back onto the owning authored face, when the exact
/// face surface can be built and inverted. Falls back to the raw point at the
/// call site.
fn project_seed(leaf: &LeafSolid, provenance: super::nary::FaceRef, point: Point) -> Option<Point> {
    let face = super::float_cover::face_surface(leaf, provenance).ok()?;
    let target = Point3::new(point[0], point[1], point[2]);
    let (u, v) = face.surface.search_nearest_parameter(target, None, 20)?;
    let projected = face.surface.subs(u, v);
    let out = [projected.x, projected.y, projected.z];
    out.iter().all(|coordinate| coordinate.is_finite()).then_some(out)
}

fn triangle_area(a: Point, b: Point, c: Point) -> f64 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    0.5 * cross(ab, ac).iter().map(|value| value * value).sum::<f64>().sqrt()
}

/// Whether a point is inside the fragment's outer sub-loop and outside every
/// hole loop, projected onto the loop's best-fit plane.
pub(crate) fn point_in_fragment(seed: Point, vertices: &[[f64; 3]], loops: &[Vec<usize>]) -> bool {
    let Some(outer) = loops.first() else {
        return false;
    };
    if !point_in_loop(seed, vertices, outer) {
        return false;
    }
    for hole in loops.iter().skip(1) {
        if point_in_loop(seed, vertices, hole) {
            return false;
        }
    }
    true
}

fn point_in_loop(seed: Point, vertices: &[[f64; 3]], loop_: &[usize]) -> bool {
    let points: Vec<Point> = loop_
        .iter()
        .filter_map(|index| vertices.get(*index).copied())
        .collect();
    if points.len() < 3 {
        return false;
    }
    let normal = newell(points.as_slice());
    let drop_axis = {
        let components = [normal[0], normal[1], normal[2]];
        let mut axis = 0usize;
        let mut best = components[0].abs();
        for (candidate, value) in components.iter().enumerate() {
            if value.abs() > best {
                best = value.abs();
                axis = candidate;
            }
        }
        axis
    };
    let project = |point: Point| -> [f64; 2] {
        match drop_axis {
            0 => [point[1], point[2]],
            1 => [point[0], point[2]],
            _ => [point[0], point[1]],
        }
    };
    let seed2 = project(seed);
    let mut inside = false;
    let count = points.len();
    for index in 0..count {
        let (Some(&current), Some(&next)) = (points.get(index), points.get((index + 1) % count))
        else {
            continue;
        };
        let a = project(current);
        let b = project(next);
        if (a[1] > seed2[1]) != (b[1] > seed2[1]) {
            let intersection =
                a[0] + (seed2[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if seed2[0] < intersection {
                inside = !inside;
            }
        }
    }
    inside
}

fn newell(points: &[[f64; 3]]) -> Point {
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

/// Whether two signatures agree on every bit either carries.
fn same_signature(left: &Signature, right: &Signature) -> bool {
    let width = left.width().max(right.width());
    (0..width).all(|bit| left.bit(bit) == right.bit(bit))
}

/// The composition `σ⁻ △ I(F)`.
fn xor_signature(left: &Signature, right: &Signature) -> Signature {
    let width = left.width().max(right.width()).max(64);
    let bits: Vec<bool> = (0..width)
        .map(|bit| left.bit(bit) ^ right.bit(bit))
        .collect();
    Signature::from_bits(&bits)
}

/// The typed uncertifiable seed refusal (R4, §6.3 kind 5).
fn seed_uncertified(fragment: usize, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::SeedUncertified,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R4-classify".to_string()),
            predicate: Some(format!("fragment {fragment}: {detail}")),
            ..Evidence::default()
        },
        partial: None,
    }
}

/// The typed parity refusal (R4, §6.3 kind 4).
fn parity(left: usize, right: usize, detail: &str) -> Cause {
    Cause::Local {
        backing: Backing::Inconclusive,
        kind: RefusalKind::ClassificationParity,
        leaves: Vec::new(),
        evidence: Evidence {
            residual: Some("R4-classify".to_string()),
            predicate: Some(format!("fragments {left} and {right}: {detail}")),
            ..Evidence::default()
        },
        partial: None,
    }
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Whether `point` is within `band` of the closed triangle, inclusive of its
/// edges and vertices.
fn point_near_triangle(point: Point, a: Point, b: Point, c: Point, band: f64) -> bool {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let normal = cross(ab, ac);
    let normal2 = dot(normal, normal);
    if normal2 <= 0.0 {
        return false;
    }
    let offset = dot(sub(point, a), normal);
    if offset * offset > band * band * normal2 {
        return false;
    }
    let ap = sub(point, a);
    let d00 = dot(ab, ab);
    let d01 = dot(ab, ac);
    let d11 = dot(ac, ac);
    let d20 = dot(ap, ab);
    let d21 = dot(ap, ac);
    let denominator = d00 * d11 - d01 * d01;
    if denominator.abs() <= 0.0 {
        return false;
    }
    let v = (d11 * d20 - d01 * d21) / denominator;
    let w = (d00 * d21 - d01 * d20) / denominator;
    let u = 1.0 - v - w;
    u >= -BOUNDARY_SLACK && v >= -BOUNDARY_SLACK && w >= -BOUNDARY_SLACK
}

/// Moller-Trumbore ray/triangle intersection (a strictly positive hit).
fn ray_hits_triangle(origin: Point, direction: Point, a: Point, b: Point, c: Point) -> bool {
    let edge1 = sub(b, a);
    let edge2 = sub(c, a);
    let h = cross(direction, edge2);
    let determinant = dot(edge1, h);
    if determinant.abs() <= RAY_DETERMINANT_FLOOR {
        return false;
    }
    let inverse = 1.0 / determinant;
    let s = sub(origin, a);
    let u = inverse * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, edge1);
    let v = inverse * dot(direction, q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let t = inverse * dot(edge2, q);
    t > RAY_DETERMINANT_FLOOR
}

// ---------------------------------------------------------------------------
// GM-1: the non-refusing classifier census (measurement only).
//
// The production `nary_classify` above stops at the first parity disagreement.
// This census runs the identical seed rule and the identical adjacency rule
// without refusing, so every fragment's side signature and every disagreeing
// adjacent pair can be itemized. It reads the same private helpers; it never
// changes a production value.
// ---------------------------------------------------------------------------

/// The non-refusing seed census of one fragment.
#[derive(Clone, Debug, PartialEq)]
pub struct FragmentSeedCensus {
    /// The fragment index in R3 order.
    pub fragment: usize,
    /// The owning leaf.
    pub owner: usize,
    /// The owning authored face.
    pub face: u32,
    /// Every candidate seed, in the production order (face centre first, then
    /// the recorded sub-loop centroids).
    pub candidates: Vec<Point>,
    /// The index of the first candidate the production rule would certify.
    pub chosen: Option<usize>,
    /// The chosen seed point.
    pub seed: Option<Point>,
    /// Whether a certified seed was found at all.
    pub certified: bool,
    /// The `σ⁻` side signature, when a seed certified.
    pub minus: Option<Signature>,
    /// The `σ⁺` side signature, when a seed certified.
    pub plus: Option<Signature>,
    /// The incident-leaf indicator `I(F)`.
    pub incident: Signature,
    /// Whether the fragment's recorded incident indicator agrees with its
    /// provenance.
    pub incident_agrees: bool,
    /// Whether the chosen seed lies inside the fragment's own sub-loop (I2).
    pub inside_own_loop: bool,
}

/// The non-refusing adjacency census of one undirected 1-cell pair.
#[derive(Clone, Debug, PartialEq)]
pub struct AdjacencyCensus {
    /// The first fragment of the pair.
    pub left: usize,
    /// The second fragment of the pair.
    pub right: usize,
    /// The shared undirected 1-cell identity `(lo, hi)` with `lo < hi`.
    pub shared: (u64, u64),
    /// The R2 source of the shared 1-cell.
    pub source: CellSegmentSource,
    /// Whether `σ⁻` disagrees.
    pub minus_disagrees: bool,
    /// Whether `σ⁺` disagrees.
    pub plus_disagrees: bool,
    /// Whether this is an authored-edge pair whose sides disagree (the T3
    /// refusal condition). Arc pairs are excluded from same-side adjacency.
    pub disagrees: bool,
    /// For an arc 1-cell, whether exactly the other operand's bit flips across
    /// it (the stronger invariant R4 checks separately).
    pub arc_flip_ok: Option<bool>,
}

/// The whole non-refusing R4 census.
#[derive(Clone, Debug, PartialEq)]
pub struct ClassifierCensus {
    /// One row per fragment, index-aligned with `Fragments`.
    pub fragments: Vec<FragmentSeedCensus>,
    /// Every adjacent pair found by the production adjacency rule.
    pub pairs: Vec<AdjacencyCensus>,
}

/// Runs the production seed and adjacency rules without refusing, recording
/// every candidate, the chosen seed, both side signatures and every pair.
///
/// The formulas are exactly those of [`nary_classify`]: the first candidate is
/// `eval_fragment_face(leaf, provenance, [0.5, 0.5])` when it is finite, then
/// the centroid of every recorded sub-loop; a candidate is accepted when
/// [`leaf_membership`] certifies it against every other leaf. Adjacency is the
/// production [`adjacency_pairs`] rule. Nothing here decides; the census only
/// reports.
pub fn classify_census(fragments: &Fragments, leaves: &[LeafSolid]) -> ClassifierCensus {
    let pieces = fragment_pieces(fragments);
    let mut rows: Vec<FragmentSeedCensus> = Vec::with_capacity(fragments.len());
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let mut row = FragmentSeedCensus {
            fragment: index,
            owner: 0,
            face: 0,
            candidates: Vec::new(),
            chosen: None,
            seed: None,
            certified: false,
            minus: None,
            plus: None,
            incident: Signature::default(),
            incident_agrees: true,
            inside_own_loop: false,
        };
        let Some(geometry) = fragment.geometry() else {
            rows.push(row);
            continue;
        };
        let owner = geometry.provenance().leaf();
        row.owner = owner;
        row.face = geometry.provenance().face();
        let Some(leaf) = leaves.get(owner) else {
            rows.push(row);
            continue;
        };
        let split = pieces
            .get(&(owner, geometry.provenance().face()))
            .is_some_and(|count| *count > 1);
        let candidates = seed_candidates(leaf, geometry, split);
        row.candidates = candidates.clone();
        let incident = incident_signature(leaves.len(), owner);
        row.incident_agrees = same_signature(fragment.incident(), &incident);
        row.incident = incident.clone();
        let (minus, chosen) = seed_signature_census(owner, &candidates, leaves);
        if let Some(minus) = minus {
            row.chosen = chosen;
            row.seed = chosen.and_then(|slot| candidates.get(slot).copied());
            row.certified = true;
            row.inside_own_loop = row.seed.is_some_and(|seed| {
                point_in_fragment(seed, geometry.vertices(), geometry.loops())
            });
            row.plus = Some(xor_signature(&minus, &incident));
            row.minus = Some(minus);
        }
        rows.push(row);
    }

    let mut pairs = Vec::new();
    for (left, right, shared, source) in adjacency_pairs_with_key(fragments) {
        let (Some(a), Some(b)) = (rows.get(left), rows.get(right)) else {
            continue;
        };
        let minus_disagrees = match (a.minus.as_ref(), b.minus.as_ref()) {
            (Some(left), Some(right)) => !same_signature(left, right),
            _ => false,
        };
        let plus_disagrees = match (a.plus.as_ref(), b.plus.as_ref()) {
            (Some(left), Some(right)) => !same_signature(left, right),
            _ => false,
        };
        let same_side = source == CellSegmentSource::FaceBoundary;
        let arc_flip_ok = (source == CellSegmentSource::Trace).then(|| {
            matches!(
                (a.minus.as_ref(), b.minus.as_ref()),
                (Some(left), Some(right))
                    if arc_flip_holds(left, right, a.owner, leaves.len())
            )
        });
        pairs.push(AdjacencyCensus {
            left,
            right,
            shared,
            source,
            minus_disagrees,
            plus_disagrees,
            disagrees: same_side && (minus_disagrees || plus_disagrees),
            arc_flip_ok,
        });
    }
    ClassifierCensus {
        fragments: rows,
        pairs,
    }
}

/// Whether two fragments separated by an intersection arc differ in exactly the
/// other operand's membership bit (the owner bit and every other bit agree).
fn arc_flip_holds(left: &Signature, right: &Signature, owner: usize, leaves: usize) -> bool {
    (0..leaves).all(|bit| {
        if bit == owner {
            left.bit(bit) == right.bit(bit)
        } else {
            left.bit(bit) != right.bit(bit)
        }
    })
}

/// The census form of [`seed_signature`]: the first certifying candidate and
/// its side signature, or `None` when no candidate certifies.
fn seed_signature_census(
    owner: usize,
    candidates: &[Point],
    leaves: &[LeafSolid],
) -> (Option<Signature>, Option<usize>) {
    for (slot, &seed) in candidates.iter().enumerate() {
        let mut bits: Vec<bool> = Vec::with_capacity(leaves.len());
        let mut certified = true;
        for (index, leaf) in leaves.iter().enumerate() {
            if index == owner {
                bits.push(true);
                continue;
            }
            match leaf_membership(seed, leaf) {
                Some(inside) => bits.push(inside),
                None => {
                    certified = false;
                    break;
                }
            }
        }
        if certified {
            return (Some(Signature::from_bits(&bits)), Some(slot));
        }
    }
    (None, None)
}

/// The production adjacency rule, additionally returning the shared identity.
fn adjacency_pairs_with_key(
    fragments: &Fragments,
) -> Vec<(usize, usize, (u64, u64), CellSegmentSource)> {
    let mut uses: BTreeMap<(usize, u64, u64), Vec<(usize, CellSegmentSource)>> = BTreeMap::new();
    for (index, fragment) in fragments.fragments().iter().enumerate() {
        let Some(geometry) = fragment.geometry() else {
            continue;
        };
        let owner = geometry.provenance().leaf();
        for ((from, to), source) in geometry
            .edges()
            .into_iter()
            .zip(geometry.edge_sources().iter().copied())
        {
            if from == to {
                continue;
            }
            let key = if from < to {
                (owner, from, to)
            } else {
                (owner, to, from)
            };
            uses.entry(key).or_default().push((index, source));
        }
    }
    let mut pairs = Vec::new();
    for (key, members) in uses {
        if members.len() != 2 {
            continue;
        }
        if let (Some(&(left, left_source)), Some(&(right, right_source))) =
            (members.first(), members.get(1))
        {
            if left != right {
                let source = if left_source == CellSegmentSource::Trace
                    || right_source == CellSegmentSource::Trace
                {
                    CellSegmentSource::Trace
                } else {
                    CellSegmentSource::FaceBoundary
                };
                pairs.push((left, right, (key.1, key.2), source));
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::{leaf_membership, point_near_triangle, same_signature};
    use crate::boolean::boolfn::Signature;
    use crate::boolean::nary::{tetra_boundary_for_tests, LeafSolid};

    #[test]
    fn ray_membership_is_strict_inside_outside() {
        let leaf = LeafSolid::from_boundary(5, tetra_boundary_for_tests());
        assert_eq!(leaf_membership([0.2, 0.2, 0.2], &leaf), Some(true));
        assert_eq!(leaf_membership([2.0, 2.0, 2.0], &leaf), Some(false));
        // A point on the authored boundary is uncertifiable, never guessed.
        assert_eq!(leaf_membership([0.5, 0.5, 0.0], &leaf), None);
    }

    #[test]
    fn triangle_proximity_is_inclusive_of_edges_and_interior() {
        let band = 1.0e-9;
        let a = [0.0, 0.0, 0.0];
        let b = [1.0, 0.0, 0.0];
        let c = [0.0, 1.0, 0.0];
        assert!(point_near_triangle([0.2, 0.2, 0.0], a, b, c, band));
        assert!(point_near_triangle([0.5, 0.0, 0.0], a, b, c, band));
        assert!(!point_near_triangle([0.2, 0.2, 0.1], a, b, c, band));
    }

    #[test]
    fn signature_difference_is_bit_exact() {
        assert!(same_signature(
            &Signature::from_bits(&[true, false]),
            &Signature::from_bits(&[true, false])
        ));
        assert!(!same_signature(
            &Signature::from_bits(&[true, false]),
            &Signature::from_bits(&[true, true])
        ));
    }
}
