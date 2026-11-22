#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! SEEDFLOAT-1: a graded three-axis point seed when no box seed applies.
//!
//! R4's certified seed is a fragment whose face enclosure is disjoint from the
//! other leaf's whole enclosure. A component that lies entirely inside that
//! box has no such fragment even when its geometry is perfectly clean. This
//! module supplies the graded fallback the build-first directive permits: the
//! box test still runs first and unchanged, and only a component it cannot
//! seed reaches the point test. The answer is `FloatDecided`, never certified.
//!
//! At most [`MAX_FLOAT_SEED_TRIALS`] fragments are tried, largest inradius
//! first so a sample sits away from edges. A sample is accepted only when all
//! three axis rays agree; a disagreement or an empty vote moves on.

use super::geomap::{
    fan_distance_within, leaf_extent, point_segment_distance, ray_hits_triangle, BOUNDARY_BAND,
};
use super::nary::{FragmentGeometry, LeafBoundary, LeafSolid};
use super::nclassify::point_in_fragment;
use super::select::Fragments;
use super::witness;

/// One point in the part-local frame.
type Point = [f64; 3];

/// The fixed cap on point-test attempts per unseeded component (H-3).
const MAX_FLOAT_SEED_TRIALS: usize = 16; // H-3: fixed attempt cap

/// One accepted float seed of a component.
pub(crate) struct FloatSeed {
    /// The fragment whose sample was accepted.
    pub fragment: usize,
    /// The accepted interior sample.
    pub sample: Point,
    /// Whether the sample is inside the other leaf.
    pub inside: bool,
    /// How many fragments were tried.
    pub attempts: usize,
    /// How many fragments were rejected before the accepted one.
    pub rejected: usize,
}

/// Chooses one seed for `(component, other)`: the certified box seed when the
/// caller found one, otherwise the graded point seed. Returns
/// `(fragment, inside, certified)`.
pub(crate) fn choose_seed(
    chosen: Option<usize>,
    component: &[usize],
    fragments: &Fragments,
    other: Option<&LeafSolid>,
    owner: usize,
    component_no: usize,
    owner_leaf: Option<&LeafSolid>,
    other_index: usize,
) -> Option<(usize, bool, bool)> {
    if let Some(fragment) = chosen {
        return Some((fragment, false, true));
    }
    let seed = component_seed(component, fragments, other?).or_else(|| {
        on_boundary_seed(
            component,
            fragments,
            other?,
            owner_leaf?,
            owner,
            other_index,
        )
    })?;
    eprintln!(
        "G-3A R4 float_seed: leaf={owner} component={component_no} fragment={} sample={:?} answer={} attempts={} rejected={} grade=FloatDecided",
        seed.fragment, seed.sample, seed.inside, seed.attempts, seed.rejected
    );
    Some((seed.fragment, seed.inside, false))
}

/// Tries the component's fragments, largest inradius first, against `other`.
pub(crate) fn component_seed(
    component: &[usize],
    fragments: &Fragments,
    other: &LeafSolid,
) -> Option<FloatSeed> {
    let mut candidates: Vec<(f64, usize, Point)> = Vec::new();
    for &fragment in component {
        let Some(geometry) = fragments.get(fragment).and_then(|item| item.geometry()) else {
            continue;
        };
        let Some(sample) = fragment_sample_point(geometry) else {
            continue;
        };
        let inradius = fragment_inradius(geometry, sample).unwrap_or(0.0); // H-3: missing inradius sorts last
        candidates.push((inradius, fragment, sample));
    }
    candidates.sort_by(|left, right| right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));

    for (rejected, (_, fragment, sample)) in candidates
        .into_iter()
        .take(MAX_FLOAT_SEED_TRIALS)
        .enumerate()
    {
        witness::event("r4.float_seed", "attempts"); // @witness(r4.float_seed)
        let (answer, rays) = point_in_solid(sample, other);
        let all_axes = rays.iter().all(Option::is_some);
        let reference = rays.iter().filter_map(|ray| *ray).next();
        let votes_rejected = rays.iter().filter(|ray| **ray != reference).count();
        if let (Some(inside), true) = (answer, all_axes) {
            witness::event("r4.float_seed", "accepted"); // @witness(r4.float_seed)
            return Some(FloatSeed {
                fragment,
                sample,
                inside,
                attempts: rejected + 1,
                rejected,
            });
        }
        if crate::boolean::diag::on("LOOK_SEED_FAIL") {
            let face = fragments
                .get(fragment)
                .and_then(|item| item.geometry())
                .map(|geometry| (geometry.provenance().leaf(), geometry.provenance().face()));
            eprintln!(
                "SEEDFAIL fragment={fragment} face={face:?} sample={sample:?} answer={answer:?} rays={rays:?} candidates_left={}",
                component.len()
            );
        }
        witness::event_by("r4.float_seed", "votes_rejected", votes_rejected as u64);
        // @witness(r4.float_seed)
    }
    None
}

