#![deny(clippy::unwrap_used)]

//! A surface-aware volume of an assembled result (diagnostic; decides
//! nothing).
//!
//! The faceted measure triangulates every face loop from its boundary vertices
//! only, so a curved face is replaced by a "soap film" over its boundary; when
//! a Boolean splits such a face, the two films do not sum to the whole and
//! inclusion-exclusion cannot close (drivetrain m024: 3586 mm3 over four
//! spline-section loft cutters). Here each result face is measured on its
//! source surface: by the divergence theorem
//!
//!   V = 1/3 * sum over faces of the integral over the face's uv region of
//!       S(u, v) . (S_u x S_v) du dv,
//!
//! with the uv region the face loop's vertices inverted onto the source face
//! (walking the loop, each inversion hinted by the previous vertex's uv, so a
//! folded chart does not jump to its second preimage) and triangulated in the
//! plane of the chart, which is unambiguous. Each uv triangle is integrated by
//! a 7-point degree-5 rule on recursively quartered sub-triangles until two
//! levels agree. A face split by a Boolean partitions its uv domain, so the
//! halves sum to the whole up to quadrature error.

use std::collections::BTreeMap;

use truck_geometry::prelude::{ParametricSurface, SearchNearestParameter};

use super::nary::{CarrierProjection, FaceProvenance, FaceRef, LeafBoundary, LeafSolid};

type ChartEdgeUses = BTreeMap<(usize, usize), Vec<(usize, usize, EdgeImage)>>;

fn closed_pairs<T: Copy>(slice: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    slice
        .iter()
        .copied()
        .zip(slice.iter().copied().cycle().skip(1))
}

/// The surface volume and its evidence counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurfaceVolume {
    /// 1/3 of the summed flux of the position field through every face.
    pub volume: f64,
    /// Loop vertices whose inversion missed their point by more than 1e-6 mm
    /// (their best uv was used; a nonzero count makes the volume suspect).
    pub unverified: usize,
    /// Faces with no provenance row or no source surface (measured faceted).
    pub unmapped: usize,
    /// Edges not used exactly twice in opposite directions (no strip; the
    /// surface is open there and the volume is suspect).
    pub open_edges: usize,
}

const INVERSION_TOL: f64 = 1.0e-6;

/// Dunavant 7-point rule on the unit triangle (degree 5): barycentric
/// (a, b) coordinates of the point and its weight (weights sum to 1).
const RULE: [(f64, f64, f64); 7] = [
    (1.0 / 3.0, 1.0 / 3.0, 0.225),
    (
        0.059_715_871_789_769_8,
        0.470_142_064_105_115_1,
        0.132_394_152_788_506_2,
    ),
    (
        0.470_142_064_105_115_1,
        0.059_715_871_789_769_8,
        0.132_394_152_788_506_2,
    ),
    (
        0.470_142_064_105_115_1,
        0.470_142_064_105_115_1,
        0.132_394_152_788_506_2,
    ),
    (
        0.797_426_985_353_087_3,
        0.101_286_507_323_456_3,
        0.125_939_180_544_827_1,
    ),
    (
        0.101_286_507_323_456_3,
        0.797_426_985_353_087_3,
        0.125_939_180_544_827_1,
    ),
    (
        0.101_286_507_323_456_3,
        0.101_286_507_323_456_3,
        0.125_939_180_544_827_1,
    ),
];

use super::fast_surface::SharedSurface;

fn flux<S: truck_geometry::prelude::ParametricSurface3D>(surface: &S, u: f64, v: f64) -> f64 {
    let p = surface.subs(u, v);
    let su = surface.uder(u, v);
    let sv = surface.vder(u, v);
    let n = [
        su.y * sv.z - su.z * sv.y,
        su.z * sv.x - su.x * sv.z,
        su.x * sv.y - su.y * sv.x,
    ];
    p.x * n[0] + p.y * n[1] + p.z * n[2]
}

/// The signed integral of `flux` over the uv triangle (a, b, c): positive for
/// a counter-clockwise triangle.
fn triangle_rule<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
) -> f64 {
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut sum = 0.0;
    for (s, t, w) in RULE {
        let u = a[0] + s * (b[0] - a[0]) + t * (c[0] - a[0]);
        let v = a[1] + s * (b[1] - a[1]) + t * (c[1] - a[1]);
        sum += w * flux(surface, u, v);
    }
    0.5 * det * sum
}

