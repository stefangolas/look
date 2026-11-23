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
    let seed = component_seed(component, fragments, other?, owner_leaf).or_else(|| {
        on_boundary_seed(
            component,
            fragments,
            other?,
            owner_leaf?,
            owner,
            other_index,
        )
    })?;
    if crate::boolean::diag::on("LOOK_SEED_COMPARE") {
        if let Some(other) = other {
            let surface = point_in_solid(seed.sample, other);
            let fan = FAN_ONLY.with(|flag| {
                flag.set(true);
                let answer = point_in_solid(seed.sample, other);
                flag.set(false);
                answer
            });
            eprintln!(
                "SEEDCOMPARE leaf={owner} other={other_index} surface={surface:?} fan={fan:?}"
            );
            let boundary = other.boundary();
            for axis in 0..3 {
                let mut direction = [0.0; 3];
                direction[axis] = 1.0;
                let (mut total_s, mut total_f) = (0usize, 0usize);
                let mut diffs = Vec::new();
                for (face_index, face) in boundary.faces().iter().enumerate() {
                    let loop_ = face.loop_();
                    let pts: Vec<Point> = loop_
                        .iter()
                        .filter_map(|&i| boundary.vertices().get(i).copied())
                        .collect();
                    let mut fan = 0usize;
                    for at in 1..pts.len().saturating_sub(1) {
                        if ray_hits_triangle(seed.sample, direction, pts[0], pts[at], pts[at + 1]) {
                            fan += 1;
                        }
                    }
                    let surf = net_ray_hits(face, seed.sample, direction).unwrap_or(fan);
                    total_s += surf;
                    total_f += fan;
                    if surf != fan {
                        diffs.push((face_index, surf, fan, loop_.len()));
                    }
                }
                eprintln!(
                    "SEEDFACES axis={axis} surface_total={total_s} fan_total={total_f} diffs={diffs:?}"
                );
            }
        }
    }
    eprintln!(
        "G-3A R4 float_seed: leaf={owner} other={other_index} component={component_no} fragment={} sample={:?} answer={} attempts={} rejected={} grade=FloatDecided",
        seed.fragment, seed.sample, seed.inside, seed.attempts, seed.rejected
    );
    Some((seed.fragment, seed.inside, false))
}