/// The relative offset (of the other leaf's extent) at which a sample lying
/// on the other leaf's boundary is classified: far outside the
/// `BOUNDARY_BAND` (1e-9), far inside any feature of the parts.
const ON_BOUNDARY_OFFSET: f64 = 1.0e-6;

/// The seed of a component whose every sample lies ON the other leaf's
/// boundary (coincident surfaces: drivetrain m014 leaf 3 component 3 on leaf
/// 2, all three rays inside the band). Decided by `on_boundary_inside`.
/// `FloatDecided`.
fn on_boundary_seed(
    component: &[usize],
    fragments: &Fragments,
    other: &LeafSolid,
    owner_leaf: &LeafSolid,
    owner: usize,
    other_index: usize,
) -> Option<FloatSeed> {
    let extent = leaf_extent(std::slice::from_ref(other));
    let band = BOUNDARY_BAND * extent;
    let delta = ON_BOUNDARY_OFFSET * extent;
    let mut tried = 0usize;
    for &fragment in component {
        if tried >= MAX_FLOAT_SEED_TRIALS {
            break;
        }
        let Some(geometry) = fragments.get(fragment).and_then(|item| item.geometry()) else {
            continue;
        };
        let Some(sample) = fragment_sample_point(geometry) else {
            continue;
        };
        if fan_distance_within(sample, other, band).is_none() {
            continue;
        }
        tried += 1;
        let Some(outer) = geometry.loops().first() else {
            continue;
        };
        // Newell normal of the outer sub-loop.
        let mut normal = [0.0f64; 3];
        for (position, &index) in outer.iter().enumerate() {
            let next = outer[(position + 1) % outer.len()];
            let (Some(a), Some(b)) = (
                geometry.vertices().get(index),
                geometry.vertices().get(next),
            ) else {
                continue;
            };
            normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
            normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
            normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let length = (normal[0].powi(2) + normal[1].powi(2) + normal[2].powi(2)).sqrt();
        if !(length > 0.0) {
            continue;
        }
        let unit = [normal[0] / length, normal[1] / length, normal[2] / length];

        if let Some((inside, probe)) =
            on_boundary_inside(sample, unit, delta, owner_leaf, owner, other, other_index)
        {
            witness::event("r4.float_seed", "on_boundary_accepted"); // @witness(r4.float_seed)
            return Some(FloatSeed {
                fragment,
                sample: probe,
                inside,
                attempts: tried,
                rejected: tried - 1,
            });
        }
    }
    None
}

/// Membership of a sample lying on `other`'s boundary, by simulation of
/// simplicity: every leaf grown by an infinitesimal proportional to its
/// index (plus one). The sample is stepped `delta` to the outside of its
/// own leaf (the side of `normal` that `owner_leaf` does not contain).
/// - That point inside `other`: the faces are back to back (other's interior
///   lies on this face's outer side), so the face is inside the grown other.
///   A union drops both copies.
/// - That point outside `other`: the faces face the same way (or only touch).
///   The face is inside the grown other exactly when `owner < other_index`,
///   so a union keeps one copy and an intersection keeps one copy.
/// Returns `(inside, probe point)`, or `None` when a probe is undecided.
fn on_boundary_inside(
    sample: Point,
    normal: [f64; 3],
    delta: f64,
    owner_leaf: &LeafSolid,
    owner: usize,
    other: &LeafSolid,
    other_index: usize,
) -> Option<(bool, Point)> {
    let at = |sign: f64| {
        [
            sample[0] + sign * delta * normal[0],
            sample[1] + sign * delta * normal[1],
            sample[2] + sign * delta * normal[2],
        ]
    };
    let decided = |point: Point, leaf: &LeafSolid| -> Option<bool> {
        let (answer, rays) = point_in_solid(point, leaf);
        answer.filter(|_| rays.iter().all(Option::is_some))
    };
    let outward = match (decided(at(1.0), owner_leaf), decided(at(-1.0), owner_leaf)) {
        (Some(false), Some(true)) => 1.0,
        (Some(true), Some(false)) => -1.0,
        _ => return None,
    };
    let probe = at(outward);
    let back_to_back = decided(probe, other)?;
    Some((back_to_back || owner < other_index, probe))
}

/// The three-axis ray membership R4 reports beside its box seed.
pub(crate) fn point_in_solid(label: Point, leaf: &LeafSolid) -> (Option<bool>, [Option<bool>; 3]) {
    let rays = [
        ray_membership_axis(label, leaf, 0),
        ray_membership_axis(label, leaf, 1),
        ray_membership_axis(label, leaf, 2),
    ];
    let values: Vec<bool> = rays.iter().filter_map(|ray| *ray).collect();
    let agree = values
        .first()
        .copied()
        .filter(|first| values.iter().all(|value| value == first));
    // Axis rays that all ran (outside the boundary band) but disagree: one of
    // them grazed a feature aligned with its axis (an edge lying in the
    // ray's plane counts a hit on a triangle's edge twice or not at all).
    // Three fixed skew directions, which no axis-aligned feature contains,
    // decide when they agree; otherwise the point stays undecided.
    if agree.is_none() && rays.iter().all(Option::is_some) {
        const SKEW: [[f64; 3]; 3] = [
            [0.9213, 0.3374, 0.1931],
            [0.2517, 0.8869, 0.3874],
            [0.3592, 0.1491, 0.9213],
        ];
        let skew: Vec<Option<bool>> = SKEW
            .iter()
            .map(|direction| ray_membership_direction(label, leaf, *direction))
            .collect();
        let first = skew.first().copied().flatten();
        if first.is_some() && skew.iter().all(|value| *value == first) {
            witness::event("r4.float_seed", "skew_rays_decided"); // @witness(r4.float_seed)
            return (first, rays);
        }
    }
    (agree, rays)
}

fn ray_membership_axis(point: Point, leaf: &LeafSolid, axis: usize) -> Option<bool> {
    let mut direction = [0.0; 3]; // H-3: zero vector before the axis is set
    *direction.get_mut(axis)? = 1.0; // H-3: unit axis direction
    ray_membership_direction(point, leaf, direction)
}

fn ray_membership_direction(point: Point, leaf: &LeafSolid, direction: [f64; 3]) -> Option<bool> {
    let boundary = leaf.boundary();
    let band = BOUNDARY_BAND * leaf_extent(std::slice::from_ref(leaf));
    if fan_distance_within(point, leaf, band).is_some() {
        return None;
    }
    if std::env::var_os("LOOK_PERF_CENSUS").is_some() {
        let triangles: usize = boundary
            .faces()
            .iter()
            .map(|face| face.loop_().len().saturating_sub(2))
            .sum();
        witness::event_by("perf_ray", "queries", 1);
        witness::event_by("perf_ray", "triangles", triangles as u64);
    }
    let mut hits = 0usize;
    let surface_rays = std::env::var_os("LOOK_FAN_RAYS").is_none();
    for face in boundary.faces() {
        let loop_ = face.loop_();
        // A face with a net is its surface, not its corner fan: a loft band
        // spans a whole spline segment, millimetres off its chord quad
        // (hypercar glazing: both sides of leaf 2's face 284 were "outside"
        // leaf 1 by rays against its fan; audit 2026-11-22 #3).
        if surface_rays {
            if let Some(count) = net_ray_hits(face, point, direction) {
                hits += count;
                continue;
            }
        }
        let Some(&first) = loop_.first() else {
            continue;
        };
        let Some(&first) = boundary.vertices().get(first) else {
            continue;
        };
        for at in 1..loop_.len().saturating_sub(1) {
            let (Some(&second), Some(&third)) = (
                loop_.get(at).and_then(|&i| boundary.vertices().get(i)),
                loop_.get(at + 1).and_then(|&i| boundary.vertices().get(i)),
            ) else {
                continue;
            };
            if ray_hits_triangle(point, direction, first, second, third) {
                hits += 1;
            }
        }
    }
    Some(hits % 2 == 1)
}

/// Grid resolution per side of a netted face's ray mesh. Sides are sampled
/// uniformly in the chart, so two faces sharing an edge (one curve, one
/// parameterization: invariant E1) produce the same edge vertices.
const NET_RAY_GRID: usize = 12;

/// Ray crossings of one netted face's surface mesh, or `None` when the face
/// has no usable net (the caller uses its corner fan). Faces whose control
/// box the ray misses count zero without being meshed.
fn net_ray_hits(face: &super::nary::LeafFace, point: Point, direction: [f64; 3]) -> Option<usize> {
    let net = face.net()?;
    let uvs = net.loop_uv();
    if uvs.len() < 3 || uvs.len() != face.loop_().len() {
        return None;
    }
    // Control box (convex hull property), padded.
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in net.points() {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let pad = 1.0e-6
        * (1.0
            + lo.iter()
                .chain(hi.iter())
                .fold(0.0f64, |m, x| m.max(x.abs())));
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        let (a, b) = (lo[k] - pad, hi[k] + pad);
        if direction[k].abs() < 1.0e-300 {
            if point[k] < a || point[k] > b {
                return Some(0);
            }
            continue;
        }
        let (mut ta, mut tb) = ((a - point[k]) / direction[k], (b - point[k]) / direction[k]);
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
        if t0 > t1 {
            return Some(0);
        }
    }
    let eval = |uv: [f64; 2]| super::plane_overlay::eval_net(net, uv[0], uv[1]);
    let lerp =
        |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
    let n = NET_RAY_GRID;
    let mut hits = 0usize;
    // Triangulated uv cells: a quad as a bilinear grid, any other loop as a
    // fan of triangles from its first corner, each a barycentric grid.
    let mut tri = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> Option<()> {
        let at = |i: usize, j: usize| {
            // a + i/n (b - a) + j/n (c - b), 0 <= j <= i <= n
            let p = lerp(a, b, i as f64 / n as f64);
            let q = [
                p[0] + (j as f64 / n as f64) * (c[0] - b[0]),
                p[1] + (j as f64 / n as f64) * (c[1] - b[1]),
            ];
            q
        };
        let mut rows: Vec<Vec<Point>> = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let row: Option<Vec<Point>> = (0..=i).map(|j| eval(at(i, j))).collect();
            rows.push(row?);
        }
        for i in 0..n {
            for j in 0..=i {
                if ray_hits_triangle(
                    point,
                    direction,
                    rows[i][j],
                    rows[i + 1][j],
                    rows[i + 1][j + 1],
                ) {
                    hits += 1;
                }
                if j < i
                    && ray_hits_triangle(
                        point,
                        direction,
                        rows[i][j],
                        rows[i + 1][j + 1],
                        rows[i][j + 1],
                    )
                {
                    hits += 1;
                }
            }
        }
        Some(())
    };
    if uvs.len() == 4 {
        // Bilinear grid: sides sampled uniformly, as the fan grids are.
        let (a, b, c, d) = (uvs[0], uvs[1], uvs[2], uvs[3]);
        let at = |i: usize, j: usize| {
            let (s, t) = (i as f64 / n as f64, j as f64 / n as f64);
            let p = lerp(a, b, s);
            let q = lerp(d, c, s);
            lerp(p, q, t)
        };
        let mut grid: Vec<Vec<Point>> = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let row: Option<Vec<Point>> = (0..=n).map(|j| eval(at(i, j))).collect();
            grid.push(row?);
        }
        for i in 0..n {
            for j in 0..n {
                let (p00, p10, p11, p01) = (
                    grid[i][j],
                    grid[i + 1][j],
                    grid[i + 1][j + 1],
                    grid[i][j + 1],
                );
                if ray_hits_triangle(point, direction, p00, p10, p11) {
                    hits += 1;
                }
                if ray_hits_triangle(point, direction, p00, p11, p01) {
                    hits += 1;
                }
            }
        }
        return Some(hits);
    }
    for k in 1..uvs.len() - 1 {
        tri(uvs[0], uvs[k], uvs[k + 1])?;
    }
    Some(hits)
}

