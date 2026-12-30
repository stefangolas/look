//! P3 membership authority (docs/INCIDENCE_AUTHORITY_PLAN.md §3).
//!
//! One geometry answers every membership question: each authored face is its
//! EXACT surface (R1's net, or the exact bilinear quad) with its true trim
//! (the loop's uv polygon), or, for a net-less non-quad face, its plane and
//! corner polygon. There are no corner fans, surface meshes or consensus
//! votes here.
//!
//! - [`point_in_leaf`] (M1): inside / outside, or `None` when the point lies
//!   within the boundary band of the leaf's true surface or no ray decides.
//! - [`coincident`] (M2): the other leaves a fragment lies flat on, with
//!   whether the outward normals agree. The SAME predicate decides every
//!   copy of a shared region, so the two copies of a coincident face are
//!   always paired (the signature rule then keeps exactly one).
//!
//! The only membership rule (P3). Grade: FloatDecided (an
//! inverter and a sampled ray search decide; nothing here is certified).

use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use truck_base::cgmath64::InnerSpace;
use truck_geometry::prelude::ParametricSurface;

use super::float_cover::{authored_loop_uv, face_surface, face_trim, point_segment_gap_uv};
use super::nary::{FaceRef, LeafSolid};

type Point = [f64; 3];

/// The boundary band of M1, per unit of the leaf's extent (the band the old
/// ray membership used, now measured on the true surface).
const BOUNDARY_BAND: f64 = super::geomap::BOUNDARY_BAND;
/// The largest sine between two normals still called parallel.
const COINCIDENT_SINE: f64 = 1.0e-6;
/// Ray directions: none contains an axis-aligned feature.
const DIRECTIONS: [[f64; 3]; 3] = [
    [0.9213, 0.3374, 0.1931],
    [0.2517, 0.8869, 0.3874],
    [0.3592, 0.1491, 0.9213],
];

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
fn norm(a: Point) -> f64 {
    dot(a, a).sqrt()
}
fn scale3(a: Point, s: f64) -> Point {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn unit(a: Point) -> Option<Point> {
    let n = norm(a);
    (n > 0.0 && n.is_finite()).then(|| [a[0] / n, a[1] / n, a[2] / n])
}

/// A face's trimmed parameter domain: the outer loop and its holes.
struct UvTrim {
    outer: Vec<[f64; 2]>,
    holes: Vec<Vec<[f64; 2]>>,
    u_bounds: [f64; 2],
    v_bounds: [f64; 2],
    uv_slack: f64,
}

impl UvTrim {
    fn new(outer: Vec<[f64; 2]>, holes: Vec<Vec<[f64; 2]>>) -> Self {
        let mut u_min = f64::INFINITY;
        let mut u_max = f64::NEG_INFINITY;
        let mut v_min = f64::INFINITY;
        let mut v_max = f64::NEG_INFINITY;
        for uv in outer.iter().chain(holes.iter().flat_map(|h| h.iter())) {
            u_min = u_min.min(uv[0]);
            u_max = u_max.max(uv[0]);
            v_min = v_min.min(uv[1]);
            v_max = v_max.max(uv[1]);
        }
        if !(u_min.is_finite() && u_max.is_finite() && v_min.is_finite() && v_max.is_finite()) {
            u_min = 0.0;
            u_max = 1.0;
            v_min = 0.0;
            v_max = 1.0;
        }
        let span = (u_max - u_min).max(v_max - v_min);
        let uv_slack = super::incidence::exact_uv_for_span(if span > 0.0 { span } else { 1.0 });
        Self {
            outer,
            holes,
            u_bounds: [u_min, u_max],
            v_bounds: [v_min, v_max],
            uv_slack,
        }
    }

    fn rings(&self) -> impl Iterator<Item = &Vec<[f64; 2]>> {
        std::iter::once(&self.outer).chain(self.holes.iter())
    }

    /// Within the face's scaled parameter slack of a side of the outer loop or of any hole.
    fn on_side(&self, uv: [f64; 2]) -> bool {
        self.rings().any(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .any(|(&a, &b)| point_segment_gap_uv(uv, a, b) <= self.uv_slack)
        })
    }

    /// Inside the outer loop and outside every hole.
    fn inside(&self, uv: [f64; 2]) -> bool {
        super::incidence::uv_in_polygon(&self.outer, uv)
            && !self
                .holes
                .iter()
                .any(|hole| super::incidence::uv_in_polygon(hole, uv))
    }
}

struct SurfaceShape {
    surface: super::fast_surface::SharedSurface,
    /// Lazy 17x17 sample of the chart and its sag bound, populated only on
    /// non-planar faces that are actually projected or hit by a ray.
    chart: std::sync::OnceLock<(Vec<([f64; 2], Point)>, f64)>,
    trim: UvTrim,
    /// `(outward unit normal, offset)` when every control point lies on
    /// one plane (to rounding). Outward is `sign(uv area) * (S_u x S_v)`:
    /// the loop runs counter-clockwise about the outward normal, so its
    /// uv image is counter-clockwise exactly when the surface map
    /// preserves that orientation.
    plane: Option<(Point, f64)>,
    /// `sign(uv area)`: outward is `orient * (S_u x S_v)`.
    orient: f64,
    scale: f64,
}

/// What one face is, for membership.
enum Shape {
    /// The exact surface and the loop's uv polygon.
    Surface(Box<SurfaceShape>),
    /// A net-less non-quad face: its plane (Newell normal of the loop, which
    /// is outward) and its rings, the outer loop first, then the holes.
    Polygon {
        rings: Vec<Vec<Point>>,
        normal: Point,
        offset: f64,
    },
}

struct Region {
    shape: Shape,
    lo: Point,
    hi: Point,
}

/// A point projected onto one face.
struct Projection {
    gap: f64,
    in_trim: bool,
    /// The outward unit normal at the foot (None where it degenerates).
    normal: Option<Point>,
}