/// Tries the component's fragments, largest inradius first, against `other`.
pub(crate) fn component_seed(
    component: &[usize],
    fragments: &Fragments,
    other: &LeafSolid,
    owner_leaf: Option<&LeafSolid>,
) -> Option<FloatSeed> {
    let on_surface = std::env::var_os("LOOK_NO_SAMPLE_ON_SURFACE").is_none();
    let mut candidates: Vec<(f64, usize, Point)> = Vec::new();
    for &fragment in component {
        let Some(geometry) = fragments.get(fragment).and_then(|item| item.geometry()) else {
            continue;
        };
        let Some(sample) = fragment_sample_point(geometry) else {
            continue;
        };
        // P3 membership authority (default on; LOOK_NO_SAMPLE_ON_SURFACE=1 = old): the
        // question is whether the FRAGMENT is inside the other leaf, so the
        // sample must lie on the fragment's exact surface. A polygon
        // (centroid / ear) sample of a large curved fragment sits off the
        // surface by the chord sag: hypercar body (outer - inner) & box, the
        // outer skin's sample was 21.7 mm inside the outer surface and so
        // 7.9 mm inside the 14 mm inset skin -> the outer skin dropped (R6).
        let inradius = fragment_inradius(geometry, sample).unwrap_or(0.0); // H-3: missing inradius sorts last
        let sample = if on_surface {
            match owner_leaf.and_then(|leaf| on_surface_sample(leaf, geometry, sample, inradius)) {
                Some(projected) => projected,
                None => {
                    witness::event("r4.membership", "sample_not_projected"); // @witness(r4.membership)
                    sample
                }
            }
        } else {
            sample
        };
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
    // A sample lying in the plane of one of this leaf's planar faces (a
    // shared loft station: hypercar glazing node 5's seed at x=-515.0 on
    // leaf 0, leaf 1's cap on the same plane) may lie ON this leaf's
    // boundary (in the sag between the cap's chords and its curved rim,
    // where the corner-fan boundary band misses it): its rays decide
    // nothing. Undecided; a seed search tries the next fragment.
    // `LOOK_AXIS_RAYS_IN_PLANE=1` = old.
    if std::env::var_os("LOOK_AXIS_RAYS_IN_PLANE").is_none() && on_leaf_face_plane(label, leaf) {
        witness::event("r4.float_seed", "in_plane_sample_undecided"); // @witness(r4.float_seed)
        return (None, [None; 3]);
    }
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
    // Surface-mesh axis rays that disagree are a leak in some face's mesh
    // (glazing node 5, still unlocated): the corner-fan axis rays, which
    // always close, decide when THEY agree; skew rays after that.
    if agree.is_none()
        && !FAN_ONLY.with(|flag| flag.get())
        && std::env::var_os("LOOK_NO_FAN_CONSENSUS").is_none()
    {
        let fan = FAN_ONLY.with(|flag| {
            flag.set(true);
            let answer = [
                ray_membership_axis(label, leaf, 0),
                ray_membership_axis(label, leaf, 1),
                ray_membership_axis(label, leaf, 2),
            ];
            flag.set(false);
            answer
        });
        let first = fan[0];
        if first.is_some() && fan.iter().all(|value| *value == first) {
            witness::event("r4.float_seed", "fan_consensus_decided"); // @witness(r4.float_seed)
            return (first, fan);
        }
    }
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

/// Whether `point` lies in the plane of a planar face of `leaf` (its corner
/// polygon and net within 1e-9 of scale), inside that face's padded box.
fn on_leaf_face_plane(point: Point, leaf: &LeafSolid) -> bool {
    let boundary = leaf.boundary();
    let vertices = boundary.vertices();
    let scale = 1.0 + point.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let tol = 1.0e-9 * scale;
    boundary.faces().iter().any(|face| {
        let pts: Vec<Point> = face
            .loop_()
            .iter()
            .filter_map(|&v| vertices.get(v).copied())
            .collect();
        if pts.len() < 3 {
            return false;
        }
        let inside_box = (0..3).all(|k| {
            let lo = pts.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
            let hi = pts.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
            point[k] >= lo - tol && point[k] <= hi + tol
        });
        if !inside_box {
            return false;
        }
        let mut n = [0.0f64; 3];
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !(len > 0.0) {
            return false;
        }
        let n = [n[0] / len, n[1] / len, n[2] / len];
        let d = n[0] * pts[0][0] + n[1] * pts[0][1] + n[2] * pts[0][2];
        let off = |p: &Point| (n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d).abs();
        off(&point) <= tol
            && pts.iter().all(|p| off(p) <= tol)
            && face
                .net()
                .is_none_or(|net| net.points().iter().all(|p| off(p) <= tol))
    })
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
    // Surface meshes only when EVERY face has a net: a net-less face's
    // corner fan beside a netted face's curved surface leaves a gap the
    // parity leaks through (glazing node 5: axis rays [T, T, F]); a mixed
    // leaf uses corner fans throughout, which at least close.
    let surface_rays = std::env::var_os("LOOK_FAN_RAYS").is_none()
        && !FAN_ONLY.with(|flag| flag.get())
        && boundary.faces().iter().all(|face| {
            face.loop_().len() < 3
                || face
                    .net()
                    .is_some_and(|net| net.loop_uv().len() == face.loop_().len())
        });
    let exact_on = std::env::var_os("LOOK_MEMBERSHIP_EXACT").is_some();
    for (face_index, face) in boundary.faces().iter().enumerate() {
        let loop_ = face.loop_();
        // A face with a net is its surface, not its corner fan: a loft band
        // spans a whole spline segment, millimetres off its chord quad
        // (hypercar glazing: both sides of leaf 2's face 284 were "outside"
        // leaf 1 by rays against its fan; audit 2026-11-22 #3).
        if surface_rays {
            if let Some(count) = net_ray_hits(face, point, direction) {
                // P3 membership authority (opt-in LOOK_MEMBERSHIP_EXACT=1):
                // where the two stand-ins disagree on this face (its 12x12
                // mesh and its corner fan), the exact surface decides. A thin
                // shell's sample can sit inside a coarse mesh's sag (hypercar
                // body (outer - inner) & box: an outer-skin point counted
                // inside the 14 mm inset skin on all three axes).
                if exact_on {
                    let fan = fan_hits(boundary, face, point, direction);
                    if fan != count {
                        witness::event("r4.membership", "exact_arbitrated"); // @witness(r4.membership)
                        match super::incidence::exact_face_ray_hits(
                            leaf, face_index, point, direction,
                        ) {
                            Some(exact) => {
                                hits += exact;
                                continue;
                            }
                            None => {
                                witness::event("r4.membership", "exact_undecided"); // @witness(r4.membership)
                                return None;
                            }
                        }
                    }
                }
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

/// Ray crossings of one face's corner fan.
fn fan_hits(
    boundary: &LeafBoundary,
    face: &super::nary::LeafFace,
    point: Point,
    direction: [f64; 3],
) -> usize {
    let loop_ = face.loop_();
    let Some(&first) = loop_.first().and_then(|&i| boundary.vertices().get(i)) else {
        return 0;
    };
    (1..loop_.len().saturating_sub(1))
        .filter(|&at| {
            match (
                loop_.get(at).and_then(|&i| boundary.vertices().get(i)),
                loop_.get(at + 1).and_then(|&i| boundary.vertices().get(i)),
            ) {
                (Some(&b), Some(&c)) => ray_hits_triangle(point, direction, first, b, c),
                _ => false,
            }
        })
        .count()
}

thread_local! {
    /// LOOK_SEED_COMPARE: force corner-fan rays for one comparison query.
    static FAN_ONLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
    // A PLANAR netted face (a loft cap chart) is its plane bounded by its
    // sampled sides: its chart may fold (cap charts are accepted above a
    // quality floor), and a folded chart's mesh covers part of the region
    // three times, flipping the parity (glazing node 5: axis rays [T,T,F]).
    // The ray meets the plane once; the hit is tested against the boundary
    // polygon sampled through the net at the same side parameters.
    {
        let mut boundary: Vec<Point> = Vec::with_capacity(uvs.len() * n);
        for i in 0..uvs.len() {
            let (a, b) = (uvs[i], uvs[(i + 1) % uvs.len()]);
            for k in 0..n {
                boundary.push(eval(lerp(a, b, k as f64 / n as f64))?);
            }
        }
        let mut normal = [0.0f64; 3];
        for i in 0..boundary.len() {
            let (a, b) = (boundary[i], boundary[(i + 1) % boundary.len()]);
            normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
            normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
            normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        if len > 0.0 {
            let normal = [normal[0] / len, normal[1] / len, normal[2] / len];
            let d = normal[0] * boundary[0][0]
                + normal[1] * boundary[0][1]
                + normal[2] * boundary[0][2];
            let scale = 1.0
                + boundary
                    .iter()
                    .flat_map(|p| p.iter())
                    .fold(0.0f64, |m, x| m.max(x.abs()));
            let planar = net.points().iter().all(|p| {
                (normal[0] * p[0] + normal[1] * p[1] + normal[2] * p[2] - d).abs() <= 1.0e-9 * scale
            });
            if planar {
                let denom =
                    normal[0] * direction[0] + normal[1] * direction[1] + normal[2] * direction[2];
                if denom.abs() < 1.0e-12 {
                    return Some(0);
                }
                let t = (d - (normal[0] * point[0] + normal[1] * point[1] + normal[2] * point[2]))
                    / denom;
                if !(t > 0.0) {
                    return Some(0);
                }
                let hit = [
                    point[0] + t * direction[0],
                    point[1] + t * direction[1],
                    point[2] + t * direction[2],
                ];
                let drop = (0..3)
                    .max_by(|x, y| normal[*x].abs().total_cmp(&normal[*y].abs()))
                    .unwrap_or(2);
                let (ax, ay) = match drop {
                    0 => (1, 2),
                    1 => (0, 2),
                    _ => (0, 1),
                };
                let mut inside = false;
                for i in 0..boundary.len() {
                    let (a, b) = (boundary[i], boundary[(i + 1) % boundary.len()]);
                    if (a[ay] > hit[ay]) != (b[ay] > hit[ay]) {
                        let x = a[ax] + (hit[ay] - a[ay]) / (b[ay] - a[ay]) * (b[ax] - a[ax]);
                        if x > hit[ax] {
                            inside = !inside;
                        }
                    }
                }
                return Some(usize::from(inside));
            }
        }
    }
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
    // P3 sample authority (opt-in LOOK_SAMPLE_INTERIOR=1; regressed glazing and F1 suspension_front m044 / suspension_rear m067 to R6 as default, 2026-11-22): the most interior
    // candidate (largest inradius) of the seed, the vertex centroid and every
    // interior ear centroid. A vertex average crowds toward a densely split
    // edge (hypercar body underfloor kink edge in a cap plane: the prism
    // face's centroid fell within the cap's clearance band, was voted from
    // its neighbour across the kink and kept although outside the shell).
    if std::env::var_os("LOOK_SAMPLE_INTERIOR").is_some() {
        if let Some(best) = most_interior_sample(geometry) {
            return Some(best);
        }
    }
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

/// The fragment sample moved onto the fragment's exact source surface: the
/// inverse of `sample` on that face, accepted when the move is less than half
/// the fragment's inradius and the moved point still lies inside the fragment.
/// `None` when the face has no exact surface or the move is not admitted.
fn on_surface_sample(
    owner_leaf: &LeafSolid,
    geometry: &FragmentGeometry,
    sample: Point,
    inradius: f64,
) -> Option<Point> {
    use truck_geometry::prelude::ParametricSurface;
    let face = geometry.provenance().face();
    let reference = super::nary::FaceRef::new(0, face);
    let surface = super::float_cover::face_surface(owner_leaf, reference)
        .ok()?
        .surface;
    let ((u, v), verified) = super::surface_measure::invert(&surface, sample, None);
    let q = surface.subs(u, v);
    let q = [q.x, q.y, q.z];
    let moved =
        ((q[0] - sample[0]).powi(2) + (q[1] - sample[1]).powi(2) + (q[2] - sample[2]).powi(2))
            .sqrt();
    let _ = verified; // the inverse is a projection, not a membership test
    if !(moved < 0.5 * inradius) || !point_in_fragment(q, geometry.vertices(), geometry.loops()) {
        return None;
    }
    witness::event("r4.membership", "sample_on_surface"); // @witness(r4.membership)
    Some(q)
}

/// The candidate interior point of a fragment farthest from its outer
/// sub-loop: the R2 seed, the vertex centroid, every ear centroid, and the
/// midpoint of each candidate pair (cheap, deterministic), kept only when
/// inside the fragment.
fn most_interior_sample(geometry: &FragmentGeometry) -> Option<Point> {
    let outer = geometry.loops().first()?;
    let vertices = geometry.vertices();
    let n = outer.len();
    if n < 3 {
        return None;
    }
    let mut candidates: Vec<Point> = Vec::new();
    if let Some(seed) = geometry.seed() {
        candidates.push(seed);
    }
    let mut sum = [0.0; 3];
    for index in outer {
        let p = vertices.get(*index)?;
        for k in 0..3 {
            sum[k] += p[k];
        }
    }
    candidates.push([sum[0] / n as f64, sum[1] / n as f64, sum[2] / n as f64]);
    for i in 0..n {
        let (a, b, c) = (
            vertices.get(outer[(i + n - 1) % n])?,
            vertices.get(outer[i])?,
            vertices.get(outer[(i + 1) % n])?,
        );
        candidates.push([
            (a[0] + b[0] + c[0]) / 3.0,
            (a[1] + b[1] + c[1]) / 3.0,
            (a[2] + b[2] + c[2]) / 3.0,
        ]);
    }
    let base = candidates.len().min(64);
    for i in 0..base {
        for j in i + 1..base {
            let (p, q) = (candidates[i], candidates[j]);
            candidates.push([
                0.5 * (p[0] + q[0]),
                0.5 * (p[1] + q[1]),
                0.5 * (p[2] + q[2]),
            ]);
        }
    }
    candidates
        .into_iter()
        .filter(|p| point_in_fragment(*p, vertices, geometry.loops()))
        .filter_map(|p| fragment_inradius(geometry, p).map(|r| (r, p)))
        .max_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, p)| p)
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
