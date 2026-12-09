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
//! first so a sample sits away from edges. Membership is the P3 authority
//! (`membership::point_in_leaf`); an undecided sample moves on.

use truck_certified::indirect_geom::{
    point_in_polygon_explicit, point_in_polygon_explicit_edges, PointInPolygon,
};

use super::geomap::{leaf_extent, point_segment_distance};
use super::nary::{FragmentGeometry, LeafBoundary, LeafSolid};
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
    let mut candidates: Vec<(f64, usize, Point)> = Vec::new();
    for &fragment in component {
        let Some(geometry) = fragments.get(fragment).and_then(|item| item.geometry()) else {
            continue;
        };
        let Some(sample) = fragment_sample_point(geometry) else {
            continue;
        };
        // P3 membership authority: the
        // question is whether the FRAGMENT is inside the other leaf, so the
        // sample must lie on the fragment's exact surface. A polygon
        // (centroid / ear) sample of a large curved fragment sits off the
        // surface by the chord sag: hypercar body (outer - inner) & box, the
        // outer skin's sample was 21.7 mm inside the outer surface and so
        // 7.9 mm inside the 14 mm inset skin -> the outer skin dropped (R6).
        let inradius = fragment_inradius(geometry, sample).unwrap_or(0.0); // H-3: missing inradius sorts last
        candidates.push((inradius, fragment, sample));
    }
    candidates.sort_by(|left, right| right.0.total_cmp(&left.0).then(left.1.cmp(&right.1)));

    // The order is by the polygon sample's inradius, so only the fragments
    // tried need their sample moved onto the surface.
    for (rejected, (inradius, fragment, sample)) in candidates
        .into_iter()
        .take(MAX_FLOAT_SEED_TRIALS)
        .enumerate()
    {
        let Some(geometry) = fragments.get(fragment).and_then(|item| item.geometry()) else {
            continue;
        };
        let sample =
            match owner_leaf.and_then(|leaf| on_surface_sample(leaf, geometry, sample, inradius)) {
                Some(projected) => projected,
                None => {
                    witness::event("r4.membership", "sample_not_projected"); // @witness(r4.membership)
                    sample
                }
            };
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
pub(super) const ON_BOUNDARY_OFFSET: f64 = 1.0e-6;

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
    let delta = ON_BOUNDARY_OFFSET * extent;
    let mut tried = 0usize;
    for &fragment in component {
        if tried >= MAX_FLOAT_SEED_TRIALS {
            break;
        }
        let Some(geometry) = fragments.get(fragment).and_then(|item| item.geometry()) else {
            continue;
        };
        let Some(raw_sample) = fragment_sample_point(geometry) else {
            continue;
        };
        let sample = surface_projected_sample(owner_leaf, geometry, raw_sample);
        // P3: "on the other leaf's boundary" is the authority's band on the
        // true surface (the band its point query refuses in), not the fan's.
        if !super::membership::on_boundary(sample, other) {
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
///
/// This convention (by grown index) and the signature rule's coincident
/// copy (`nclassify`: the lowest-indexed leaf's copy carries the face) act
/// on disjoint fragments: a fragment the coincidence predicate pairs has its
/// bit set from the normals and never propagates, so this one decides only
/// on-boundary fragments that are not coincident (touching along an edge or
/// a point). With one symmetric predicate (P3 `membership::coincident`) the
/// two copies of a shared face never fall under different rules.
pub(super) fn on_boundary_inside(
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

/// The membership R4 reports beside its box seed: the P3 authority
/// (`membership::point_in_leaf`, exact surfaces), its one answer standing for
/// the three votes the callers read.
pub(crate) fn point_in_solid(label: Point, leaf: &LeafSolid) -> (Option<bool>, [Option<bool>; 3]) {
    let answer = super::membership::point_in_leaf(label, leaf);
    (answer, [answer; 3])
}

/// An interior sample of a fragment: its R2 seed when it lies inside the
/// sub-loop, otherwise the outer sub-loop centroid when that is inside.
pub(crate) fn fragment_sample_point(geometry: &FragmentGeometry) -> Option<Point> {
    // A sample on the fragment's own boundary is no interior sample: the
    // vertex centroid of an L-shaped cell is its reflex corner, and there
    // the membership test meets the other leaf's edge and reads the cell as
    // coincident with it. Candidates must lie off every loop edge by more
    // than the exact band.
    let band = super::incidence::exact_at(geometry.vertices());
    let point_in_fragment = |p: Point, vertices: &[[f64; 3]], loops: &[Vec<usize>]| -> bool {
        if !point_in_fragment_exact(p, vertices, loops) {
            return false;
        }
        loops.iter().all(|lp| {
            (0..lp.len()).all(|k| {
                match (vertices.get(lp[k]), vertices.get(lp[(k + 1) % lp.len()])) {
                    (Some(&a), Some(&b)) => point_segment_distance(p, a, b) > band,
                    _ => true,
                }
            })
        })
    };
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
        // Skip zero-area / collinear ear triples so the sample never lands on a
        // boundary edge (where a coincident check against another leaf would
        // fire falsely).
        let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let cross = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        let cross_sq = cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2];
        let ab_sq = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
        let ac_sq = ac[0] * ac[0] + ac[1] * ac[1] + ac[2] * ac[2];
        if !(ab_sq > 0.0 && ac_sq > 0.0 && cross_sq > 1.0e-18 * ab_sq * ac_sq) {
            continue;
        }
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

/// Projects `sample` onto the fragment's exact source surface when an exact
/// surface is available and yields a valid on-surface point; falls back to
/// `sample` on planar/un-netted faces where the polygon sample already lies on
/// the plane.
pub(super) fn surface_projected_sample(
    owner_leaf: &LeafSolid,
    geometry: &FragmentGeometry,
    sample: Point,
) -> Point {
    let inradius = fragment_inradius(geometry, sample).unwrap_or(0.0);
    on_surface_sample(owner_leaf, geometry, sample, inradius).unwrap_or(sample)
}

/// The fragment sample moved onto the fragment's exact source surface: the
/// inverse of `sample` on that face, accepted when the move is less than half
/// the fragment's inradius and the moved point still lies inside the fragment.
/// On a curved face where the 3D polygon centroid sits far off-surface (e.g. a
/// multi-span half-cylinder whose 3D centroid falls inside its bore), falls
/// back to an exact 2D UV interior point lifted through `surface.subs(u, v)`.
/// `None` when the face has no exact surface or no on-surface point is found.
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
    if moved < 0.5 * inradius && point_in_fragment_exact(q, geometry.vertices(), geometry.loops()) {
        witness::event("r4.membership", "sample_on_surface"); // @witness(r4.membership)
        return Some(q);
    }
    if surface.is_planar_fast() {
        return None;
    }
    // Curved face fallback: sample directly in 2D parameter space so chord sag
    // and 3D Newell-plane fold-over (>90° wraps) cannot place the sample off
    // the surface (e.g. inside a cylinder bore).
    if let Some(uv) = uv_interior_sample(owner_leaf, reference, geometry) {
        let p = surface.subs(uv[0], uv[1]);
        let p = [p.x, p.y, p.z];
        if p.iter().all(|c| c.is_finite()) {
            witness::event("r4.membership", "sample_on_surface"); // @witness(r4.membership)
            return Some(p);
        }
    }
    None
}

/// An exact interior point of a fragment for surface-coincidence and membership
/// queries. On any face with a non-affine rational chart (curved surfaces and
/// rational disk caps whose 3D polygon rims suffer chord sagitta), samples the
/// maximum-inradius interior point directly in 2D parameter space and lifts it
/// through `surface.subs(u, v)` so chord sagitta can never push the sample
/// across a curved boundary onto a partner leaf. Falls back to the 3D
/// `most_interior_sample` projected onto the surface on affine planar faces.
pub(super) fn exact_interior_sample(
    owner_leaf: &LeafSolid,
    geometry: &FragmentGeometry,
) -> Option<Point> {
    use truck_geometry::prelude::ParametricSurface;
    let face = geometry.provenance().face();
    let reference = super::nary::FaceRef::new(0, face);
    if let Ok(face_surf) = super::float_cover::face_surface(owner_leaf, reference) {
        let surface = &face_surf.surface;
        if !surface.is_affine_planar() {
            if let Some(uv) = uv_interior_sample(owner_leaf, reference, geometry) {
                let p = surface.subs(uv[0], uv[1]);
                let p = [p.x, p.y, p.z];
                if p.iter().all(|c| c.is_finite()) {
                    witness::event("r4.membership", "sample_on_surface"); // @witness(r4.membership)
                    return Some(p);
                }
            }
        }
    }
    let raw = most_interior_sample(geometry).or_else(|| fragment_sample_point(geometry))?;
    Some(surface_projected_sample(owner_leaf, geometry, raw))
}

/// An interior 2D parameter point of a fragment (strictly inside its outer UV
/// loop and outside every hole UV loop), maximizing UV distance to all outer
/// and hole boundary segments so thin crescents stay strictly inside their true
/// curved boundaries.
fn uv_interior_sample(
    owner_leaf: &LeafSolid,
    reference: super::nary::FaceRef,
    geometry: &FragmentGeometry,
) -> Option<[f64; 2]> {
    let uv_tol = 1.0e-12_f64;
    let uv_in_loops = |loops_uv: &[Vec<[f64; 2]>], pt: [f64; 2]| -> Option<f64> {
        let outer = loops_uv.first()?;
        if !matches!(point_in_polygon_explicit(pt, outer), PointInPolygon::Inside) {
            return None;
        }
        if loops_uv[1..].iter().any(|hole| {
            matches!(
                point_in_polygon_explicit(pt, hole),
                PointInPolygon::Inside | PointInPolygon::OnBoundary
            )
        }) {
            return None;
        }
        let mut min_d = f64::INFINITY;
        for ring in loops_uv {
            let m = ring.len();
            for k in 0..m {
                let d = super::float_cover::point_segment_gap_uv(pt, ring[k], ring[(k + 1) % m]);
                if d <= uv_tol {
                    return None;
                }
                min_d = min_d.min(d);
            }
        }
        min_d.is_finite().then_some(min_d)
    };
    let loops_uv: Vec<Vec<[f64; 2]>> =
        if !geometry.uvs().is_empty() && geometry.uvs().len() == geometry.vertices().len() {
            let uvs = geometry.uvs();
            geometry
                .loops()
                .iter()
                .map(|loop_| {
                    loop_
                        .iter()
                        .filter_map(|&idx| uvs.get(idx).copied())
                        .collect()
                })
                .collect()
        } else if geometry.loops().len() == 1
            && geometry
                .edge_sources()
                .iter()
                .all(|s| *s == super::nary::CellSegmentSource::FaceBoundary)
        {
            let authored = super::float_cover::authored_loop_uv(owner_leaf, reference)?;
            if authored.len() != geometry.loops()[0].len() {
                return None;
            }
            vec![authored]
        } else {
            return None;
        };
    let outer = loops_uv.first()?;
    let n = outer.len();
    if n < 3 {
        return None;
    }
    let mut candidates: Vec<[f64; 2]> = Vec::with_capacity(n + 1);
    candidates.push([
        outer.iter().map(|p| p[0]).sum::<f64>() / n as f64,
        outer.iter().map(|p| p[1]).sum::<f64>() / n as f64,
    ]);
    for i in 0..n {
        let a = outer[(i + n - 1) % n];
        let b = outer[i];
        let d = outer[(i + 1) % n];
        candidates.push([(a[0] + b[0] + d[0]) / 3.0, (a[1] + b[1] + d[1]) / 3.0]);
    }
    let base = candidates.len().min(64);
    for i in 0..base {
        for j in i + 1..base {
            let (p, q) = (candidates[i], candidates[j]);
            candidates.push([0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])]);
        }
    }
    let mut best: Option<(f64, [f64; 2])> = None;
    for pt in candidates {
        if let Some(inrad) = uv_in_loops(&loops_uv, pt) {
            if best.is_none_or(|(best_r, _)| inrad > best_r) {
                best = Some((inrad, pt));
            }
        }
    }
    best.map(|(_, pt)| pt)
}

/// The candidate interior point of a fragment farthest from its outer
/// sub-loop (R4's direct fallback samples with it; as the general sample it
/// regressed glazing and F1 suspension_front m044 / suspension_rear m067,
/// 2026-11-22): the R2 seed, the vertex centroid, every ear centroid, and the
/// midpoint of each candidate pair (cheap, deterministic), kept only when
/// inside the fragment.
pub(crate) fn most_interior_sample(geometry: &FragmentGeometry) -> Option<Point> {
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
    let band = super::incidence::exact_at(vertices);
    let mut edges: Vec<(Point, Point)> = Vec::new();
    for lp in geometry.loops() {
        for index in 0..lp.len() {
            let a = *vertices.get(*lp.get(index)?)?;
            let b = *vertices.get(*lp.get((index + 1) % lp.len())?)?;
            edges.push((a, b));
        }
    }
    let mut best: Option<(f64, Point)> = None;
    for p in candidates {
        // Early-exit inradius check: if any boundary edge (outer or hole) is
        // closer than the current best inradius (or within the exact band),
        // this candidate cannot win (skipping the rest of the edges and the
        // full `point_in_fragment` test).
        let threshold = best.map_or(band, |(r, _)| r);
        let mut min_d = f64::INFINITY;
        let mut pruned = false;
        for &(a, b) in &edges {
            let d = point_segment_distance(p, a, b);
            if d < threshold || d <= band {
                pruned = true;
                break;
            }
            if d < min_d {
                min_d = d;
            }
        }
        if pruned || !min_d.is_finite() {
            continue;
        }
        if point_in_fragment_exact(p, vertices, geometry.loops()) {
            // Match `Iterator::max_by` tie-breaking: keep the last candidate on equal inradius.
            if best.is_none_or(|(r, _)| min_d.total_cmp(&r).is_ge()) {
                best = Some((min_d, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn point_in_fragment_exact(seed: Point, vertices: &[[f64; 3]], loops: &[Vec<usize>]) -> bool {
    let Some(outer) = loops.first() else {
        return false;
    };
    if !point_in_loop_exact(seed, vertices, outer) {
        return false;
    }
    for hole in loops.iter().skip(1) {
        if point_in_loop_exact(seed, vertices, hole) {
            return false;
        }
    }
    true
}

fn point_in_loop_exact(seed: Point, vertices: &[[f64; 3]], loop_: &[usize]) -> bool {
    let n = loop_.len();
    if n < 3 {
        return false;
    }
    let mut normal = [0.0_f64; 3];
    for i in 0..n {
        let (Some(a), Some(b)) = (vertices.get(loop_[i]), vertices.get(loop_[(i + 1) % n])) else {
            return false;
        };
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let drop_axis = if normal[0].abs() >= normal[1].abs() && normal[0].abs() >= normal[2].abs() {
        0usize
    } else if normal[1].abs() >= normal[2].abs() {
        1usize
    } else {
        2usize
    };
    let project = |p: Point| -> [f64; 2] {
        match drop_axis {
            0 => [p[1], p[2]],
            1 => [p[0], p[2]],
            _ => [p[0], p[1]],
        }
    };
    let seed2 = project(seed);
    let edges = (0..n).map(|i| {
        (
            project(vertices[loop_[i]]),
            project(vertices[loop_[(i + 1) % n]]),
        )
    });
    matches!(
        point_in_polygon_explicit_edges(seed2, edges),
        PointInPolygon::Inside
    )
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