impl Region {
    fn build(leaf: &LeafSolid, index: usize, scale: f64) -> Option<Self> {
        let boundary = leaf.boundary();
        let face = boundary.faces().get(index)?;
        let points: Vec<Point> = face
            .loop_()
            .iter()
            .filter_map(|&v| boundary.vertices().get(v).copied())
            .collect();
        if points.len() < 3 || points.len() != face.loop_().len() {
            return None;
        }
        let reference = FaceRef::new(0, index as u32);
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut grow = |p: Point| {
            for ((lo_k, hi_k), &pk) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
                *lo_k = (*lo_k).min(pk);
                *hi_k = (*hi_k).max(pk);
            }
        };
        points.iter().for_each(|&p| grow(p));
        let corners = if face.net().is_some_and(|net| net.pole().is_some()) {
            // Both ends of the collapsed side bound the parameter region.
            face_trim(leaf, reference).map(|trim| trim.polygon)
        } else {
            authored_loop_uv(leaf, reference)
        };
        if let (Ok(surface), Some(corners)) = (face_surface(leaf, reference), corners) {
            let surface = surface.surface;
            let mut area = 0.0;
            for (&a, &b) in corners.iter().zip(corners.iter().cycle().skip(1)) {
                area += a[0] * b[1] - b[0] * a[1];
            }
            if !area.abs().gt(&0.0) {
                return None;
            }
            let orient = area.signum();
            let mut holes = face.hole_uvs().to_vec();
            let mut holes_ok = holes.len() == face.holes().len();
            if !holes_ok {
                // Reconstruct missing hole UVs by projecting each hole's 3D
                // vertices onto the exact surface (O(1) on planar quads) rather
                // than silently dropping holes and treating them as solid.
                use truck_geometry::prelude::{ParametricSurface, SearchNearestParameter};
                let mut projected = Vec::with_capacity(face.holes().len());
                let mut all_projected = true;
                let dom = surface.domain();
                let u_pad = 1.0e-6 * (dom.u[1] - dom.u[0]).abs().max(1.0e-12); // H-3: relative UV domain slack
                let v_pad = 1.0e-6 * (dom.v[1] - dom.v[0]).abs().max(1.0e-12); // H-3: relative UV domain slack
                for hole in face.holes() {
                    let mut ring = Vec::with_capacity(hole.len());
                    for &vi in hole {
                        let Some(&pt) = boundary.vertices().get(vi) else {
                            all_projected = false;
                            break;
                        };
                        let target = truck_base::cgmath64::Point3::new(pt[0], pt[1], pt[2]);
                        let hint = if surface.is_planar_fast() {
                            None
                        } else {
                            Some((0.5 * (dom.u[0] + dom.u[1]), 0.5 * (dom.v[0] + dom.v[1])))
                        };
                        let Some((u, v)) = surface.search_nearest_parameter(target, hint, 30)
                        else {
                            all_projected = false;
                            break;
                        };
                        let q = surface.subs(u, v);
                        let gap = norm(sub([q.x, q.y, q.z], pt));
                        if !(u >= dom.u[0] - u_pad
                            && u <= dom.u[1] + u_pad
                            && v >= dom.v[0] - v_pad
                            && v <= dom.v[1] + v_pad
                            && gap <= 1.0e-5 * scale)
                        {
                            all_projected = false;
                            break;
                        }
                        ring.push([u, v]);
                    }
                    if !all_projected {
                        break;
                    }
                    projected.push(ring);
                }
                if all_projected {
                    holes = projected;
                    holes_ok = true;
                    super::witness::event("membership", "hole_uv_projected"); // @witness(membership.hole_uv_projected)
                } else {
                    super::witness::event("membership", "hole_without_uv"); // @witness(membership.hole_without_uv)
                }
            }
            if holes_ok {
                let sbox = surface.bbox();
                grow(sbox[0]);
                grow(sbox[1]);
                // Reuse FastSurface's precomputed plane, oriented to match
                // `orient * (S_u x S_v)` at the patch centre.
                let dom = surface.domain();
                let u_mid = 0.5 * (dom.u[0] + dom.u[1]);
                let v_mid = 0.5 * (dom.v[0] + dom.v[1]);
                let plane = surface.plane().and_then(|(origin, pn, _)| {
                    let (_, su, sv) = surface.eval_ders1(u_mid, v_mid);
                    let raw = cross([su.x, su.y, su.z], [sv.x, sv.y, sv.z]);
                    let raw_unit = unit(raw)?;
                    let n = if dot(pn, raw_unit) * orient < 0.0 {
                        [-pn[0], -pn[1], -pn[2]]
                    } else {
                        pn
                    };
                    let offset = dot(n, origin);
                    Some((n, offset))
                });
                return Some(Region {
                    shape: Shape::Surface(Box::new(SurfaceShape {
                        surface,
                        chart: std::sync::OnceLock::new(),
                        trim: UvTrim::new(corners, holes),
                        plane,
                        orient,
                        scale,
                    })),
                    lo,
                    hi,
                });
            }
        }
        if face.net().is_some() {
            return None;
        }
        let mut n = [0.0f64; 3];
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            n[0] += (a[1] - b[1]) * (a[2] + b[2]);
            n[1] += (a[2] - b[2]) * (a[0] + b[0]);
            n[2] += (a[0] - b[0]) * (a[1] + b[1]);
        }
        let normal = unit(n)?;
        let offset = dot(normal, points[0]);
        if points
            .iter()
            .any(|&p| (dot(normal, p) - offset).abs() > 1.0e-9 * scale)
        {
            return None;
        }
        let mut rings = vec![points];
        for hole in face.holes() {
            let ring: Vec<Point> = hole
                .iter()
                .filter_map(|&v| boundary.vertices().get(v).copied())
                .collect();
            if ring.len() < 3 || ring.len() != hole.len() {
                return None;
            }
            rings.push(ring);
        }
        Some(Region {
            shape: Shape::Polygon {
                rings,
                normal,
                offset,
            },
            lo,
            hi,
        })
    }

    fn near(&self, p: Point, pad: f64) -> bool {
        p.iter()
            .zip(self.lo.iter().zip(self.hi.iter()))
            .all(|(&pk, (&lo_k, &hi_k))| pk >= lo_k - pad && pk <= hi_k + pad)
    }

    /// The outward plane when the face is planar.
    fn plane(&self) -> Option<(Point, f64)> {
        match &self.shape {
            Shape::Surface(surf) => surf.plane,
            Shape::Polygon { normal, offset, .. } => Some((*normal, *offset)),
        }
    }

    fn project(&self, p: Point) -> Option<Projection> {
        stats::bump(&stats::PROJECT, 1);
        match &self.shape {
            Shape::Surface(surf) => {
                let SurfaceShape {
                    surface,
                    chart,
                    trim,
                    orient,
                    scale,
                    ..
                } = surf.as_ref();
                let mut uv = nearest_uv_lazy(surface, chart, *scale, p);
                let (mut q, mut su, mut sv) = surface.eval_ders1(uv[0], uv[1]);
                let mut gap = norm(sub([q.x, q.y, q.z], p));
                let polish_lo = 1.0e-13 * (*scale); // H-3: relative Newton polish floor
                let polish_hi = 1.0e-3 * (*scale); // H-3: near-surface Newton polish ceiling
                if !surface.is_planar_fast() && gap > polish_lo && gap <= polish_hi {
                    let dom = surface.domain();
                    for _ in 0..4 {
                        let r = [p[0] - q.x, p[1] - q.y, p[2] - q.z];
                        let su_v = [su.x, su.y, su.z];
                        let sv_v = [sv.x, sv.y, sv.z];
                        let g00 = dot(su_v, su_v);
                        let g01 = dot(su_v, sv_v);
                        let g11 = dot(sv_v, sv_v);
                        let det = g00 * g11 - g01 * g01;
                        let det_floor = 1.0e-30 * g00 * g11; // H-3: dimensionless Jacobian ratio
                        if !(det.is_finite() && det > det_floor) {
                            break;
                        }
                        let rhs0 = dot(su_v, r);
                        let rhs1 = dot(sv_v, r);
                        let du = (g11 * rhs0 - g01 * rhs1) / det;
                        let dv = (g00 * rhs1 - g01 * rhs0) / det;
                        if !(du.is_finite() && dv.is_finite()) {
                            break;
                        }
                        let next_uv = [
                            (uv[0] + du).clamp(dom.u[0], dom.u[1]),
                            (uv[1] + dv).clamp(dom.v[0], dom.v[1]),
                        ];
                        let (nq, nsu, nsv) = surface.eval_ders1(next_uv[0], next_uv[1]);
                        let next_gap = norm(sub([nq.x, nq.y, nq.z], p));
                        if next_gap < gap {
                            uv = next_uv;
                            q = nq;
                            su = nsu;
                            sv = nsv;
                            gap = next_gap;
                            if gap <= polish_lo {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                }
                let normal =
                    unit(cross([su.x, su.y, su.z], [sv.x, sv.y, sv.z])).map(|n| scale3(n, *orient));
                let in_trim = trim.inside(uv) || trim.on_side(uv);
                Some(Projection {
                    gap,
                    in_trim,
                    normal,
                })
            }
            Shape::Polygon {
                rings,
                normal,
                offset,
            } => {
                let d = dot(*normal, p) - offset;
                let foot = [
                    p[0] - d * normal[0],
                    p[1] - d * normal[1],
                    p[2] - d * normal[2],
                ];
                let face_span = (self.hi[0] - self.lo[0])
                    .max(self.hi[1] - self.lo[1])
                    .max(self.hi[2] - self.lo[2]);
                let slack = super::incidence::ExactBand::from_span(face_span)
                    .with_arithmetic(super::incidence::ArithmeticBound::of_coords(&[foot]));
                Some(Projection {
                    gap: d.abs(),
                    in_trim: polygon_contains(rings, *normal, foot, slack),
                    normal: Some(*normal),
                })
            }
        }
    }

    /// Crossings of the ray `origin + t d` (t > 0) with the face inside its
    /// trim; `None` when a crossing lies on the trim boundary (the ray runs
    /// through an edge: it would count on both faces) or grazes the plane.
    fn ray_hits(&self, origin: Point, d: Point, scale: f64) -> Option<usize> {
        let pad = 1.0e-6 * scale;
        let Some((t0, t1)) = ray_box(origin, d, self.lo, self.hi, pad) else {
            return Some(0);
        };
        match &self.shape {
            Shape::Polygon {
                rings,
                normal,
                offset,
            } => {
                let along = dot(*normal, d);
                let off = dot(*normal, origin) - offset;
                if along.abs() <= 1.0e-12 {
                    return if off.abs() <= 1.0e-9 * scale {
                        None
                    } else {
                        Some(0)
                    };
                }
                let t = -off / along;
                if t <= 0.0 {
                    return Some(0);
                }
                let q = [
                    origin[0] + t * d[0],
                    origin[1] + t * d[1],
                    origin[2] + t * d[2],
                ];
                let slack = 1.0e-9 * scale;
                if polygon_edge_gap(rings, *normal, q) <= slack {
                    return None;
                }
                Some(usize::from(polygon_contains(rings, *normal, q, 0.0)))
            }
            // a planar surface: the one exact plane crossing, placed in the
            // trim by one inversion (the general search samples the ray)
            Shape::Surface(surf) => {
                if let Some((normal, offset)) = surf.plane {
                    let SurfaceShape {
                        surface,
                        chart,
                        trim,
                        scale: face_scale,
                        ..
                    } = surf.as_ref();
                    let along = dot(normal, d);
                    let off = dot(normal, origin) - offset;
                    const RAY_PLANE_PAR_TOL: f64 = 1.0e-12; // H-3: dimensionless ray-plane parallel guard
                    const RAY_PLANE_REL_TOL: f64 = 1.0e-9; // H-3: relative ray-plane coplanarity guard
                    if along.abs() <= RAY_PLANE_PAR_TOL {
                        return if off.abs() <= RAY_PLANE_REL_TOL * scale {
                            None
                        } else {
                            Some(0)
                        };
                    }
                    let t = -off / along;
                    if t <= 0.0 || t < t0 - pad || t > t1 + pad {
                        return Some(0);
                    }
                    let q = [
                        origin[0] + t * d[0],
                        origin[1] + t * d[1],
                        origin[2] + t * d[2],
                    ];
                    if !self.near(q, pad) {
                        return Some(0);
                    }
                    if surface.is_planar_fast() {
                        use truck_geometry::prelude::SearchNearestParameter;
                        if let Some((u, v)) = surface.search_nearest_parameter(
                            truck_base::cgmath64::Point3::new(q[0], q[1], q[2]),
                            None,
                            1,
                        ) {
                            let uv = [u, v];
                            if (trim.u_bounds[0] - trim.uv_slack..=trim.u_bounds[1] + trim.uv_slack)
                                .contains(&u)
                                && (trim.v_bounds[0] - trim.uv_slack
                                    ..=trim.v_bounds[1] + trim.uv_slack)
                                    .contains(&v)
                            {
                                if trim.on_side(uv) {
                                    return None;
                                }
                                return Some(usize::from(trim.inside(uv)));
                            }
                            return Some(0);
                        }
                    }
                    let [u, v] = nearest_uv_lazy(surface, chart, *face_scale, q);
                    let r = surface.subs(u, v);
                    const INV_LAND_REL_TOL: f64 = 1.0e-9; // H-3: relative inverse-landed check
                    if norm(sub([r.x, r.y, r.z], q)) > INV_LAND_REL_TOL * scale {
                        // the inverse did not land (outside the surface's own
                        // domain): the general search decides
                        let (samples, sag) = get_chart(surface, chart, *face_scale);
                        return surface_ray_hits(
                            surface,
                            samples,
                            sag,
                            trim,
                            RaySpan {
                                origin,
                                dir: d,
                                t0: t0.max(0.0),
                                t1,
                            },
                            scale,
                        );
                    }
                    let uv = [u, v];
                    if trim.on_side(uv) {
                        return None;
                    }
                    Some(usize::from(trim.inside(uv)))
                } else {
                    let SurfaceShape {
                        surface,
                        chart,
                        trim,
                        scale: face_scale,
                        ..
                    } = surf.as_ref();
                    let (samples, sag) = get_chart(surface, chart, *face_scale);
                    surface_ray_hits(
                        surface,
                        samples,
                        sag,
                        trim,
                        RaySpan {
                            origin,
                            dir: d,
                            t0: t0.max(0.0),
                            t1,
                        },
                        scale,
                    )
                }
            }
        }
    }
}

fn build_chart(
    surface: &super::fast_surface::SharedSurface,
    scale: f64,
) -> (Vec<([f64; 2], Point)>, f64) {
    const N: usize = 16;
    let dom = surface.domain();
    let u0 = dom.u[0];
    let du = dom.u[1] - dom.u[0];
    let v0 = dom.v[0];
    let dv = dom.v[1] - dom.v[0];
    let mut chart = Vec::with_capacity((N + 1) * (N + 1));
    for i in 0..=N {
        for j in 0..=N {
            let uv = [
                u0 + du * (i as f64 / N as f64),
                v0 + dv * (j as f64 / N as f64),
            ];
            let q = surface.subs(uv[0], uv[1]);
            chart.push((uv, [q.x, q.y, q.z]));
        }
    }
    let mut sag = 0.0f64;
    for i in 0..N {
        for j in 0..N {
            let corner =
                |a: usize, b: usize| chart.get(a * (N + 1) + b).map_or([0.0; 3], |entry| entry.1);
            let (p00, p01, p10, p11) = (
                corner(i, j),
                corner(i, j + 1),
                corner(i + 1, j),
                corner(i + 1, j + 1),
            );
            let mean = [
                (p00[0] + p01[0] + p10[0] + p11[0]) / 4.0,
                (p00[1] + p01[1] + p10[1] + p11[1]) / 4.0,
                (p00[2] + p01[2] + p10[2] + p11[2]) / 4.0,
            ];
            let c = surface.subs(
                u0 + du * ((i as f64 + 0.5) / N as f64),
                v0 + dv * ((j as f64 + 0.5) / N as f64),
            );
            sag = sag.max(norm(sub([c.x, c.y, c.z], mean)));
        }
    }
    let sag = 2.0 * sag + 1.0e-9 * scale;
    (chart, sag)
}

#[inline]
fn get_chart<'a>(
    surface: &super::fast_surface::SharedSurface,
    cell: &'a std::sync::OnceLock<(Vec<([f64; 2], Point)>, f64)>,
    scale: f64,
) -> (&'a [([f64; 2], Point)], f64) {
    let (samples, sag) = cell.get_or_init(|| build_chart(surface, scale));
    (samples.as_slice(), *sag)
}

/// The chart point nearest `p`: closed-form O(1) on affine planar faces, else
/// one Newton search from the lazily-built nearest chart sample.
fn nearest_uv_lazy(
    surface: &super::fast_surface::SharedSurface,
    chart_cell: &std::sync::OnceLock<(Vec<([f64; 2], Point)>, f64)>,
    scale: f64,
    p: Point,
) -> [f64; 2] {
    use truck_geometry::prelude::SearchNearestParameter;
    let target = truck_base::cgmath64::Point3::new(p[0], p[1], p[2]);
    let dom = surface.domain();
    let u_lo = dom.u[0];
    let u_hi = dom.u[1];
    let v_lo = dom.v[0];
    let v_hi = dom.v[1];
    let u_span = (u_hi - u_lo).abs().max(1.0e-12); // H-3: relative UV domain span
    let v_span = (v_hi - v_lo).abs().max(1.0e-12); // H-3: relative UV domain span
    let u_pad = 1.0e-9 * u_span; // H-3: relative UV domain slack
    let v_pad = 1.0e-9 * v_span; // H-3: relative UV domain slack
    let u_clamp_pad = 1.0e-3 * u_span; // H-3: boundary Newton overshoot clamp slack
    let v_clamp_pad = 1.0e-3 * v_span; // H-3: boundary Newton overshoot clamp slack
    let best_of = |cand: [f64; 2], fallback: [f64; 2]| {
        let sc = surface.subs(cand[0], cand[1]);
        let sf = surface.subs(fallback[0], fallback[1]);
        if norm(sub([sc.x, sc.y, sc.z], p)) <= norm(sub([sf.x, sf.y, sf.z], p)) {
            cand
        } else {
            fallback
        }
    };
    if surface.is_planar_fast() {
        if let Some((u, v)) = surface.search_nearest_parameter(target, None, 1) {
            if (u_lo - u_pad..=u_hi + u_pad).contains(&u)
                && (v_lo - v_pad..=v_hi + v_pad).contains(&v)
            {
                return [u, v];
            }
            return [u.clamp(u_lo, u_hi), v.clamp(v_lo, v_hi)];
        }
    }
    let (chart, _) = get_chart(surface, chart_cell, scale);
    let start = chart
        .iter()
        .min_by(|a, b| norm(sub(a.1, p)).total_cmp(&norm(sub(b.1, p))))
        .map_or([0.5 * (u_lo + u_hi), 0.5 * (v_lo + v_hi)], |sample| {
            sample.0
        });
    match surface.search_nearest_parameter(target, Some((start[0], start[1])), 30) {
        Some((u, v))
            if (u_lo - u_pad..=u_hi + u_pad).contains(&u)
                && (v_lo - v_pad..=v_hi + v_pad).contains(&v) =>
        {
            [u, v]
        }
        Some((u, v))
            if (u_lo - u_clamp_pad..=u_hi + u_clamp_pad).contains(&u)
                && (v_lo - v_clamp_pad..=v_hi + v_clamp_pad).contains(&v) =>
        {
            best_of([u.clamp(u_lo, u_hi), v.clamp(v_lo, v_hi)], start)
        }
        _ => start,
    }
}

fn ray_box(origin: Point, d: Point, lo: Point, hi: Point, pad: f64) -> Option<(f64, f64)> {
    const DIR_TINY: f64 = 1.0e-300; // H-3: ray-direction zero-division guard
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for ((&ok, &dk), (&lk, &hk)) in origin.iter().zip(d.iter()).zip(lo.iter().zip(hi.iter())) {
        let (a, b) = (lk - pad, hk + pad);
        if dk.abs() < DIR_TINY {
            if ok < a || ok > b {
                return None;
            }
            continue;
        }
        let (mut ta, mut tb) = ((a - ok) / dk, (b - ok) / dk);
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
    }
    (t0 <= t1).then_some((t0, t1))
}

/// The polygon in its plane, projected along the dominant normal axis.
fn flat(normal: Point) -> (usize, usize) {
    let axis = normal
        .iter()
        .enumerate()
        .max_by(|(_, x), (_, y)| x.abs().total_cmp(&y.abs()))
        .map_or(2, |(idx, _)| idx);
    match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    }
}