fn quartered<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
    level: usize,
) -> f64 {
    if level == 0 {
        return triangle_rule(surface, a, b, c);
    }
    let mid = |p: [f64; 2], q: [f64; 2]| [0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])];
    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
    quartered(surface, a, ab, ca, level - 1)
        + quartered(surface, ab, b, bc, level - 1)
        + quartered(surface, ca, bc, c, level - 1)
        + quartered(surface, ab, bc, ca, level - 1)
}

/// The triangle integral refined until two successive levels agree to 1e-12
/// relative (or 1e-12 absolute), at most five quarterings.
fn triangle_integral<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    a: [f64; 2],
    b: [f64; 2],
    c: [f64; 2],
) -> f64 {
    let mut previous = quartered(surface, a, b, c, 0);
    for level in 1..=5 {
        let next = quartered(surface, a, b, c, level);
        if (next - previous).abs() <= 1.0e-12 * next.abs().max(1.0) {
            return next;
        }
        previous = next;
    }
    previous
}

fn gap<S: truck_geometry::prelude::ParametricSurface3D>(
    surface: &S,
    uv: (f64, f64),
    point: [f64; 3],
) -> f64 {
    let q = surface.subs(uv.0, uv.1);
    ((q.x - point[0]).powi(2) + (q.y - point[1]).powi(2) + (q.z - point[2]).powi(2)).sqrt()
}

/// The uv of `point` on `surface`: hinted search first, then unhinted, then a
/// 5x5 grid of hints; the best candidate and whether it verified.
pub(super) fn invert<S>(
    surface: &S,
    point: [f64; 3],
    hint: Option<(f64, f64)>,
) -> ((f64, f64), bool)
where
    S: truck_geometry::prelude::ParametricSurface3D
        + SearchNearestParameter<truck_geometry::prelude::D2, Point = truck_base::cgmath64::Point3>,
{
    let target = truck_base::cgmath64::Point3::new(point[0], point[1], point[2]);
    let mut best: Option<((f64, f64), f64)> = None;
    // A uv outside the face's [0, 1]^2 domain is the surface's extension,
    // not the face (drivetrain m031 face 442: u = -1.07, v = 1.55 passed
    // near its points and flipped the face's flux); such candidates are
    // rejected and the in-domain dense sample decides.
    let in_domain = |uv: (f64, f64)| {
        (-1.0e-9..=1.0 + 1.0e-9).contains(&uv.0) && (-1.0e-9..=1.0 + 1.0e-9).contains(&uv.1)
    };
    let consider = |best: &mut Option<((f64, f64), f64)>, uv: Option<(f64, f64)>| {
        if let Some(uv) = uv.filter(|uv| in_domain(*uv)) {
            let g = gap(surface, uv, point);
            if best.is_none_or(|(_, current)| g < current) {
                *best = Some((uv, g));
            }
        }
    };
    if hint.is_some() {
        consider(
            &mut best,
            surface.search_nearest_parameter(target, hint, 30),
        );
    }
    if best.is_none_or(|(_, g)| g > INVERSION_TOL) {
        consider(
            &mut best,
            surface.search_nearest_parameter(target, None, 30),
        );
    }
    if best.is_none_or(|(_, g)| g > INVERSION_TOL) {
        for i in 0..5 {
            for j in 0..5 {
                let h = (0.1 + 0.2 * i as f64, 0.1 + 0.2 * j as f64);
                consider(
                    &mut best,
                    surface.search_nearest_parameter(target, Some(h), 30),
                );
            }
        }
    }
    if best.is_none_or(|(_, g)| g > INVERSION_TOL) {
        // A dense sample of the chart, then a search from the nearest sample
        // (a stalled Newton start on a curved band misses by up to ~1 mm).
        let n = 32usize;
        let mut nearest: Option<((f64, f64), f64)> = None;
        for i in 0..=n {
            for j in 0..=n {
                let uv = (i as f64 / n as f64, j as f64 / n as f64);
                let g = gap(surface, uv, point);
                if nearest.is_none_or(|(_, current)| g < current) {
                    nearest = Some((uv, g));
                }
            }
        }
        if let Some((uv, g)) = nearest {
            if best.is_none_or(|(_, current)| g < current) {
                best = Some((uv, g));
            }
            consider(
                &mut best,
                surface.search_nearest_parameter(target, Some(uv), 50),
            );
        }
    }
    match best {
        Some((uv, g)) => (uv, g <= INVERSION_TOL),
        None => ((0.5, 0.5), false),
    }
}