/// An interior sample of a fragment: its R2 seed when it lies inside the
/// sub-loop, otherwise the outer sub-loop centroid when that is inside.
pub(crate) fn fragment_sample_point(geometry: &FragmentGeometry) -> Option<Point> {
    if let Some(seed) = geometry.seed() {
        if point_in_fragment(seed, geometry.vertices(), geometry.loops()) {
            return Some(seed);
        }
    }
    let outer = geometry.loops().first()?;
    let mut sum = [0.0; 3]; // H-3: running vertex sum
    let mut count = 0usize;
    for index in outer {
        let point = geometry.vertices().get(*index)?;
        for (total, value) in sum.iter_mut().zip(point.iter()) {
            *total += value;
        }
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let scale_ = count as f64;
    let centroid = [sum[0] / scale_, sum[1] / scale_, sum[2] / scale_];
    if point_in_fragment(centroid, geometry.vertices(), geometry.loops()) {
        return Some(centroid);
    }
    // A non-convex fragment (a crescent or an L whose vertex centroid falls
    // outside it: hypercar glazing fragment 1966 on face 1:748, isolated by
    // blocked cells, had no sample and stayed undetermined): the centroid
    // of an ear triangle of the outer loop that lies inside the fragment.
    let n = outer.len();
    for i in 0..n {
        let (a, b, c) = (
            geometry.vertices().get(outer[(i + n - 1) % n])?,
            geometry.vertices().get(outer[i])?,
            geometry.vertices().get(outer[(i + 1) % n])?,
        );
        let ear = [
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ];
        if point_in_fragment(ear, geometry.vertices(), geometry.loops()) {
            witness::event("r4", "fragment_sample_from_ear"); // @witness(r4.fragment_sample_from_ear)
            return Some(ear);
        }
    }
    None
}

/// The distance from `point` to the fragment's outer sub-loop, used to order
/// the point-test candidates (largest first).
pub(crate) fn fragment_inradius(geometry: &FragmentGeometry, point: Point) -> Option<f64> {
    let outer = geometry.loops().first()?;
    let mut best = f64::INFINITY; // H-3: identity for the minimum
    for index in 0..outer.len() {
        let a = *geometry.vertices().get(*outer.get(index)?)?;
        let b = *geometry
            .vertices()
            .get(*outer.get((index + 1) % outer.len())?)?;
        best = best.min(point_segment_distance(point, a, b));
    }
    best.is_finite().then_some(best)
}

/// The closed authored leaf's extent scale (its bbox diagonal, at least one).
pub(crate) fn boundary_extent(boundary: &LeafBoundary) -> f64 {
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod on_boundary_tests {
    use super::*;
    use crate::boolean::nary::CarrierClass;

    fn box_leaf(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
        let corners = [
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
            corners.to_vec(),
            quads
                .iter()
                .map(|quad| (quad.to_vec(), vec![CarrierClass::Line; 4]))
                .collect(),
        )
        .expect("the synthetic box is closed and oriented");
        LeafSolid::from_boundary(leaf as u64, boundary)
    }

    #[test]
    fn same_facing_coincident_faces_keep_one_copy() {
        // Boxes 0 and 1 share the bottom plane z = 0 (same outward -z).
        let a = box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let b = box_leaf(1, [0.25, 0.25, 0.0], [0.75, 0.75, 2.0]);
        let sample = [0.5, 0.5, 0.0];
        let (a_in_b, _) =
            on_boundary_inside(sample, [0.0, 0.0, 1.0], 1.0e-6, &a, 0, &b, 1).unwrap();
        let (b_in_a, _) =
            on_boundary_inside(sample, [0.0, 0.0, 1.0], 1.0e-6, &b, 1, &a, 0).unwrap();
        // Exactly one copy is outside the other (kept by a union).
        assert_ne!(a_in_b, b_in_a);
    }

    #[test]
    fn back_to_back_coincident_faces_both_drop_from_a_union() {
        // Box 1 sits on box 0's top face z = 1.
        let a = box_leaf(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        let b = box_leaf(1, [0.25, 0.25, 1.0], [0.75, 0.75, 2.0]);
        let sample = [0.5, 0.5, 1.0];
        let (a_in_b, _) =
            on_boundary_inside(sample, [0.0, 0.0, -1.0], 1.0e-6, &a, 0, &b, 1).unwrap();
        let (b_in_a, _) =
            on_boundary_inside(sample, [0.0, 0.0, 1.0], 1.0e-6, &b, 1, &a, 0).unwrap();
        assert!(a_in_b && b_in_a);
    }
}