fn polygon_edge_gap(rings: &[Vec<Point>], normal: Point, q: Point) -> f64 {
    let (u, v) = flat(normal);
    let (Some(&qu), Some(&qv)) = (q.get(u), q.get(v)) else {
        return f64::INFINITY;
    };
    let target = [qu, qv];
    rings
        .iter()
        .flat_map(|points| {
            points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .filter_map(move |(a, b)| {
                    let (Some(&au), Some(&av), Some(&bu), Some(&bv)) =
                        (a.get(u), a.get(v), b.get(u), b.get(v))
                    else {
                        return None;
                    };
                    Some(point_segment_gap_uv(target, [au, av], [bu, bv]))
                })
        })
        .fold(f64::INFINITY, f64::min)
}

/// Crossing-number containment over the outer loop and its holes (even-odd
/// across every ring, so a point in a hole is outside); within `slack` of a
/// side of any ring counts as inside.
fn polygon_contains(rings: &[Vec<Point>], normal: Point, q: Point, slack: f64) -> bool {
    if slack > 0.0 && polygon_edge_gap(rings, normal, q) <= slack {
        return true;
    }
    let (u, v) = flat(normal);
    let (x, y) = (
        q.get(u).copied().unwrap_or(0.0),
        q.get(v).copied().unwrap_or(0.0),
    );
    let mut inside = false;
    for points in rings {
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            let (ay, by) = (
                a.get(v).copied().unwrap_or(0.0),
                b.get(v).copied().unwrap_or(0.0),
            );
            if (ay > y) != (by > y) {
                let au = a.get(u).copied().unwrap_or(0.0);
                let bu = b.get(u).copied().unwrap_or(0.0);
                let cross_x = au + (y - ay) / (by - ay) * (bu - au);
                if x < cross_x {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

struct RaySpan {
    origin: Point,
    dir: Point,
    t0: f64,
    t1: f64,
}

/// The exact-surface ray crossings inside the trim (the search of
/// `incidence::exact_face_ray_hits`, on a cached surface): the ray is
/// sampled over its span inside the face's box, each sample inverted onto
/// the surface and refined by Newton on S(u, v) = o + t d.
fn surface_ray_hits(
    surface: &super::fast_surface::SharedSurface,
    chart: &[([f64; 2], Point)],
    sag: f64,
    trim: &UvTrim,
    ray: RaySpan,
    scale: f64,
) -> Option<usize> {
    let RaySpan {
        origin,
        dir: d,
        t0,
        t1,
    } = ray;
    if !t1.ge(&t0) {
        return Some(0);
    }
    let ray = |t: f64| {
        [
            origin[0] + t * d[0],
            origin[1] + t * d[1],
            origin[2] + t * d[2],
        ]
    };
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    // Candidates: the chart cells whose corner box, padded by the chart's
    // sag, the ray passes (t >= 0). Each starts one Newton solve at the
    // cell centre and the ray parameter nearest it. (The 97 starts along the
    // ray, each with its own inversion, cost corner m007's R4 minutes.)
    const N: usize = 16;
    if chart.len() != (N + 1) * (N + 1) {
        return None;
    }
    let dom = surface.domain();
    let u_lo = dom.u[0];
    let du_span = dom.u[1] - dom.u[0];
    let v_lo = dom.v[0];
    let dv_span = dom.v[1] - dom.v[0];
    let dd = dot(d, d);
    let mut starts: Vec<([f64; 2], f64)> = Vec::new();
    for i in 0..N {
        for j in 0..N {
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for (a, b) in [(i, j), (i, j + 1), (i + 1, j), (i + 1, j + 1)] {
                if let Some(&(_, p)) = chart.get(a * (N + 1) + b) {
                    for ((lo_k, hi_k), &p_k) in lo.iter_mut().zip(hi.iter_mut()).zip(&p) {
                        *lo_k = lo_k.min(p_k);
                        *hi_k = hi_k.max(p_k);
                    }
                }
            }
            let Some((_, exit)) = ray_box(origin, d, lo, hi, sag) else {
                continue;
            };
            if exit < 0.0 {
                continue;
            }
            let uv = [
                u_lo + du_span * ((i as f64 + 0.5) / N as f64),
                v_lo + dv_span * ((j as f64 + 0.5) / N as f64),
            ];
            let c = surface.subs(uv[0], uv[1]);
            let t = (dot(sub([c.x, c.y, c.z], origin), d) / dd).max(0.0);
            starts.push((uv, t));
        }
    }
    super::witness::event_by("r4.membership", "ray_newton_starts", starts.len() as u64); // @witness(r4.membership.ray_newton_starts)
    stats::bump(&stats::RAY_FACES, 1);
    stats::bump(&stats::RAY_STARTS, starts.len() as u64);
    let _ = (t0, t1);
    let mut hits: Vec<Point> = Vec::new();
    for ([u0, v0], t_start) in starts {
        let (mut u, mut v, mut t) = (u0, v0, t_start);
        let mut converged = false;
        let mut singular_near = false;
        let mut best_res = f64::INFINITY;
        let mut best_in_trim = false;
        for _ in 0..40 {
            let (s, su, sv) = surface.eval_ders1(u, v);
            let r = ray(t);
            let res = [s.x - r[0], s.y - r[1], s.z - r[2]];
            let res_norm = norm(res);
            if res_norm < best_res {
                best_res = res_norm;
                best_in_trim = t > 0.0 && (trim.inside([u, v]) || trim.on_side([u, v]));
            }
            let newton_tol = (1.0e-10 * scale) // H-3: model-scaled ray-Newton convergence ratio
                .max(super::incidence::ArithmeticBound::of_coords(&[origin]).as_f64());
            if res_norm <= newton_tol {
                converged = true;
                break;
            }
            let m = [
                [su.x, sv.x, -d[0]],
                [su.y, sv.y, -d[1]],
                [su.z, sv.z, -d[2]],
            ];
            let dm = det(m);
            const DET_SCALE_GUARD: f64 = 1.0e-14; // H-3: dimensionless determinant guard
            if !dm
                .abs()
                .gt(&(DET_SCALE_GUARD * (1.0 + su.magnitude() * sv.magnitude())))
            {
                if t > 0.0
                    && res_norm <= sag.max(1.0e-6 * scale)
                    && (trim.inside([u, v]) || trim.on_side([u, v]))
                {
                    singular_near = true;
                }
                break;
            }
            let rhs = [-res[0], -res[1], -res[2]];
            let col = |c: usize| {
                let mut copy = m;
                for (row, &rhs_r) in copy.iter_mut().zip(rhs.iter()) {
                    if let Some(slot) = row.get_mut(c) {
                        *slot = rhs_r;
                    }
                }
                det(copy) / dm
            };
            let (du, dv, dt) = (col(0), col(1), col(2));
            u += du;
            v += dv;
            t += dt;
            if !(u.is_finite() && v.is_finite() && t.is_finite()) {
                break;
            }
        }
        if singular_near {
            // Grazing/singular ray near the trimmed surface: reject this ray
            // direction instead of silently counting 0 hits.
            super::witness::event("r4.membership", "ray_singular_rejected"); // @witness(r4.membership.ray_singular_rejected)
            return None;
        }
        if !converged {
            if best_in_trim && best_res <= 1.0e-6 * scale {
                // Unconverged near-hit inside the trim: inconclusive ray.
                super::witness::event("r4.membership", "ray_unconverged_rejected"); // @witness(r4.membership.ray_unconverged_rejected)
                return None;
            }
            continue;
        }
        if t <= 0.0 {
            continue;
        }
        let uv = [u, v];
        if trim.on_side(uv) {
            return None;
        }
        if !trim.inside(uv) {
            continue;
        }
        let q = ray(t);
        if !hits.iter().any(|h| norm(sub(*h, q)) <= 1.0e-7 * scale) {
            hits.push(q);
        }
    }
    Some(hits.len())
}

/// Every face of one leaf, built once per distinct leaf geometry.
struct LeafRegions {
    faces: Vec<Option<Region>>,
    /// Tight flat AABB array parallel to `faces` for cache-friendly pre-filtering
    /// in boundary and ray-parity scans (`(inf, -inf)` for unshaped faces).
    boxes: Vec<(Point, Point)>,
    all_shaped: bool,
    lo: Point,
    hi: Point,
    extent: f64,
    max_abs: f64,
    scale: f64,
}

impl LeafRegions {
    fn build(leaf: &LeafSolid) -> Self {
        let vertices = leaf.boundary().vertices();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in vertices {
            for ((lo_k, hi_k), &pk) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
                *lo_k = (*lo_k).min(pk);
                *hi_k = (*hi_k).max(pk);
            }
        }
        let max_abs = vertices
            .iter()
            .flat_map(|p| p.iter())
            .filter(|x| x.is_finite())
            .fold(0.0f64, |m, x| m.max(x.abs()));
        let vert_extent = if lo[0].is_finite() {
            hi.iter()
                .zip(lo.iter())
                .map(|(&h, &l)| h - l)
                .fold(0.0f64, f64::max)
        } else {
            0.0
        };
        let arith_scale = super::incidence::ArithmeticBound::of_magnitude(max_abs).as_f64() * 1.0e9; // H-3: dimensionless ULP scale
        let scale = vert_extent.max(arith_scale).max(1.0e-12); // H-3: model-scaled extent floored by arithmetic bound
        let faces: Vec<Option<Region>> = (0..leaf.boundary().faces().len())
            .map(|index| Region::build(leaf, index, scale))
            .collect();
        let mut boxes = Vec::with_capacity(faces.len());
        let mut all_shaped = true;
        for region in &faces {
            match region {
                Some(region) => {
                    boxes.push((region.lo, region.hi));
                    for ((lo_k, hi_k), (&rlk, &rhk)) in lo
                        .iter_mut()
                        .zip(hi.iter_mut())
                        .zip(region.lo.iter().zip(region.hi.iter()))
                    {
                        *lo_k = (*lo_k).min(rlk);
                        *hi_k = (*hi_k).max(rhk);
                    }
                }
                None => {
                    all_shaped = false;
                    boxes.push(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
                }
            }
        }
        let extent = if lo[0].is_finite() {
            hi.iter()
                .zip(lo.iter())
                .map(|(&h, &l)| h - l)
                .fold(0.0f64, f64::max)
        } else {
            0.0
        };
        LeafRegions {
            faces,
            boxes,
            all_shaped,
            lo,
            hi,
            extent,
            max_abs,
            scale,
        }
    }

    fn near(&self, p: Point, pad: f64) -> bool {
        p.iter()
            .zip(self.lo.iter().zip(self.hi.iter()))
            .all(|(&pk, (&lo_k, &hi_k))| pk >= lo_k - pad && pk <= hi_k + pad)
    }

    fn coincident_band(&self) -> f64 {
        super::incidence::ExactBand::from_span(self.extent).with_arithmetic(
            super::incidence::ArithmeticBound::of_magnitude(self.max_abs),
        )
    }
}

/// The cache key of a leaf: its content digest (`LeafSolid::witness`, the
/// identity R1 pins the produced object by) with its sizes and end vertices,
/// so a fixture that mints leaves under one constant witness still keys by
/// content. Never a pointer: an address is neither a semantic identity nor
/// unique over a process (a freed leaf's buffer is reused).
fn fingerprint(leaf: &LeafSolid) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let boundary = leaf.boundary();
    let (vertices, faces) = (boundary.vertices(), boundary.faces());
    leaf.witness().hash(&mut h);
    vertices.len().hash(&mut h);
    faces.len().hash(&mut h);
    let n = vertices.len();
    for idx in [0, n / 4, n / 2, (3 * n) / 4, n.saturating_sub(1)] {
        if let Some(p) = vertices.get(idx) {
            for x in p {
                x.to_bits().hash(&mut h);
            }
        }
    }
    for face in [faces.first(), faces.last()].into_iter().flatten() {
        face.loop_().len().hash(&mut h);
        face.holes().len().hash(&mut h);
    }
    h.finish()
}

/// The cache's memory guard, in faces (one face holds its 17x17 chart,
/// ~12 KB): ~100 MB. It is a budget on the whole member, never a leaf count:
/// a classify pass visits every other leaf in turn for each point, so a cap
/// below the member's leaf count clears the cache on every lookup and
/// rebuilds every leaf's regions per point (a fixed 64-leaf cap took corner
/// m007, ~100 leaves, from 19 s to 2700 s).
const CACHE_FACE_BUDGET: usize = 65536;

/// The regions of every leaf, keyed by the leaf's content fingerprint and
/// shared by every thread (member threads each rebuilt a thread-local copy).
type RegionCache = std::sync::Mutex<(HashMap<u64, std::sync::Arc<LeafRegions>>, usize)>;

fn region_cache() -> &'static RegionCache {
    static CACHE: std::sync::OnceLock<RegionCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| std::sync::Mutex::new((HashMap::new(), 0)))
}

fn regions(leaf: &LeafSolid) -> std::sync::Arc<LeafRegions> {
    let key = fingerprint(leaf);
    // This thread's copy first (no lock), under the same face budget.
    type Local = (HashMap<u64, std::sync::Arc<LeafRegions>>, usize);
    thread_local! {
        static LOCAL: std::cell::RefCell<Local> = std::cell::RefCell::new((HashMap::new(), 0));
    }
    let remember = |found: &std::sync::Arc<LeafRegions>| {
        LOCAL.with(|local| {
            let mut local = local.borrow_mut();
            let faces = found.faces.len().max(1);
            if local.1 + faces > CACHE_FACE_BUDGET && !local.0.is_empty() {
                local.0.clear();
                local.1 = 0;
            }
            local.0.insert(key, found.clone());
            local.1 += faces;
        });
    };
    if let Some(found) = LOCAL.with(|local| local.borrow().0.get(&key).cloned()) {
        return found;
    }
    if let Some(found) = region_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.0.get(&key).cloned())
    {
        remember(&found);
        return found;
    }
    let built = std::sync::Arc::new(LeafRegions::build(leaf));
    remember(&built);
    let faces = built.faces.len().max(1);
    if let Ok(mut cache) = region_cache().lock() {
        if cache.1 + faces > CACHE_FACE_BUDGET && !cache.0.is_empty() {
            super::witness::event("r4.membership", "region_cache_cleared"); // @witness(r4.membership.region_cache_cleared)
            cache.0.clear();
            cache.1 = 0;
        }
        cache.0.insert(key, built.clone());
        cache.1 += faces;
    }
    built
}