/// Each loop vertex's uv as the edge into it arrives (`.0`) and as the edge
/// out of it departs (`.1`). They differ only at a vertex where the chart is
/// collapsed (zero Jacobian, a loft apex): there each edge's uv is that of a
/// point just along the edge, moved onto the collapsed side.
fn pole_uvs<S>(surface: &S, points: &[[f64; 3]], uvs: &[[f64; 2]]) -> (Vec<[f64; 2]>, Vec<[f64; 2]>)
where
    S: truck_geometry::prelude::ParametricSurface3D
        + SearchNearestParameter<truck_geometry::prelude::D2, Point = truck_base::cgmath64::Point3>,
{
    let (mut arrive, mut depart) = (uvs.to_vec(), uvs.to_vec());
    let n = uvs.len();
    if n < 3 || points.len() != n {
        return (arrive, depart);
    }
    for (k, (&[u, v], &p)) in uvs.iter().zip(points.iter()).enumerate() {
        use truck_base::cgmath64::InnerSpace;
        let (su, sv) = (surface.uder(u, v), surface.vder(u, v));
        let (lu, lv) = (su.magnitude(), sv.magnitude());
        let jacobian = su.cross(sv).magnitude();
        let bound = 1.0e-10 * (lu * lu + lv * lv); // H-3
        if jacobian.is_nan() || bound.is_nan() || jacobian > bound {
            continue;
        }
        // The collapsed direction is the one along which the point does not
        // move; the side is the line through `uvs[k]` in that direction.
        let collapsed_u = lu <= lv;
        let onto_side = |uv: (f64, f64)| {
            if collapsed_u {
                [uv.0, v]
            } else {
                [u, uv.1]
            }
        };
        let near = |other: [f64; 3]| {
            let t = 1.0e-4;
            [
                p[0] + t * (other[0] - p[0]),
                p[1] + t * (other[1] - p[1]),
                p[2] + t * (other[2] - p[2]),
            ]
        };
        let (Some(&previous), Some(&next)) = (points.get((k + n - 1) % n), points.get((k + 1) % n))
        else {
            continue;
        };
        let (inbound, ok_in) = invert(surface, near(previous), Some((u, v)));
        let (outbound, ok_out) = invert(surface, near(next), Some((u, v)));
        if ok_in && ok_out {
            if let (Some(arr_slot), Some(dep_slot)) = (arrive.get_mut(k), depart.get_mut(k)) {
                *arr_slot = onto_side(inbound);
                *dep_slot = onto_side(outbound);
            }
            crate::boolean::witness::event("surface", "pole_vertex_split"); // @witness(surface.pole_vertex_split)
        }
    }
    (arrive, depart)
}

