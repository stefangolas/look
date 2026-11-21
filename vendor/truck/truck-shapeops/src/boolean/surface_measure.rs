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

use truck_base::cgmath64::Vector4;
use truck_geometry::prelude::{NurbsSurface, ParametricSurface, SearchNearestParameter};

use super::nary::{FaceProvenance, FaceRef, LeafBoundary, LeafSolid};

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

fn flux(surface: &NurbsSurface<Vector4>, u: f64, v: f64) -> f64 {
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
fn triangle_rule(surface: &NurbsSurface<Vector4>, a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    let det = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut sum = 0.0;
    for (s, t, w) in RULE {
        let u = a[0] + s * (b[0] - a[0]) + t * (c[0] - a[0]);
        let v = a[1] + s * (b[1] - a[1]) + t * (c[1] - a[1]);
        sum += w * flux(surface, u, v);
    }
    0.5 * det * sum
}

fn quartered(
    surface: &NurbsSurface<Vector4>,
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
fn triangle_integral(
    surface: &NurbsSurface<Vector4>,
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

fn gap(surface: &NurbsSurface<Vector4>, uv: (f64, f64), point: [f64; 3]) -> f64 {
    let q = surface.subs(uv.0, uv.1);
    ((q.x - point[0]).powi(2) + (q.y - point[1]).powi(2) + (q.z - point[2]).powi(2)).sqrt()
}

/// The uv of `point` on `surface`: hinted search first, then unhinted, then a
/// 5x5 grid of hints; the best candidate and whether it verified.
fn invert(
    surface: &NurbsSurface<Vector4>,
    point: [f64; 3],
    hint: Option<(f64, f64)>,
) -> ((f64, f64), bool) {
    let target = truck_base::cgmath64::Point3::new(point[0], point[1], point[2]);
    let mut best: Option<((f64, f64), f64)> = None;
    let consider = |best: &mut Option<((f64, f64), f64)>, uv: Option<(f64, f64)>| {
        if let Some(uv) = uv {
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
    match best {
        Some((uv, g)) => (uv, g <= INVERSION_TOL),
        None => ((0.5, 0.5), false),
    }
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
    let mut surfaces: BTreeMap<(usize, u32), Option<NurbsSurface<Vector4>>> = BTreeMap::new();
    let vertices = boundary.vertices();
    let mut total = 0.0;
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
            // The faceted contribution (3x, to share the 1/3 below).
            for [i, j, k] in super::nassemble::triangulate_loop(&points) {
                let (a, b, c) = (points[i], points[j], points[k]);
                total += (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 2.0;
            }
            continue;
        };
        let mut uvs: Vec<[f64; 2]> = Vec::with_capacity(points.len());
        let mut hint: Option<(f64, f64)> = None;
        for point in &points {
            let (uv, verified) = invert(&surface, *point, hint);
            if !verified {
                out.unverified += 1;
            }
            hint = Some(uv);
            uvs.push([uv.0, uv.1]);
        }
        // The uv loop is planar: its ear clip is unambiguous and keeps the
        // loop's winding.
        let flat: Vec<[f64; 3]> = uvs.iter().map(|uv| [uv[0], uv[1], 0.0]).collect();
        for [i, j, k] in super::nassemble::triangulate_loop(&flat) {
            total += triangle_integral(&surface, uvs[i], uvs[j], uvs[k]);
        }
    }
    out.volume = total / 3.0;
    out
}