/// Whether `p` lies within the boundary band of `leaf`'s true surface,
/// inside some face's trim (the band [`point_in_leaf`] refuses in).
pub(crate) fn on_boundary(p: Point, leaf: &LeafSolid) -> bool {
    let regions = regions(leaf);
    let band =
        (BOUNDARY_BAND * regions.extent.max(1.0e-12)) // H-3: model-scaled boundary band
            .max(super::incidence::ArithmeticBound::of_magnitude(regions.max_abs).as_f64());
    on_surface(p, leaf, band)
}

/// Whether `p` lies within `band` of `leaf`'s true surface, inside some
/// face's trim.
pub(crate) fn on_surface(p: Point, leaf: &LeafSolid, band: f64) -> bool {
    let regions = regions(leaf);
    if !regions.near(p, band) {
        return false;
    }
    for (i, &(lo, hi)) in regions.boxes.iter().enumerate() {
        if p[0] < lo[0] - band
            || p[0] > hi[0] + band
            || p[1] < lo[1] - band
            || p[1] > hi[1] + band
            || p[2] < lo[2] - band
            || p[2] > hi[2] + band
        {
            continue;
        }
        let Some(Some(region)) = regions.faces.get(i) else {
            continue;
        };
        if region
            .project(p)
            .is_some_and(|projection| projection.gap <= band && projection.in_trim)
        {
            return true;
        }
    }
    false
}

