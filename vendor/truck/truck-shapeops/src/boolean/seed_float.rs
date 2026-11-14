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
) -> Option<(usize, bool, bool)> {
    if let Some(fragment) = chosen {
        return Some((fragment, false, true));
    }
    let seed = component_seed(component, fragments, other?)?;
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
        witness::event_by("r4.float_seed", "votes_rejected", votes_rejected as u64);
        // @witness(r4.float_seed)
    }
    None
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
    for face in boundary.faces() {
        let loop_ = face.loop_();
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
    point_in_fragment(centroid, geometry.vertices(), geometry.loops()).then_some(centroid)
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