/// The surface volume of `boundary`, whose faces' sources are `provenance`
/// rows into `leaves`.
pub fn surface_volume(
    leaves: &[LeafSolid],
    boundary: &LeafBoundary,
    provenance: &[FaceProvenance],
) -> SurfaceVolume {
    let mut out = SurfaceVolume::default();
    let source: BTreeMap<u32, (usize, u32)> = provenance
        .iter()
        .map(|row| (row.result_face(), (row.source_leaf(), row.source_face())))
        .collect();
    let mut surfaces: BTreeMap<(usize, u32), Option<SharedSurface>> = BTreeMap::new();
    let vertices = boundary.vertices();
    let mut total = 0.0;
    // Every directed use of an undirected edge, with that face's image of it.
    let mut uses: ChartEdgeUses = BTreeMap::new();
    for (face_index, face) in boundary.faces().iter().enumerate() {
        let points: Vec<[f64; 3]> = face
            .loop_()
            .iter()
            .filter_map(|index| vertices.get(*index).copied())
            .collect();
        let surface = source.get(&(face_index as u32)).and_then(|&(leaf, src)| {
            surfaces
                .entry((leaf, src))
                .or_insert_with(|| {
                    leaves.get(leaf).and_then(|solid| {
                        super::float_cover::face_surface(solid, FaceRef::new(leaf, src))
                            .ok()
                            .map(|found| found.surface)
                    })
                })
                .clone()
        });
        let Some(surface) = surface else {
            out.unmapped += 1;
            for lp in face.all_loops() {
                for (from, to) in closed_pairs(lp) {
                    if let (Some(&a), Some(&b)) = (vertices.get(from), vertices.get(to)) {
                        uses.entry((from.min(to), from.max(to))).or_default().push((
                            from,
                            to,
                            EdgeImage::Segment(a, b),
                        ));
                    }
                }
            }
            // The faceted contribution (3x, to share the 1/3 below).
            for [i, j, k] in super::nassemble::triangulate_leaf_face(vertices, face) {
                let (Some(&a), Some(&b), Some(&c)) =
                    (vertices.get(i), vertices.get(j), vertices.get(k))
                else {
                    continue;
                };
                total += (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 2.0;
            }
            continue;
        };
        // A face whose source was authored on a planar carrier frame: its
        // vertex fan gives the flux through the polygon exactly, and the edge
        // strips below add the regions between its straight edges and the
        // neighbours' curved images. This needs no chart, so a face merged
        // from several authored charts of one carrier (a loft cap of many
        // triangles) is measured whole. The plane is the authored frame; a
        // vertex off it by more than the inversion tolerance is counted
        // unverified, as a chart miss is.
        let frame = source.get(&(face_index as u32)).and_then(|&(leaf, src)| {
            leaves
                .get(leaf)
                .and_then(|solid| solid.boundary().faces().get(src as usize))
                .and_then(|authored| match authored.span_uv_domain() {
                    Some(CarrierProjection::PlanarFrame { origin, e1, e2 }) => {
                        Some((origin, e1, e2))
                    }
                    Some(CarrierProjection::SpanUv { .. }) | None => None,
                })
        });
        if let Some((origin, e1, e2)) = frame {
            let normal = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            for index in face.all_loops().flatten() {
                let Some(p) = vertices.get(*index) else {
                    continue;
                };
                let residual = ((p[0] - origin[0]) * normal[0]
                    + (p[1] - origin[1]) * normal[1]
                    + (p[2] - origin[2]) * normal[2])
                    .abs();
                if residual > INVERSION_TOL {
                    out.unverified += 1;
                }
            }
            {
                for lp in face.all_loops() {
                    let Some(&a) = lp.first().and_then(|i| vertices.get(*i)) else {
                        continue;
                    };
                    for (from, to) in closed_pairs(lp) {
                        let (Some(&b), Some(&c)) = (vertices.get(from), vertices.get(to)) else {
                            continue;
                        };
                        uses.entry((from.min(to), from.max(to))).or_default().push((
                            from,
                            to,
                            EdgeImage::Segment(b, c),
                        ));
                        total += (a[0] * (b[1] * c[2] - b[2] * c[1])
                            + a[1] * (b[2] * c[0] - b[0] * c[2])
                            + a[2] * (b[0] * c[1] - b[1] * c[0]))
                            / 2.0;
                    }
                }
                continue;
            }
        }
        // Each loop is imaged in the face's chart and integrated on its own.
        // The ear clip keeps a loop's winding, and a hole runs opposite to the
        // outer loop, so the hole's flux enters with the opposite sign and the
        // sum is the flux through the holed region.
        let mut uvs: Vec<[f64; 2]> = Vec::new();
        let mut face_flux = 0.0;
        for (loop_index, ring) in face.all_loops().enumerate() {
            let loop_points: Vec<[f64; 3]> = ring
                .iter()
                .filter_map(|index| vertices.get(*index).copied())
                .collect();
            let mut loop_uvs: Vec<[f64; 2]> = Vec::with_capacity(loop_points.len());
            let mut hint: Option<(f64, f64)> = None;
            for point in &loop_points {
                let (uv, verified) = invert(&surface, *point, hint);
                if !verified {
                    out.unverified += 1;
                    if crate::boolean::diag::on("LOOK_SURFACE_TRACE") {
                        eprintln!(
                            "SURFMISS face={face_index} loop={loop_index} source={:?} point={point:?} uv={uv:?} gap={:.3e}",
                            source.get(&(face_index as u32)),
                            gap(&surface, uv, *point)
                        );
                    }
                }
                hint = Some(uv);
                loop_uvs.push([uv.0, uv.1]);
            }
            // A vertex on a collapsed side (a loft apex: the whole side maps
            // to one point) has no single uv: the edge into it arrives along
            // its own ruling and the edge out leaves along another, and the
            // chart region between them along the side is part of the face.
            // Each edge takes the uv it reaches the side with.
            let (arrive, depart) = pole_uvs(&surface, &loop_points, &loop_uvs);
            if ring.len() == loop_uvs.len() {
                for ((from, to), (&dep, &arr)) in
                    closed_pairs(ring).zip(depart.iter().zip(arrive.iter().cycle().skip(1)))
                {
                    uses.entry((from.min(to), from.max(to))).or_default().push((
                        from,
                        to,
                        EdgeImage::Chart(surface.clone(), dep, arr),
                    ));
                }
            }
            let mut polygon: Vec<[f64; 2]> = Vec::with_capacity(loop_uvs.len());
            for (&arr, &dep) in arrive.iter().zip(depart.iter()) {
                polygon.push(arr);
                if dep != arr {
                    polygon.push(dep);
                }
            }
            let flat: Vec<[f64; 3]> = polygon.iter().map(|uv| [uv[0], uv[1], 0.0]).collect();
            for [i, j, k] in super::nassemble::triangulate_loop(&flat) {
                if let (Some(&pi), Some(&pj), Some(&pk)) =
                    (polygon.get(i), polygon.get(j), polygon.get(k))
                {
                    face_flux += triangle_integral(&surface, pi, pj, pk);
                }
            }
            if loop_index == 0 {
                uvs = loop_uvs;
            }
        }
        total += face_flux;
        if std::env::var("LOOK_SURFACE_UVS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            == Some(face_index)
        {
            for (k, (uv, p)) in uvs.iter().zip(points.iter()).enumerate() {
                let su = surface.uder(uv[0], uv[1]);
                let sv = surface.vder(uv[0], uv[1]);
                let jac = ((su.y * sv.z - su.z * sv.y).powi(2)
                    + (su.z * sv.x - su.x * sv.z).powi(2)
                    + (su.x * sv.y - su.y * sv.x).powi(2))
                .sqrt();
                eprintln!(
                    "SURFUV face={face_index} k={k} uv=({:.6},{:.6}) jac={jac:.3e} p={p:?}",
                    uv[0], uv[1]
                );
            }
        }
        if crate::boolean::diag::on("LOOK_SURFACE_FACES") {
            let mut faceted = 0.0;
            for [i, j, k] in super::nassemble::triangulate_loop(&points) {
                let (Some(&a), Some(&b), Some(&c)) = (points.get(i), points.get(j), points.get(k))
                else {
                    continue;
                };
                faceted += (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 2.0;
            }
            let uv_area: f64 = closed_pairs(&uvs)
                .map(|(p, q)| p[0] * q[1] - q[0] * p[1])
                .sum::<f64>()
                * 0.5;
            eprintln!(
                "SURFFACE face={face_index} source={:?} n={} flux3={:.6} faceted3={:.6} diff={:.6} uv_area={uv_area:.6}",
                source.get(&(face_index as u32)),
                points.len(),
                face_flux,
                faceted,
                face_flux - faceted
            );
        }
    }
    // Close the surface: the two faces of a shared edge image it in their own
    // charts; the ruled strip between the two images, oriented so its boundary
    // cancels both faces' edge pieces, makes the union closed. A strip is
    // zero where both images coincide (straight edges on affine charts).
    for list in uses.values() {
        let [(a, b, first), (c, d, second)] = list.as_slice() else {
            out.open_edges += 1;
            continue;
        };
        if !(c == b && d == a) {
            out.open_edges += 1;
            continue;
        }
        total += strip_integral(first, second);
    }
    out.volume = total / 3.0;
    out
}

/// One face's image of an edge between two consecutive loop vertices.
#[derive(Clone)]
enum EdgeImage {
    /// The face surface on the uv segment from the first vertex's uv to the
    /// second's.
    Chart(SharedSurface, [f64; 2], [f64; 2]),
    /// A straight 3D segment (an unmapped face).
    Segment([f64; 3], [f64; 3]),
}

impl EdgeImage {
    /// The point and derivative at `t` in [0, 1], from the use's first vertex.
    fn at(&self, t: f64) -> ([f64; 3], [f64; 3]) {
        match self {
            EdgeImage::Chart(surface, p, q) => {
                let (du, dv) = (q[0] - p[0], q[1] - p[1]);
                let (u, v) = (p[0] + t * du, p[1] + t * dv);
                let x = surface.subs(u, v);
                let su = surface.uder(u, v);
                let sv = surface.vder(u, v);
                (
                    [x.x, x.y, x.z],
                    [
                        su.x * du + sv.x * dv,
                        su.y * du + sv.y * dv,
                        su.z * du + sv.z * dv,
                    ],
                )
            }
            EdgeImage::Segment(a, b) => (
                [
                    a[0] + t * (b[0] - a[0]),
                    a[1] + t * (b[1] - a[1]),
                    a[2] + t * (b[2] - a[2]),
                ],
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            ),
        }
    }
}

/// The flux of the position field through the ruled strip
/// r(s, t) = (1 - s) g1(t) + s g2(t), with g1 the first use's image (a -> b)
/// and g2 the second use's image reversed (it runs b -> a), normal
/// r_s x r_t: the unit square's counter-clockwise boundary runs g2 forward
/// and g1 backward, cancelling the two faces' boundary pieces.
fn strip_integral(first: &EdgeImage, second: &EdgeImage) -> f64 {
    // Gauss-Legendre: 2 points in s (the integrand is quadratic in s),
    // 8 points in t on halved intervals until two levels agree.
    const S2: [(f64, f64); 2] = [
        (0.211_324_865_405_187_1, 0.5),
        (0.788_675_134_594_812_9, 0.5),
    ];
    const G8: [(f64, f64); 8] = [
        (0.019_855_071_751_231_8, 0.050_614_268_145_188_1),
        (0.101_666_761_293_186_6, 0.111_190_517_226_687_2),
        (0.237_233_795_041_835_5, 0.156_853_322_938_943_6),
        (0.408_282_678_752_175_1, 0.181_341_891_689_181_1),
        (0.591_717_321_247_825, 0.181_341_891_689_181_1),
        (0.762_766_204_958_164_5, 0.156_853_322_938_943_6),
        (0.898_333_238_706_813_4, 0.111_190_517_226_687_2),
        (0.980_144_928_248_768_2, 0.050_614_268_145_188_1),
    ];
    let integrand = |t: f64| -> f64 {
        let (g1, d1) = first.at(t);
        let (g2r, d2r) = second.at(1.0 - t);
        let d2 = [-d2r[0], -d2r[1], -d2r[2]];
        let rs = [g2r[0] - g1[0], g2r[1] - g1[1], g2r[2] - g1[2]];
        let mut sum = 0.0;
        for (s, w) in S2 {
            let r = [g1[0] + s * rs[0], g1[1] + s * rs[1], g1[2] + s * rs[2]];
            let rt = [
                (1.0 - s) * d1[0] + s * d2[0],
                (1.0 - s) * d1[1] + s * d2[1],
                (1.0 - s) * d1[2] + s * d2[2],
            ];
            let n = [
                rs[1] * rt[2] - rs[2] * rt[1],
                rs[2] * rt[0] - rs[0] * rt[2],
                rs[0] * rt[1] - rs[1] * rt[0],
            ];
            sum += w * (r[0] * n[0] + r[1] * n[1] + r[2] * n[2]);
        }
        sum
    };
    let interval = |lo: f64, hi: f64| -> f64 {
        G8.iter()
            .map(|(x, w)| w * integrand(lo + x * (hi - lo)))
            .sum::<f64>()
            * (hi - lo)
    };
    let mut pieces = 1usize;
    let mut previous = interval(0.0, 1.0);
    while pieces < 64 {
        pieces *= 2;
        let step = 1.0 / pieces as f64;
        let next: f64 = (0..pieces)
            .map(|k| interval(k as f64 * step, (k + 1) as f64 * step))
            .sum();
        if (next - previous).abs() <= 1.0e-12 * next.abs().max(1.0) {
            return next;
        }
        previous = next;
    }
    previous
}