/// A run-scoped spatial index over every face of every leaf (discovery,
/// kept apart from the predicate): a uniform grid of the faces' certified
/// boxes (control-point boxes; a positive-weight rational patch lies in its
/// control hull). A query visits only the faces whose box is within the band
/// of the point, then asks the same predicate as [`on_surface`]. Asking each
/// leaf in turn costs O(vertices x leaves) API calls and a box scan per
/// leaf: corner m007 (~100 leaves) spent minutes there.
pub(crate) struct SurfaceIndex {
    regions: Vec<std::sync::Arc<LeafRegions>>,
    cell: f64,
    cells: rustc_hash::FxHashMap<[i64; 3], Vec<(u32, u32)>>,
    /// Faces whose box spans too many cells: checked on every query.
    large: Vec<(u32, u32)>,
}

impl SurfaceIndex {
    /// Builds the index of `leaves` (leaf indices as given).
    pub(crate) fn new(leaves: &[LeafSolid]) -> Self {
        let regions: Vec<std::sync::Arc<LeafRegions>> = leaves.iter().map(regions).collect();
        let mut sizes: Vec<f64> = regions
            .iter()
            .flat_map(|r| r.faces.iter().flatten())
            .map(|f| {
                f.hi.iter()
                    .zip(&f.lo)
                    .map(|(&hi_k, &lo_k)| hi_k - lo_k)
                    .fold(0.0, f64::max)
            })
            .filter(|d| d.is_finite())
            .collect();
        sizes.sort_by(f64::total_cmp);
        let extent = regions
            .iter()
            .map(|r| r.extent)
            .fold(0.0_f64, f64::max)
            .max(1.0e-12); // H-3: model-scaled extent floor
        let median = sizes.get(sizes.len() / 2).copied().unwrap_or(extent);
        let cell = median.max(extent * 1.0e-4).max(1.0e-12); // H-3: relative spatial hash cell floor
        let mut cells: rustc_hash::FxHashMap<[i64; 3], Vec<(u32, u32)>> =
            rustc_hash::FxHashMap::default();
        let mut large = Vec::new();
        let key = |x: f64| (x / cell).floor() as i64;
        for (leaf, r) in regions.iter().enumerate() {
            for (face, f) in r.faces.iter().enumerate() {
                let entry = (leaf as u32, face as u32);
                let Some(f) = f else {
                    large.push(entry); // no exact shape: never culled
                    continue;
                };
                let (a, b) = (
                    [key(f.lo[0]), key(f.lo[1]), key(f.lo[2])],
                    [key(f.hi[0]), key(f.hi[1]), key(f.hi[2])],
                );
                let span = b
                    .iter()
                    .zip(&a)
                    .map(|(&bk, &ak)| (bk - ak + 1).max(1) as u64)
                    .product::<u64>();
                if span > 4096 {
                    large.push(entry);
                    continue;
                }
                for i in a[0]..=b[0] {
                    for j in a[1]..=b[1] {
                        for k in a[2]..=b[2] {
                            cells.entry([i, j, k]).or_default().push(entry);
                        }
                    }
                }
            }
        }
        SurfaceIndex {
            regions,
            cell,
            cells,
            large,
        }
    }

    /// Whether `p` lies within `band` of `target_leaf`'s true surface, inside
    /// some face's trim, using the spatial grid instead of scanning all faces.
    pub(crate) fn on_leaf(&self, target_leaf: usize, p: Point, band: f64) -> bool {
        let Some(leaf_regions) = self.regions.get(target_leaf) else {
            return false;
        };
        if !leaf_regions.near(p, band) {
            return false;
        }
        let target = target_leaf as u32;
        let test = |&(leaf, face): &(u32, u32)| -> bool {
            if leaf != target {
                return false;
            }
            let Some(Some(region)) = leaf_regions.faces.get(face as usize) else {
                return false;
            };
            region.near(p, band)
                && region
                    .project(p)
                    .is_some_and(|projection| projection.gap <= band && projection.in_trim)
        };
        if self.large.iter().any(test) {
            return true;
        }
        let key = |x: f64| (x / self.cell).floor() as i64;
        let (a, b) = (
            [key(p[0] - band), key(p[1] - band), key(p[2] - band)],
            [key(p[0] + band), key(p[1] + band), key(p[2] + band)],
        );
        if a == b {
            return self.cells.get(&a).is_some_and(|list| list.iter().any(test));
        }
        for i in a[0]..=b[0] {
            for j in a[1]..=b[1] {
                for k in a[2]..=b[2] {
                    if let Some(list) = self.cells.get(&[i, j, k]) {
                        if list.iter().any(test) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// The leaves other than `exclude` on whose true surface all three points
    /// `(a, b, mid)` lie within `band_of(leaf)`, inside a trim. Tests the face
    /// that matched `a` first for `b` and `mid`, falling back to `on_leaf`
    /// through the spatial grid only when the segment spans multiple faces.
    pub(crate) fn leaves_on_segment(
        &self,
        a: Point,
        b: Point,
        mid: Point,
        exclude: usize,
        max_band: f64,
        band_of: impl Fn(usize) -> f64,
    ) -> Vec<usize> {
        let key = |x: f64| (x / self.cell).floor() as i64;
        let (lo, hi) = (
            [
                key(a[0] - max_band),
                key(a[1] - max_band),
                key(a[2] - max_band),
            ],
            [
                key(a[0] + max_band),
                key(a[1] + max_band),
                key(a[2] + max_band),
            ],
        );
        let mut found: Vec<usize> = Vec::new();
        let mut rejected_mask: u128 = 0;
        let mut rejected_extra: Vec<usize> = Vec::new();
        let mut visit = |&(leaf, face): &(u32, u32)| {
            let leaf = leaf as usize;
            if leaf == exclude || found.contains(&leaf) {
                return;
            }
            if leaf < 128 {
                if (rejected_mask & (1u128 << leaf)) != 0 {
                    return;
                }
            } else if rejected_extra.contains(&leaf) {
                return;
            }
            let Some(leaf_regions) = self.regions.get(leaf) else {
                return;
            };
            let band = band_of(leaf);
            if !leaf_regions.near(b, band) || !leaf_regions.near(mid, band) {
                if leaf < 128 {
                    rejected_mask |= 1u128 << leaf;
                } else {
                    rejected_extra.push(leaf);
                }
                return;
            }
            let Some(Some(region)) = leaf_regions.faces.get(face as usize) else {
                return;
            };
            if !region.near(a, band) {
                return;
            }
            let on_a = region
                .project(a)
                .is_some_and(|projection| projection.gap <= band && projection.in_trim);
            if !on_a {
                return;
            }
            let on_face = |pt: Point| {
                region.near(pt, band)
                    && region
                        .project(pt)
                        .is_some_and(|projection| projection.gap <= band && projection.in_trim)
            };
            let ok_b = on_face(b) || self.on_leaf(leaf, b, band);
            if !ok_b {
                if leaf < 128 {
                    rejected_mask |= 1u128 << leaf;
                } else {
                    rejected_extra.push(leaf);
                }
                return;
            }
            let ok_mid = on_face(mid) || self.on_leaf(leaf, mid, band);
            if ok_mid {
                found.push(leaf);
            } else if leaf < 128 {
                rejected_mask |= 1u128 << leaf;
            } else {
                rejected_extra.push(leaf);
            }
        };
        self.large.iter().for_each(&mut visit);
        for i in lo[0]..=hi[0] {
            for j in lo[1]..=hi[1] {
                for k in lo[2]..=hi[2] {
                    if let Some(list) = self.cells.get(&[i, j, k]) {
                        list.iter().for_each(&mut visit);
                    }
                }
            }
        }
        found.sort_unstable();
        found
    }

    /// Every (leaf, face) whose cell list is within `band` of `p` (each once):
    /// the discovery step only; callers apply their own predicate.
    pub(crate) fn candidates(&self, p: Point, band: f64) -> Vec<(usize, u32)> {
        let key = |x: f64| (x / self.cell).floor() as i64;
        let (a, b) = (
            [key(p[0] - band), key(p[1] - band), key(p[2] - band)],
            [key(p[0] + band), key(p[1] + band), key(p[2] + band)],
        );
        let mut out: Vec<(usize, u32)> = self.large.iter().map(|&(l, f)| (l as usize, f)).collect();
        for i in a[0]..=b[0] {
            for j in a[1]..=b[1] {
                for k in a[2]..=b[2] {
                    if let Some(list) = self.cells.get(&[i, j, k]) {
                        out.extend(list.iter().map(|&(l, f)| (l as usize, f)));
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether `p` lies within `band` of some face of a leaf other than
    /// `exclude`, inside that face's trim: [`on_surface`] over all other
    /// leaves, with the same predicate per face.
    pub(crate) fn on_other_surface(&self, p: Point, exclude: usize, band: f64) -> bool {
        let key = |x: f64| (x / self.cell).floor() as i64;
        let (a, b) = (
            [key(p[0] - band), key(p[1] - band), key(p[2] - band)],
            [key(p[0] + band), key(p[1] + band), key(p[2] + band)],
        );
        let test = |&(leaf, face): &(u32, u32)| -> bool {
            if leaf as usize == exclude || !super::interact::leaves_interact(leaf as usize, exclude)
            {
                return false;
            }
            let Some(Some(region)) = self
                .regions
                .get(leaf as usize)
                .and_then(|r| r.faces.get(face as usize))
            else {
                return false;
            };
            region.near(p, band)
                && region
                    .project(p)
                    .is_some_and(|projection| projection.gap <= band && projection.in_trim)
        };
        if self.large.iter().any(test) {
            return true;
        }
        if a == b {
            return self.cells.get(&a).is_some_and(|list| list.iter().any(test));
        }
        let mut seen: Vec<(u32, u32)> = Vec::new();
        for i in a[0]..=b[0] {
            for j in a[1]..=b[1] {
                for k in a[2]..=b[2] {
                    let Some(list) = self.cells.get(&[i, j, k]) else {
                        continue;
                    };
                    for entry in list {
                        if seen.contains(entry) {
                            continue;
                        }
                        seen.push(*entry);
                        if test(entry) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// LOOK_MEMBERSHIP_STATS (diagnostic only): call counters, printed every
/// five seconds, so a run killed by a timeout still shows where membership
/// spends its time.
mod stats {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub(super) static IN_LEAF: AtomicU64 = AtomicU64::new(0);
    pub(super) static PROJECT: AtomicU64 = AtomicU64::new(0);
    pub(super) static RAY_FACES: AtomicU64 = AtomicU64::new(0);
    pub(super) static RAY_STARTS: AtomicU64 = AtomicU64::new(0);
    pub(super) static COINCIDENT: AtomicU64 = AtomicU64::new(0);
    static LAST: AtomicU64 = AtomicU64::new(0);
    static ON: std::sync::OnceLock<Option<std::time::Instant>> = std::sync::OnceLock::new();
    pub(super) fn bump(counter: &AtomicU64, by: u64) {
        let Some(start) = ON.get_or_init(|| {
            std::env::var_os("LOOK_MEMBERSHIP_STATS").map(|_| std::time::Instant::now())
        }) else {
            return;
        };
        counter.fetch_add(by, Relaxed);
        let now = start.elapsed().as_secs();
        let last = LAST.load(Relaxed);
        if now >= last + 5 && LAST.compare_exchange(last, now, Relaxed, Relaxed).is_ok() {
            eprintln!(
                "MEMBERSHIP t={now}s in_leaf={} project={} ray_faces={} ray_starts={} coincident={}",
                IN_LEAF.load(Relaxed),
                PROJECT.load(Relaxed),
                RAY_FACES.load(Relaxed),
                RAY_STARTS.load(Relaxed),
                COINCIDENT.load(Relaxed)
            );
        }
    }
}

/// M1's answer with its evidence (incidence authority plan, P3 grade).
/// Every decision here is FloatDecided at best: the crossings come from a
/// Newton solve on the exact surface, started from every chart cell the ray
/// passes, which is complete in practice but not proven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Membership {
    /// Inside: `agreeing` directions of the parity vote said so (2 or 3).
    Inside { agreeing: u8 },
    /// Outside: by the leaf box (`agreeing` = 0) or by the parity vote.
    Outside { agreeing: u8 },
    /// Within the boundary band of the leaf's true surface, inside a trim.
    Boundary,
    /// No decision: a face has no exact shape, or the directions split.
    Unresolved(Unresolved),
}

/// Why M1 could not decide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unresolved {
    /// A face of the leaf has no exact shape (no region).
    NoShape,
    /// No two directions decided and agreed.
    SplitVote,
}

impl Membership {
    /// The inside/outside bit, `None` on the boundary or unresolved.
    pub(crate) fn inside(self) -> Option<bool> {
        match self {
            Membership::Inside { .. } => Some(true),
            Membership::Outside { .. } => Some(false),
            Membership::Boundary | Membership::Unresolved(_) => None,
        }
    }
}

/// Conservative pre-filter slab test using precomputed reciprocals.
#[inline]
fn ray_box_fast(origin: Point, inv_d: Point, lo: Point, hi: Point, pad: f64) -> bool {
    let mut t0 = 0.0f64;
    let mut t1 = f64::INFINITY;
    for ((&ok, &id), (&lk, &hk)) in origin
        .iter()
        .zip(inv_d.iter())
        .zip(lo.iter().zip(hi.iter()))
    {
        let ta = (lk - pad - ok) * id;
        let tb = (hk + pad - ok) * id;
        t0 = t0.max(ta.min(tb));
        t1 = t1.min(ta.max(tb));
    }
    t0 <= t1
}

/// M1 with its evidence: whether `p` is inside `leaf`.
pub(crate) fn classify_point(p: Point, leaf: &LeafSolid) -> Membership {
    stats::bump(&stats::IN_LEAF, 1);
    let regions = regions(leaf);
    let band =
        (BOUNDARY_BAND * regions.extent.max(1.0e-12)) // H-3: model-scaled boundary band
            .max(super::incidence::ArithmeticBound::of_magnitude(regions.max_abs).as_f64());
    if !regions.near(p, band) {
        return Membership::Outside { agreeing: 0 };
    }
    if regions.all_shaped {
        for (i, &(lo, hi)) in regions.boxes.iter().enumerate() {
            if p[0] < lo[0] - band
                || p[0] > hi[0] + band
                || p[1] < lo[1] - band
                || p[1] > hi[1] + band
                || p[2] < lo[2] - band
                || p[2] > hi[2] + band
            {
                continue;
            }
            let Some(Some(region)) = regions.faces.get(i) else {
                continue;
            };
            if region
                .project(p)
                .is_some_and(|projection| projection.gap <= band && projection.in_trim)
            {
                super::witness::event("r4.membership", "authority_on_boundary"); // @witness(r4.membership)
                return Membership::Boundary;
            }
        }
    } else {
        for region in &regions.faces {
            let Some(region) = region.as_ref() else {
                super::witness::event("r4.membership", "unresolved_no_shape"); // @witness(r4.membership.unresolved_no_shape)
                return Membership::Unresolved(Unresolved::NoShape);
            };
            if !region.near(p, band) {
                continue;
            }
            if let Some(projection) = region.project(p) {
                if projection.gap <= band && projection.in_trim {
                    super::witness::event("r4.membership", "authority_on_boundary"); // @witness(r4.membership)
                    return Membership::Boundary;
                }
            }
        }
    }
    let pre_pad = 1.01e-6 * regions.scale + 1.0e-12;
    let parity = |d: Point| -> Option<bool> {
        let inv_d = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut hits = 0usize;
        for (i, &(lo, hi)) in regions.boxes.iter().enumerate() {
            if !ray_box_fast(p, inv_d, lo, hi, pre_pad) {
                continue;
            }
            if let Some(Some(region)) = regions.faces.get(i) {
                hits += region.ray_hits(p, d, regions.scale)?;
            }
        }
        Some(hits % 2 == 1)
    };
    // two directions that decide and agree; a third breaks a disagreement
    let mut votes: Vec<bool> = Vec::new();
    for d in DIRECTIONS {
        if let Some(inside) = parity(d) {
            votes.push(inside);
        }
        if let [v0, v1] = votes.as_slice() {
            if v0 == v1 {
                return if *v0 {
                    Membership::Inside { agreeing: 2 }
                } else {
                    Membership::Outside { agreeing: 2 }
                };
            }
        }
    }
    let decided = match votes.as_slice() {
        [a, b, c] if a == b || a == c => Some((*a, if b == c { 3 } else { 2 })),
        [_, b, c] if b == c => Some((*b, 2)),
        _ => None,
    };
    super::witness::event_if("r4.membership", "authority_split_vote", decided.is_none()); // @witness(r4.membership)
    match decided {
        Some((true, n)) => Membership::Inside { agreeing: n },
        Some((false, n)) => Membership::Outside { agreeing: n },
        None => Membership::Unresolved(Unresolved::SplitVote),
    }
}

/// M1 as a bit: whether `p` is inside `leaf`. `None` when `p` lies within
/// the boundary band of the leaf's true surface, when a face has no exact
/// shape, or when no two ray directions agree ([`classify_point`] says
/// which).
pub(crate) fn point_in_leaf(p: Point, leaf: &LeafSolid) -> Option<bool> {
    let answer = classify_point(p, leaf);
    // grade evidence: decisions the first two directions did not settle
    if let Membership::Inside { agreeing } | Membership::Outside { agreeing } = answer {
        super::witness::event_if("r4.membership", "decided_by_third_direction", agreeing == 3);
        // @witness(r4.membership.decided_by_third_direction)
    }
    if let Membership::Unresolved(why) = answer {
        super::witness::event_if(
            "r4.membership",
            "unresolved_split_vote",
            why == Unresolved::SplitVote,
        ); // @witness(r4.membership.unresolved_split_vote)
    }
    answer.inside()
}

/// Returns `true` when every boundary face of `leaf` has an affine planar
/// carrier (zero chord sag in exact surface vs polygon boundary).
pub(crate) fn leaf_is_all_planar(leaf: &LeafSolid) -> bool {
    let regions = regions(leaf);
    !regions.faces.is_empty()
        && regions
            .faces
            .iter()
            .all(|face| face.as_ref().is_some_and(|region| region.plane().is_some()))
}

/// M2: the other leaves the fragment sample `sample` (on face `face` of leaf
/// `owner`) lies flat on, with whether their outward normals point the same
/// way. Both faces must be planar (a curved coincident face is the recipe's
/// fact, P5); the trim is the face's TRUE trim (its uv polygon on the exact
/// surface), so a planar face with curved sides is judged by its sides, not
/// its corner polygon. `None` when the own face has no shape here.
pub(crate) fn coincident(
    sample: Point,
    owner: usize,
    face: u32,
    leaves: &[LeafSolid],
) -> Option<Vec<(usize, bool)>> {
    stats::bump(&stats::COINCIDENT, 1);
    let own = regions(leaves.get(owner)?);
    let region = own.faces.get(face as usize)?.as_ref()?;
    let Some((own_normal, _)) = region.plane() else {
        return Some(co_surface_coincident(sample, owner, face, region, leaves));
    };
    let mut found: Vec<(usize, bool)> = Vec::new();
    // Discovery through the leaf set's face index (cached per leaf set):
    // every fragment asks, so a scan of every leaf per call kept corner
    // m007's R4 for minutes. The predicate per candidate is unchanged.
    let index = surface_index(leaves);
    let max_band = index
        .regions
        .iter()
        .map(|r| r.coincident_band())
        .fold(own.coincident_band(), f64::max);
    for (other, face_index) in index.candidates(sample, max_band) {
        if other == owner
            || !super::interact::leaves_interact(owner, other)
            || found.iter().any(|(leaf, _)| *leaf == other)
        {
            continue;
        }
        let Some(theirs) = index.regions.get(other) else {
            continue;
        };
        let band = own.coincident_band().max(theirs.coincident_band());
        {
            let Some(Some(candidate)) = theirs.faces.get(face_index as usize) else {
                continue;
            };
            if !candidate.near(sample, band) {
                continue;
            }
            let Some((normal, _)) = candidate.plane() else {
                continue;
            };
            if norm(cross(normal, own_normal)) > COINCIDENT_SINE {
                continue;
            }
            let Some(projection) = candidate.project(sample) else {
                continue;
            };
            if projection.gap <= band && projection.in_trim {
                // one answer per leaf: its other faces are skipped above
                found.push((other, dot(normal, own_normal) > 0.0));
            }
        }
    }
    Some(found)
}

/// M2 on a curved face: the faces of other leaves the recipe certifies to
/// lie on the same carrier (P5, `carrier::groups`), that `sample` is on
/// (inside their trim, within the band), with whether the outward normals
/// agree. A curved face with no certified partner answers none, as before:
/// coincidence is never discovered by distance on curved faces.
fn co_surface_coincident(
    sample: Point,
    owner: usize,
    face: u32,
    region: &Region,
    leaves: &[LeafSolid],
) -> Vec<(usize, bool)> {
    let pairs = co_surface_pairs(leaves);
    let partners: Vec<(usize, u32)> = pairs
        .iter()
        .filter_map(|&(a, b)| {
            if a == (owner, face) {
                Some(b)
            } else if b == (owner, face) {
                Some(a)
            } else {
                None
            }
        })
        .collect();
    if partners.is_empty() {
        return Vec::new();
    }
    let Some(own) = region.project(sample) else {
        return Vec::new();
    };
    let Some(own_normal) = own.normal else {
        return Vec::new();
    };
    let Some(owner_leaf) = leaves.get(owner) else {
        return Vec::new();
    };
    let own_band = regions(owner_leaf).coincident_band();
    let mut found: Vec<(usize, bool)> = Vec::new();
    for (other, other_face) in partners {
        if !super::interact::leaves_interact(owner, other)
            || found.iter().any(|(leaf, _)| *leaf == other)
        {
            continue;
        }
        let Some(other_leaf) = leaves.get(other) else {
            continue;
        };
        let theirs = regions(other_leaf);
        let band = own_band.max(theirs.coincident_band());
        let Some(Some(candidate)) = theirs.faces.get(other_face as usize) else {
            continue;
        };
        if !candidate.near(sample, band + own.gap) {
            continue;
        }
        let Some(projection) = candidate.project(sample) else {
            continue;
        };
        // The sample need not lie on its own face (a fragment's sample on a
        // narrow curved face sits on a chord, off the surface): two coincident
        // surfaces are equally far from it, so the gaps are compared.
        if let (true, true, Some(normal)) = (
            (projection.gap - own.gap).abs() <= band,
            projection.in_trim,
            projection.normal,
        ) {
            super::witness::event("r4.membership", "co_surface_coincident"); // @witness(r4.membership.co_surface_coincident)
            found.push((other, dot(normal, own_normal) > 0.0));
        }
    }
    found
}

/// A content key of a whole leaf set (each leaf's key, in order).
pub(crate) fn leaf_set_key(leaves: &[LeafSolid]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    leaves.len().hash(&mut h);
    for leaf in leaves {
        fingerprint(leaf).hash(&mut h);
    }
    h.finish()
}

type IndexCache = std::sync::Mutex<HashMap<u64, std::sync::Arc<SurfaceIndex>>>;

fn index_cache() -> &'static IndexCache {
    static INDEX: std::sync::OnceLock<IndexCache> = std::sync::OnceLock::new();
    INDEX.get_or_init(|| std::sync::Mutex::new(HashMap::new()))
}

/// The face index of `leaves` (cached per leaf set, keyed by the leaves'
/// content keys in order).
pub(crate) fn surface_index(leaves: &[LeafSolid]) -> std::sync::Arc<SurfaceIndex> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    leaves.len().hash(&mut h);
    for leaf in leaves {
        fingerprint(leaf).hash(&mut h);
    }
    let key = h.finish();
    if let Some(found) = index_cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return found;
    }
    let built = std::sync::Arc::new(SurfaceIndex::new(leaves));
    if let Ok(mut c) = index_cache().lock() {
        if c.len() >= 4 {
            c.clear();
        }
        c.insert(key, built.clone());
    }
    built
}

/// The certified co-surface face pairs of `leaves`, computed once per leaf
/// set for the whole process and shared by every worker thread (carrier
/// detection over every face is too costly to repeat per thread).
type FaceKey = (usize, u32);
type CoSurfacePairSet = std::sync::Arc<BTreeSet<(FaceKey, FaceKey)>>;

pub(crate) fn co_surface_pairs(leaves: &[LeafSolid]) -> CoSurfacePairSet {
    super::witness::event("ran", "co_surface_pairs"); // @witness(ran.co_surface_pairs)
    type CoSurfacePairsCache = std::sync::Mutex<HashMap<u64, CoSurfacePairSet>>;
    static CACHE: std::sync::OnceLock<CoSurfacePairsCache> = std::sync::OnceLock::new();
    let key = leaf_set_key(leaves);
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return found;
    }
    let built: CoSurfacePairSet = std::sync::Arc::new(super::carrier::same_carrier_pairs(leaves));
    if let Ok(mut c) = cache.lock() {
        if c.len() >= 16 {
            c.clear();
        }
        c.insert(key, built.clone());
    }
    built
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::nclassify::trace1_tests::box_boundary;

    fn cube(lo: Point, hi: Point) -> LeafSolid {
        LeafSolid::from_boundary(0, box_boundary(lo, hi))
    }

    #[test]
    fn classify_point_names_its_evidence() {
        let leaf = cube([0.0; 3], [1.0; 3]);
        assert_eq!(
            classify_point([0.3, 0.4, 0.6], &leaf),
            Membership::Inside { agreeing: 2 }
        );
        assert_eq!(
            classify_point([5.0, 5.0, 5.0], &leaf),
            Membership::Outside { agreeing: 0 }
        );
        assert_eq!(classify_point([0.5, 0.5, 1.0], &leaf), Membership::Boundary);
    }

    /// A hexagonal plate 1 thick with a square through-hole: the cap faces
    /// are non-quad polygons with one hole each.
    fn holed_plate() -> Result<LeafSolid, String> {
        use crate::boolean::nary::{CarrierClass, LeafBoundary, LeafFaceInput};
        let outer = [
            [0.0, 0.0],
            [10.0, 0.0],
            [12.0, 5.0],
            [10.0, 10.0],
            [0.0, 10.0],
            [-2.0, 5.0],
        ];
        let hole = [[3.0, 3.0], [7.0, 3.0], [7.0, 7.0], [3.0, 7.0]];
        let mut vertices: Vec<[f64; 3]> = Vec::new();
        for z in [0.0, 1.0] {
            vertices.extend(outer.iter().map(|p| [p[0], p[1], z]));
        }
        for z in [0.0, 1.0] {
            vertices.extend(hole.iter().map(|p| [p[0], p[1], z]));
        }
        let face = |loop_: Vec<usize>, holes: Vec<Vec<usize>>| LeafFaceInput {
            carriers: vec![CarrierClass::Line; loop_.len()],
            hole_carriers: holes
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect(),
            loop_,
            holes,
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let mut faces = vec![
            face(vec![6, 7, 8, 9, 10, 11], vec![vec![16, 19, 18, 17]]),
            face(vec![0, 5, 4, 3, 2, 1], vec![vec![12, 13, 14, 15]]),
        ];
        for i in 0..6 {
            let j = (i + 1) % 6;
            faces.push(face(vec![i, j, 6 + j, 6 + i], Vec::new()));
        }
        for i in 0..4 {
            let j = (i + 1) % 4;
            faces.push(face(vec![12 + j, 12 + i, 16 + i, 16 + j], Vec::new()));
        }
        let boundary = LeafBoundary::from_face_inputs(vertices, faces)
            .ok_or_else(|| "the plate closes".to_string())?;
        Ok(LeafSolid::from_boundary(0, boundary))
    }

    #[test]
    fn a_point_in_a_face_hole_is_outside_the_leaf() -> Result<(), String> {
        let leaf = holed_plate()?;
        assert_eq!(point_in_leaf([1.0, 5.0, 0.5], &leaf), Some(true));
        assert_eq!(point_in_leaf([5.0, 5.0, 0.5], &leaf), Some(false));
        assert_eq!(point_in_leaf([5.0, 5.0, 3.0], &leaf), Some(false));
        Ok(())
    }

    #[test]
    fn a_cube_contains_its_centre_and_not_a_far_point() {
        let leaf = cube([0.0; 3], [1.0; 3]);
        assert_eq!(point_in_leaf([0.3, 0.4, 0.6], &leaf), Some(true));
        assert_eq!(point_in_leaf([2.0, 0.4, 0.6], &leaf), Some(false));
        assert_eq!(point_in_leaf([1.5, 1.5, 1.5], &leaf), Some(false));
        // on a face: the boundary band refuses
        assert_eq!(point_in_leaf([0.5, 0.5, 1.0], &leaf), None);
    }

    #[test]
    fn stacked_boxes_share_a_face_with_opposite_normals() -> Result<(), String> {
        let leaves = vec![
            cube([0.0; 3], [1.0; 3]),
            cube([0.0, 0.0, 1.0], [1.0, 1.0, 2.0]),
        ];
        let leaf0 = leaves.first().ok_or_else(|| "leaf 0".to_string())?;
        let top = (0..6)
            .find(|&f| {
                let regions = regions(leaf0);
                regions
                    .faces
                    .get(f)
                    .and_then(Option::as_ref)
                    .and_then(Region::plane)
                    .is_some_and(|(n, _)| n[2] > 0.5)
            })
            .ok_or_else(|| "top face of leaf 0".to_string())? as u32;
        let found = coincident([0.5, 0.5, 1.0], 0, top, &leaves)
            .ok_or_else(|| "coincident leaves".to_string())?;
        assert_eq!(found, [(1, false)]);
        // a sample outside the other leaf's face is not coincident
        let wide = vec![
            cube([0.0; 3], [2.0, 2.0, 1.0]),
            cube([0.0, 0.0, 1.0], [1.0, 1.0, 2.0]),
        ];
        let wide0 = wide.first().ok_or_else(|| "wide leaf 0".to_string())?;
        let top = (0..6)
            .find(|&f| {
                regions(wide0)
                    .faces
                    .get(f)
                    .and_then(Option::as_ref)
                    .and_then(Region::plane)
                    .is_some_and(|(n, _)| n[2] > 0.5)
            })
            .ok_or_else(|| "top face of wide 0".to_string())? as u32;
        assert_eq!(
            coincident([1.5, 1.5, 1.0], 0, top, &wide)
                .ok_or_else(|| "wide outside sample".to_string())?,
            vec![]
        );
        assert_eq!(
            coincident([0.5, 0.5, 1.0], 0, top, &wide)
                .ok_or_else(|| "wide inside sample".to_string())?,
            vec![(1, false)]
        );
        Ok(())
    }

    #[test]
    fn a_quad_plate_with_hole_without_hole_uvs_still_excludes_the_hole() -> Result<(), String> {
        use crate::boolean::nary::{CarrierClass, LeafBoundary, LeafFaceInput};
        // 4-vertex outer loop forces Shape::Surface (quad_surface) while
        // hole_uvs is empty (matching realized_to_leaf_solid / placed leaves).
        let outer = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let hole = [[3.0, 3.0], [7.0, 3.0], [7.0, 7.0], [3.0, 7.0]];
        let mut vertices: Vec<[f64; 3]> = Vec::new();
        for z in [0.0, 1.0] {
            vertices.extend(outer.iter().map(|p| [p[0], p[1], z]));
        }
        for z in [0.0, 1.0] {
            vertices.extend(hole.iter().map(|p| [p[0], p[1], z]));
        }
        let n = 4usize;
        let face = |lp: Vec<usize>, holes: Vec<Vec<usize>>| LeafFaceInput {
            carriers: vec![CarrierClass::Line; lp.len()],
            hole_carriers: holes
                .iter()
                .map(|h| vec![CarrierClass::Line; h.len()])
                .collect(),
            loop_: lp,
            holes,
            net: None,
            outer_uv: Vec::new(),
            hole_uvs: Vec::new(),
            carrier_id: None,
            span_uv_domain: None,
        };
        let mut faces = Vec::new();
        // Bottom cap (z = 0, outward -z): outer CW, hole CCW.
        faces.push(face((0..n).rev().collect(), vec![(2 * n..3 * n).collect()]));
        // Top cap (z = 1, outward +z): outer CCW, hole CW.
        faces.push(face(
            (n..2 * n).collect(),
            vec![(3 * n..4 * n).rev().collect()],
        ));
        for i in 0..n {
            let j = (i + 1) % n;
            faces.push(face(vec![i, j, n + j, n + i], Vec::new()));
            let hi = 2 * n + i;
            let hj = 2 * n + j;
            faces.push(face(vec![hj, hi, hi + n, hj + n], Vec::new()));
        }
        let boundary = LeafBoundary::from_face_inputs(vertices, faces)
            .ok_or_else(|| "closed quad plate".to_string())?;
        let leaf = LeafSolid::from_boundary(99, boundary);
        // Point inside the square through-hole must be Outside (not Inside).
        assert_eq!(point_in_leaf([5.0, 5.0, 0.5], &leaf), Some(false));
        // Point in the solid rim must be Inside.
        assert_eq!(point_in_leaf([1.0, 5.0, 0.5], &leaf), Some(true));
        Ok(())
    }

    #[test]
    fn micron_scale_boundary_band_scales_without_unit_clamp() {
        let s = 1.0e-3; // H-3: micron test cube size
        let leaf = LeafSolid::from_boundary(99, box_boundary([0.0, 0.0, 0.0], [s, s, s]));
        // Probe beyond BOUNDARY_BAND must classify Outside, not Boundary.
        let outside_probe = [0.5 * s, 0.5 * s, -1.0e-7 * s]; // H-3: relative probe
        let inside_band_probe = [0.5 * s, 0.5 * s, -1.0e-10 * s]; // H-3: relative probe
        assert!(!on_boundary(outside_probe, &leaf));
        assert!(matches!(
            classify_point(outside_probe, &leaf),
            Membership::Outside { .. }
        ));
        assert!(on_boundary(inside_band_probe, &leaf));
    }
}
