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
/// M2's distance band, relative to the extent, floored by
/// [`coincident_floor`].
const COINCIDENT_BAND: f64 = 1.0e-9;

/// The absolute floor of the coincidence band: the exact band of the
/// coordinates (1e-9 per unit of `scale` = 1 + the largest coordinate), the
/// band identity and splitting decide coincidence with. Classification must
/// call two faces one surface exactly when those stages do: a wider band
/// here reads faces they keep apart as coincident, and the cells do not
/// stitch.
pub(super) fn coincident_floor(scale: f64) -> f64 {
    1.0e-9 * scale
}
/// The largest sine between two normals still called parallel.
const COINCIDENT_SINE: f64 = 1.0e-6;
/// A uv within this of a trim side counts as on the trim (inclusive).
const UV_SLACK: f64 = 1.0e-9;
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
}

impl UvTrim {
    fn rings(&self) -> impl Iterator<Item = &Vec<[f64; 2]>> {
        std::iter::once(&self.outer).chain(self.holes.iter())
    }

    /// Within `slack` of a side of the outer loop or of any hole.
    fn on_side(&self, uv: [f64; 2], slack: f64) -> bool {
        self.rings().any(|ring| {
            (0..ring.len())
                .any(|k| point_segment_gap_uv(uv, ring[k], ring[(k + 1) % ring.len()]) <= slack)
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

/// One cell of an adaptively refined surface chart.
#[derive(Clone, Copy, Debug)]
struct ChartCell {
    uv_mid: [f64; 2],
    mid_pt: Point,
    lo: Point,
    hi: Point,
    sag: f64,
}

/// Cached surface chart: UV/3D point samples for `nearest_uv_lazy` plus
/// curvature-adaptive bounding cells for generic `surface_ray_hits`.
struct ChartData {
    samples: Vec<([f64; 2], Point)>,
    cells: Vec<ChartCell>,
    global_sag: f64,
}

/// What one face is, for membership.
enum Shape {
    /// The exact surface and the loop's uv polygon.
    Surface {
        surface: super::fast_surface::SharedSurface,
        /// Lazy sample chart with curvature-adaptive refinement, populated only
        /// on faces that need UV projection or generic ray intersection.
        chart: std::sync::OnceLock<ChartData>,
        /// Cached canonical analytic ray carrier (`Unsupported` for B-splines).
        carrier: std::sync::OnceLock<super::ray_cert::AnalyticRayCarrier>,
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
    },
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
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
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
            for k in 0..corners.len() {
                let (a, b) = (corners[k], corners[(k + 1) % corners.len()]);
                area += a[0] * b[1] - b[0] * a[1];
            }
            if !(area.abs() > 0.0) {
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
                let u_pad = 1.0e-6 * (dom.u[1] - dom.u[0]).abs().max(1.0);
                let v_pad = 1.0e-6 * (dom.v[1] - dom.v[0]).abs().max(1.0);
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
                    shape: Shape::Surface {
                        surface,
                        chart: std::sync::OnceLock::new(),
                        carrier: std::sync::OnceLock::new(),
                        trim: UvTrim {
                            outer: corners,
                            holes,
                        },
                        plane,
                        orient,
                        scale,
                    },
                    lo,
                    hi,
                });
            }
        }
        if face.net().is_some() {
            return None;
        }
        let mut n = [0.0f64; 3];
        for k in 0..points.len() {
            let (a, b) = (points[k], points[(k + 1) % points.len()]);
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
        (0..3).all(|k| p[k] >= self.lo[k] - pad && p[k] <= self.hi[k] + pad)
    }

    /// The outward plane when the face is planar.
    fn plane(&self) -> Option<(Point, f64)> {
        match &self.shape {
            Shape::Surface { plane, .. } => *plane,
            Shape::Polygon { normal, offset, .. } => Some((*normal, *offset)),
        }
    }

    fn project(&self, p: Point) -> Option<Projection> {
        stats::bump(&stats::PROJECT, 1);
        match &self.shape {
            Shape::Surface {
                surface,
                chart,
                trim,
                orient,
                scale,
                ..
            } => {
                let [u, v] = nearest_uv_lazy(surface, chart, *scale, p);
                let (q, su, sv) = surface.eval_ders1(u, v);
                let gap = norm(sub([q.x, q.y, q.z], p));
                let normal =
                    unit(cross([su.x, su.y, su.z], [sv.x, sv.y, sv.z])).map(|n| scale3(n, *orient));
                let uv = [u, v];
                let in_trim = trim.inside(uv) || trim.on_side(uv, UV_SLACK);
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
                let scale = 1.0 + foot.iter().fold(0.0f64, |m, x| m.max(x.abs()));
                Some(Projection {
                    gap: d.abs(),
                    in_trim: polygon_contains(rings, *normal, foot, 1.0e-9 * scale),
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
            Shape::Surface {
                surface,
                chart,
                carrier,
                trim,
                plane: Some((normal, offset)),
                scale: face_scale,
                ..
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
                        if (-UV_SLACK..=1.0 + UV_SLACK).contains(&u)
                            && (-UV_SLACK..=1.0 + UV_SLACK).contains(&v)
                        {
                            if trim.on_side(uv, UV_SLACK) {
                                return None;
                            }
                            return Some(usize::from(trim.inside(uv)));
                        }
                        return Some(0);
                    }
                }
                let [u, v] = nearest_uv_lazy(surface, chart, *face_scale, q);
                let r = surface.subs(u, v);
                if norm(sub([r.x, r.y, r.z], q)) > 1.0e-9 * scale {
                    // the inverse did not land (outside the surface's own
                    // domain): the general search decides
                    let ray_carrier = carrier.get_or_init(|| detect_ray_carrier(surface));
                    return surface_ray_hits_with_carrier(
                        surface,
                        ray_carrier,
                        chart,
                        *face_scale,
                        trim,
                        origin,
                        d,
                        t0.max(0.0),
                        t1,
                        scale,
                    );
                }
                let uv = [u, v];
                if trim.on_side(uv, UV_SLACK) {
                    return None;
                }
                Some(usize::from(trim.inside(uv)))
            }
            Shape::Surface {
                surface,
                chart,
                carrier,
                trim,
                scale: face_scale,
                ..
            } => {
                let ray_carrier = carrier.get_or_init(|| detect_ray_carrier(surface));
                surface_ray_hits_with_carrier(
                    surface,
                    ray_carrier,
                    chart,
                    *face_scale,
                    trim,
                    origin,
                    d,
                    t0.max(0.0),
                    t1,
                    scale,
                )
            }
        }
    }
}

fn eval_point_and_normal(
    surface: &super::fast_surface::SharedSurface,
    u: f64,
    v: f64,
) -> (Point, Option<Point>) {
    let (q, su, sv) = surface.eval_ders1(u, v);
    let n = unit(cross([su.x, su.y, su.z], [sv.x, sv.y, sv.z]));
    ([q.x, q.y, q.z], n)
}

#[allow(clippy::too_many_arguments)]
fn push_adaptive_chart_cell(
    surface: &super::fast_surface::SharedSurface,
    u_a: f64,
    u_b: f64,
    v_a: f64,
    v_b: f64,
    p00: Point,
    p01: Point,
    p10: Point,
    p11: Point,
    n00: Option<Point>,
    n01: Option<Point>,
    n10: Option<Point>,
    n11: Option<Point>,
    scale: f64,
    depth: usize,
    planar: bool,
    max_sag: &mut f64,
    samples: &mut Vec<([f64; 2], Point)>,
    cells: &mut Vec<ChartCell>,
) {
    const MAX_DEPTH: usize = 3;
    const MAX_CELLS: usize = 4096;
    let u_m = 0.5 * (u_a + u_b);
    let v_m = 0.5 * (v_a + v_b);
    let (mid_pt, n_m) = if planar {
        let c = surface.subs(u_m, v_m);
        ([c.x, c.y, c.z], None)
    } else {
        eval_point_and_normal(surface, u_m, v_m)
    };
    let mean = [
        0.25 * (p00[0] + p01[0] + p10[0] + p11[0]),
        0.25 * (p00[1] + p01[1] + p10[1] + p11[1]),
        0.25 * (p00[2] + p01[2] + p10[2] + p11[2]),
    ];
    let mut sub_sag = norm(sub(mid_pt, mean));
    let diag = norm(sub(p11, p00)).max(norm(sub(p10, p01)));
    let can_refine = !planar && depth < MAX_DEPTH && cells.len() < MAX_CELLS;
    let sag_thresh = 1.0e-3 * diag + 1.0e-7 * scale;
    let mut need_refine = false;
    if can_refine {
        if sub_sag > sag_thresh {
            need_refine = true;
        } else if let Some(nm) = n_m {
            let turned = [n00, n01, n10, n11]
                .into_iter()
                .flatten()
                .any(|nc| dot(nc, nm) < 0.96);
            if turned {
                need_refine = true;
            }
        }
    }
    // Probe two asymmetric quarter points to catch odd-symmetric S-folds
    // where corner and midpoint values happen to be colinear (and include
    // their deviation in leaf `sub_sag` even at `MAX_DEPTH`).
    if !planar && diag > 1.0e-6 * scale && (!can_refine || !need_refine) {
        for (su, sv) in [(0.25, 0.25), (0.75, 0.75)] {
            let uq = u_a + su * (u_b - u_a);
            let vq = v_a + sv * (v_b - v_a);
            let q = surface.subs(uq, vq);
            let interp = [
                (1.0 - su) * ((1.0 - sv) * p00[0] + sv * p01[0])
                    + su * ((1.0 - sv) * p10[0] + sv * p11[0]),
                (1.0 - su) * ((1.0 - sv) * p00[1] + sv * p01[1])
                    + su * ((1.0 - sv) * p10[1] + sv * p11[1]),
                (1.0 - su) * ((1.0 - sv) * p00[2] + sv * p01[2])
                    + su * ((1.0 - sv) * p10[2] + sv * p11[2]),
            ];
            let q_dev = norm(sub([q.x, q.y, q.z], interp));
            sub_sag = sub_sag.max(q_dev);
            if can_refine && q_dev > sag_thresh {
                need_refine = true;
                break;
            }
        }
    }
    *max_sag = (*max_sag).max(sub_sag);
    if need_refine {
        samples.push(([u_m, v_m], mid_pt));
        let (p0m, n0m) = eval_point_and_normal(surface, u_a, v_m);
        let (p1m, n1m) = eval_point_and_normal(surface, u_b, v_m);
        let (pm0, nm0) = eval_point_and_normal(surface, u_m, v_a);
        let (pm1, nm1) = eval_point_and_normal(surface, u_m, v_b);
        samples.push(([u_a, v_m], p0m));
        samples.push(([u_b, v_m], p1m));
        samples.push(([u_m, v_a], pm0));
        samples.push(([u_m, v_b], pm1));
        for ((ua, ub, va, vb), (c00, c01, c10, c11), (k00, k01, k10, k11)) in [
            (
                (u_a, u_m, v_a, v_m),
                (p00, p0m, pm0, mid_pt),
                (n00, n0m, nm0, n_m),
            ),
            (
                (u_a, u_m, v_m, v_b),
                (p0m, p01, mid_pt, pm1),
                (n0m, n01, n_m, nm1),
            ),
            (
                (u_m, u_b, v_a, v_m),
                (pm0, mid_pt, p10, p1m),
                (nm0, n_m, n10, n1m),
            ),
            (
                (u_m, u_b, v_m, v_b),
                (mid_pt, pm1, p1m, p11),
                (n_m, nm1, n1m, n11),
            ),
        ] {
            push_adaptive_chart_cell(
                surface,
                ua,
                ub,
                va,
                vb,
                c00,
                c01,
                c10,
                c11,
                k00,
                k01,
                k10,
                k11,
                scale,
                depth + 1,
                planar,
                max_sag,
                samples,
                cells,
            );
        }
        return;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in [p00, p01, p10, p11, mid_pt] {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    cells.push(ChartCell {
        uv_mid: [u_m, v_m],
        mid_pt,
        lo,
        hi,
        sag: 2.0 * sub_sag + 1.0e-9 * scale,
    });
}

fn build_chart(surface: &super::fast_surface::SharedSurface, scale: f64) -> ChartData {
    const N: usize = 16;
    let dom = surface.domain();
    let u0 = dom.u[0];
    let du = dom.u[1] - dom.u[0];
    let v0 = dom.v[0];
    let dv = dom.v[1] - dom.v[0];
    let planar = surface.is_planar_fast();
    let mut samples = Vec::with_capacity((N + 1) * (N + 1));
    let mut normals = if planar {
        Vec::new()
    } else {
        Vec::with_capacity((N + 1) * (N + 1))
    };
    for i in 0..=N {
        for j in 0..=N {
            let uv = [
                u0 + du * (i as f64 / N as f64),
                v0 + dv * (j as f64 / N as f64),
            ];
            if planar {
                let q = surface.subs(uv[0], uv[1]);
                samples.push((uv, [q.x, q.y, q.z]));
            } else {
                let (pt, n) = eval_point_and_normal(surface, uv[0], uv[1]);
                samples.push((uv, pt));
                normals.push(n);
            }
        }
    }
    let mut cells = Vec::with_capacity(N * N);
    let mut max_sag = 0.0_f64;
    for i in 0..N {
        let u_a = u0 + du * (i as f64 / N as f64);
        let u_b = u0 + du * ((i + 1) as f64 / N as f64);
        for j in 0..N {
            let v_a = v0 + dv * (j as f64 / N as f64);
            let v_b = v0 + dv * ((j + 1) as f64 / N as f64);
            let idx = |a: usize, b: usize| a * (N + 1) + b;
            let (p00, p01, p10, p11) = (
                samples[idx(i, j)].1,
                samples[idx(i, j + 1)].1,
                samples[idx(i + 1, j)].1,
                samples[idx(i + 1, j + 1)].1,
            );
            let (n00, n01, n10, n11) = if planar {
                (None, None, None, None)
            } else {
                (
                    normals[idx(i, j)],
                    normals[idx(i, j + 1)],
                    normals[idx(i + 1, j)],
                    normals[idx(i + 1, j + 1)],
                )
            };
            push_adaptive_chart_cell(
                surface,
                u_a,
                u_b,
                v_a,
                v_b,
                p00,
                p01,
                p10,
                p11,
                n00,
                n01,
                n10,
                n11,
                scale,
                0,
                planar,
                &mut max_sag,
                &mut samples,
                &mut cells,
            );
        }
    }
    ChartData {
        samples,
        cells,
        global_sag: 2.0 * max_sag + 1.0e-9 * scale,
    }
}

#[inline]
fn get_chart<'a>(
    surface: &super::fast_surface::SharedSurface,
    cell: &'a std::sync::OnceLock<ChartData>,
    scale: f64,
) -> &'a ChartData {
    cell.get_or_init(|| build_chart(surface, scale))
}

/// Nearest UV search from an already-built slice of chart `(uv, point)` samples.
fn nearest_uv_from_samples(
    surface: &super::fast_surface::SharedSurface,
    samples: &[([f64; 2], Point)],
    p: Point,
) -> [f64; 2] {
    use truck_geometry::prelude::SearchNearestParameter;
    let target = truck_base::cgmath64::Point3::new(p[0], p[1], p[2]);
    let dom = surface.domain();
    let u_lo = dom.u[0];
    let u_hi = dom.u[1];
    let v_lo = dom.v[0];
    let v_hi = dom.v[1];
    let u_pad = 1.0e-9 * (u_hi - u_lo).abs().max(1.0);
    let v_pad = 1.0e-9 * (v_hi - v_lo).abs().max(1.0);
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
    if samples.is_empty() {
        return surface
            .search_nearest_parameter(target, None, 30)
            .filter(|&(u, v)| {
                (u_lo - u_pad..=u_hi + u_pad).contains(&u)
                    && (v_lo - v_pad..=v_hi + v_pad).contains(&v)
            })
            .map_or([0.5 * (u_lo + u_hi), 0.5 * (v_lo + v_hi)], |(u, v)| [u, v]);
    }
    let start = samples
        .iter()
        .min_by(|a, b| norm(sub(a.1, p)).total_cmp(&norm(sub(b.1, p))))
        .map_or([0.5 * (u_lo + u_hi), 0.5 * (v_lo + v_hi)], |sample| {
            sample.0
        });
    surface
        .search_nearest_parameter(target, Some((start[0], start[1])), 30)
        .filter(|&(u, v)| {
            (u_lo - u_pad..=u_hi + u_pad).contains(&u) && (v_lo - v_pad..=v_hi + v_pad).contains(&v)
        })
        .map_or(start, |(u, v)| [u, v])
}

/// The chart point nearest `p`: closed-form O(1) on affine planar faces, else
/// one Newton search from the lazily-built nearest chart sample.
fn nearest_uv_lazy(
    surface: &super::fast_surface::SharedSurface,
    chart_cell: &std::sync::OnceLock<ChartData>,
    scale: f64,
    p: Point,
) -> [f64; 2] {
    if surface.is_planar_fast() {
        return nearest_uv_from_samples(surface, &[], p);
    }
    let chart = get_chart(surface, chart_cell, scale);
    nearest_uv_from_samples(surface, &chart.samples, p)
}

fn ray_box(origin: Point, d: Point, lo: Point, hi: Point, pad: f64) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        let (a, b) = (lo[k] - pad, hi[k] + pad);
        if d[k].abs() < 1.0e-300 {
            if origin[k] < a || origin[k] > b {
                return None;
            }
            continue;
        }
        let (mut ta, mut tb) = ((a - origin[k]) / d[k], (b - origin[k]) / d[k]);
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
    let axis = (0..3)
        .max_by(|&x, &y| normal[x].abs().total_cmp(&normal[y].abs()))
        .unwrap_or(2);
    match axis {
        0 => (1, 2),
        1 => (2, 0),
        _ => (0, 1),
    }
}

fn polygon_edge_gap(rings: &[Vec<Point>], normal: Point, q: Point) -> f64 {
    let (u, v) = flat(normal);
    let target = [q[u], q[v]];
    rings
        .iter()
        .flat_map(|points| {
            (0..points.len()).map(move |k| {
                let (a, b) = (points[k], points[(k + 1) % points.len()]);
                point_segment_gap_uv(target, [a[u], a[v]], [b[u], b[v]])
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
    let (x, y) = (q[u], q[v]);
    let mut inside = false;
    for points in rings {
        for k in 0..points.len() {
            let (a, b) = (points[k], points[(k + 1) % points.len()]);
            let (ay, by) = (a[v], b[v]);
            if (ay > y) != (by > y) {
                let cross_x = a[u] + (y - ay) / (by - ay) * (b[u] - a[u]);
                if x < cross_x {
                    inside = !inside;
                }
            }
        }
    }
    inside
}

fn circumcircle_3d_mem(a: Point, b: Point, c: Point) -> Option<(Point, Point, f64)> {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let n = cross(ab, ac);
    let n2 = dot(n, n);
    let ab2 = dot(ab, ab);
    let ac2 = dot(ac, ac);
    if !(n2 > 1.0e-24 * ab2 * ac2 && n2.is_finite()) {
        return None;
    }
    let axis = unit(n)?;
    let num = cross(n, sub(scale3(ab, ac2), scale3(ac, ab2)));
    let center = [
        a[0] + num[0] / (2.0 * n2),
        a[1] + num[1] / (2.0 * n2),
        a[2] + num[2] / (2.0 * n2),
    ];
    let radius = norm(sub(a, center));
    (radius.is_finite() && radius > 0.0).then_some((center, axis, radius))
}

fn closest_points_on_lines_mem(
    p0: Point,
    n0: Point,
    p1: Point,
    n1: Point,
) -> Option<(Point, Point)> {
    let w = sub(p0, p1);
    let a = dot(n0, n0);
    let b = dot(n0, n1);
    let c = dot(n1, n1);
    let d = dot(n0, w);
    let e = dot(n1, w);
    let denom = a * c - b * b;
    if !(denom.abs() > 1.0e-8 && denom.is_finite()) {
        return None;
    }
    let s = (b * e - c * d) / denom;
    let t = (a * e - b * d) / denom;
    Some((
        [p0[0] + s * n0[0], p0[1] + s * n0[1], p0[2] + s * n0[2]],
        [p1[0] + t * n1[0], p1[1] + t * n1[1], p1[2] + t * n1[2]],
    ))
}

fn is_single_span_knots(knots: &[f64], deg: usize) -> bool {
    if knots.len() != 2 * (deg + 1) {
        return false;
    }
    let lo = knots[0];
    let hi = knots[knots.len() - 1];
    lo.is_finite()
        && hi.is_finite()
        && hi > lo
        && knots[..=deg].iter().all(|&k| k == lo)
        && knots[deg + 1..].iter().all(|&k| k == hi)
}

fn detect_cylinder_or_cone(
    surface: &super::fast_surface::SharedSurface,
) -> Option<super::ray_cert::AnalyticRayCarrier> {
    use truck_base::cgmath64::{Point3, Vector3};
    use truck_geometry::prelude::ParametricSurface;

    let nurbs = surface.nurbs();
    let (du, dv) = nurbs.degrees();
    let (ku, kv) = nurbs.knot_vecs();
    if !is_single_span_knots(ku.as_slice(), du) || !is_single_span_knots(kv.as_slice(), dv) {
        return None;
    }
    let swap = match (du, dv) {
        (2, 1) => false,
        (1, 2) => true,
        _ => return None,
    };
    let dom = surface.domain();
    let (t_range, s_range) = if swap { (dom.v, dom.u) } else { (dom.u, dom.v) };
    let eval_ts = |t_norm: f64, s_norm: f64| -> Point {
        let t = t_range[0] + t_norm * (t_range[1] - t_range[0]);
        let s = s_range[0] + s_norm * (s_range[1] - s_range[0]);
        let p = if swap {
            surface.subs(s, t)
        } else {
            surface.subs(t, s)
        };
        [p.x, p.y, p.z]
    };
    let [b_lo, b_hi] = surface.bbox();
    let scale = (0..3)
        .map(|k| {
            b_lo[k]
                .abs()
                .max(b_hi[k].abs())
                .max((b_hi[k] - b_lo[k]).abs())
        })
        .fold(1.0_f64, f64::max);
    let tol = 1.0e-9 * scale;

    // Check if either s = 0 or s = 1 collapses to an apex.
    let p0 = [eval_ts(0.0, 0.0), eval_ts(0.5, 0.0), eval_ts(1.0, 0.0)];
    let p1 = [eval_ts(0.0, 1.0), eval_ts(0.5, 1.0), eval_ts(1.0, 1.0)];
    let collapsed = |pts: &[Point; 3]| -> Option<Point> {
        let d01 = norm(sub(pts[1], pts[0]));
        let d02 = norm(sub(pts[2], pts[0]));
        (d01 <= tol && d02 <= tol).then_some(pts[0])
    };

    if let Some(apex) = collapsed(&p0).or_else(|| collapsed(&p1)) {
        let ring = if collapsed(&p0).is_some() { &p1 } else { &p0 };
        let (c, axis, r) = circumcircle_3d_mem(ring[0], ring[1], ring[2])?;
        if !(r > 1.0e-9 * scale) {
            return None;
        }
        let dc = sub(c, apex);
        let h = dot(dc, axis);
        let radial_off = norm(sub(dc, scale3(axis, h)));
        if radial_off > tol || h.abs() <= 1.0e-9 * scale {
            return None;
        }
        let slope = r / h.abs();
        if !(slope.is_finite() && slope > 0.0) {
            return None;
        }
        for s_norm in [0.0, 0.5, 1.0] {
            for t_norm in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let q = eval_ts(t_norm, s_norm);
                let rel = sub(q, apex);
                let qh = dot(rel, axis).abs();
                let qr = norm(sub(rel, scale3(axis, dot(rel, axis))));
                if (qr - qh * slope).abs() > tol {
                    return None;
                }
            }
        }
        return Some(super::ray_cert::AnalyticRayCarrier::Cone {
            apex: Point3::new(apex[0], apex[1], apex[2]),
            axis: Vector3::new(axis[0], axis[1], axis[2]),
            slope,
        });
    }

    let (c0, a0, r0) = circumcircle_3d_mem(p0[0], p0[1], p0[2])?;
    let (c1, a1, r1) = circumcircle_3d_mem(p1[0], p1[1], p1[2])?;
    if dot(a0, a1).abs() < 1.0 - 1.0e-10 || r0 <= 1.0e-9 * scale || r1 <= 1.0e-9 * scale {
        return None;
    }
    let dc = sub(c1, c0);
    let dh = dot(dc, a0);
    if norm(sub(dc, scale3(a0, dh))) > tol || dh.abs() <= 1.0e-9 * scale {
        return None;
    }
    if (r0 - r1).abs() <= tol {
        let radius = 0.5 * (r0 + r1);
        for s_norm in [0.0, 0.5, 1.0] {
            for t_norm in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let q = eval_ts(t_norm, s_norm);
                let rel = sub(q, c0);
                let qr = norm(sub(rel, scale3(a0, dot(rel, a0))));
                if (qr - radius).abs() > tol {
                    return None;
                }
            }
        }
        return Some(super::ray_cert::AnalyticRayCarrier::Cylinder {
            origin: Point3::new(c0[0], c0[1], c0[2]),
            axis: Vector3::new(a0[0], a0[1], a0[2]),
            radius,
        });
    }
    let t_apex = -r0 / (r1 - r0);
    let apex = [
        c0[0] + dc[0] * t_apex,
        c0[1] + dc[1] * t_apex,
        c0[2] + dc[2] * t_apex,
    ];
    let slope = (r1 - r0).abs() / dh.abs();
    if !(slope.is_finite() && slope > 0.0) {
        return None;
    }
    for s_norm in [0.0, 0.5, 1.0] {
        for t_norm in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let q = eval_ts(t_norm, s_norm);
            let rel = sub(q, apex);
            let qh = dot(rel, a0).abs();
            let qr = norm(sub(rel, scale3(a0, dot(rel, a0))));
            if (qr - qh * slope).abs() > tol {
                return None;
            }
        }
    }
    Some(super::ray_cert::AnalyticRayCarrier::Cone {
        apex: Point3::new(apex[0], apex[1], apex[2]),
        axis: Vector3::new(a0[0], a0[1], a0[2]),
        slope,
    })
}

fn detect_sphere(
    surface: &super::fast_surface::SharedSurface,
) -> Option<super::ray_cert::AnalyticRayCarrier> {
    use truck_base::cgmath64::Point3;
    use truck_geometry::prelude::ParametricSurface;

    let nurbs = surface.nurbs();
    let (du, dv) = nurbs.degrees();
    if !((du == 2 && dv == 2) || (du == 4 && dv == 4)) {
        return None;
    }
    let (ku, kv) = nurbs.knot_vecs();
    if !is_single_span_knots(ku.as_slice(), du) || !is_single_span_knots(kv.as_slice(), dv) {
        return None;
    }
    // Unit-weight polynomial patches cannot represent an exact sphere.
    if nurbs
        .control_points()
        .iter()
        .flatten()
        .all(|h| (h.w - 1.0).abs() <= 1.0e-12)
    {
        return None;
    }
    let dom = surface.domain();
    let uv0 = dom.eval_normalized(0.25, 0.25);
    let uv1 = dom.eval_normalized(0.75, 0.75);
    let (p0, n0) = eval_point_and_normal(surface, uv0[0], uv0[1]);
    let (p1, n1) = eval_point_and_normal(surface, uv1[0], uv1[1]);
    let (n0, n1) = (n0?, n1?);
    let (c0, c1) = closest_points_on_lines_mem(p0, n0, p1, n1)?;
    let [b_lo, b_hi] = surface.bbox();
    let scale = (0..3)
        .map(|k| {
            b_lo[k]
                .abs()
                .max(b_hi[k].abs())
                .max((b_hi[k] - b_lo[k]).abs())
        })
        .fold(1.0_f64, f64::max);
    let tol = 1.0e-9 * scale;
    if norm(sub(c0, c1)) > tol * 10.0 {
        return None;
    }
    let center = [
        0.5 * (c0[0] + c1[0]),
        0.5 * (c0[1] + c1[1]),
        0.5 * (c0[2] + c1[2]),
    ];
    let radius = norm(sub(p0, center));
    if !(radius > 1.0e-9 * scale && radius.is_finite()) {
        return None;
    }
    // Verify over the (2*du + 1) x (2*dv + 1) uniqueness grid for the degree
    // (2*du, 2*dv) spherical polynomial |N(u, v) - W(u, v)*C|^2 - R^2 W(u, v)^2 = 0.
    let nu = 2 * du;
    let nv = 2 * dv;
    for iu in 0..=nu {
        let su = iu as f64 / nu as f64;
        for iv in 0..=nv {
            let sv = iv as f64 / nv as f64;
            let uv = dom.eval_normalized(su, sv);
            let q = surface.subs(uv[0], uv[1]);
            if (norm(sub([q.x, q.y, q.z], center)) - radius).abs() > tol {
                return None;
            }
        }
    }
    Some(super::ray_cert::AnalyticRayCarrier::Sphere {
        center: Point3::new(center[0], center[1], center[2]),
        radius,
    })
}

/// Identifies whether `surface` is one of the four canonical analytic carriers
/// (`Plane`, `Cylinder`, `Cone`, `Sphere`) for `ray_cert`, returning
/// `AnalyticRayCarrier::Unsupported` for B-splines and all other surfaces.
fn detect_ray_carrier(
    surface: &super::fast_surface::SharedSurface,
) -> super::ray_cert::AnalyticRayCarrier {
    use truck_base::cgmath64::{Point3, Vector3};
    if let Some((origin, normal, _)) = surface.plane() {
        return super::ray_cert::AnalyticRayCarrier::Plane {
            origin: Point3::new(origin[0], origin[1], origin[2]),
            normal: Vector3::new(normal[0], normal[1], normal[2]),
        };
    }
    if let Some(cyl_or_cone) = detect_cylinder_or_cone(surface) {
        return cyl_or_cone;
    }
    if let Some(sphere) = detect_sphere(surface) {
        return sphere;
    }
    super::ray_cert::AnalyticRayCarrier::Unsupported
}

/// The exact-surface ray crossings inside the trim (`ray_cert` for canonical
/// `Plane`/`Cylinder`/`Cone`/`Sphere`, falling back cleanly on
/// `CrossingVerdict::UnsupportedCarrier` to the generic curvature-adaptive chart
/// Newton solver for B-splines).
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn surface_ray_hits(
    surface: &super::fast_surface::SharedSurface,
    chart: &ChartData,
    trim: &UvTrim,
    origin: Point,
    d: Point,
    t0: f64,
    t1: f64,
    scale: f64,
) -> Option<usize> {
    let carrier = detect_ray_carrier(surface);
    surface_ray_hits_with_samples(
        surface,
        &carrier,
        Some(chart),
        None,
        0.0,
        trim,
        origin,
        d,
        t0,
        t1,
        scale,
    )
}

#[allow(clippy::too_many_arguments)]
fn surface_ray_hits_with_carrier(
    surface: &super::fast_surface::SharedSurface,
    carrier: &super::ray_cert::AnalyticRayCarrier,
    chart_cell: &std::sync::OnceLock<ChartData>,
    face_scale: f64,
    trim: &UvTrim,
    origin: Point,
    d: Point,
    t0: f64,
    t1: f64,
    scale: f64,
) -> Option<usize> {
    surface_ray_hits_with_samples(
        surface,
        carrier,
        None,
        Some(chart_cell),
        face_scale,
        trim,
        origin,
        d,
        t0,
        t1,
        scale,
    )
}

#[allow(clippy::too_many_arguments)]
fn surface_ray_hits_with_samples(
    surface: &super::fast_surface::SharedSurface,
    carrier: &super::ray_cert::AnalyticRayCarrier,
    pre_chart: Option<&ChartData>,
    chart_cell: Option<&std::sync::OnceLock<ChartData>>,
    face_scale: f64,
    trim: &UvTrim,
    origin: Point,
    d: Point,
    t0: f64,
    t1: f64,
    scale: f64,
) -> Option<usize> {
    use super::ray_cert::{analytic_ray_crossings_verdict, CrossingVerdict};
    use truck_base::cgmath64::{Point3, Vector3};

    if !(t1 >= t0) {
        return Some(0);
    }
    let get_or_ref_chart = || -> Option<&ChartData> {
        if let Some(c) = pre_chart {
            Some(c)
        } else {
            chart_cell.map(|cell| get_chart(surface, cell, face_scale))
        }
    };

    match analytic_ray_crossings_verdict(
        carrier,
        Point3::new(origin[0], origin[1], origin[2]),
        Vector3::new(d[0], d[1], d[2]),
    ) {
        CrossingVerdict::NoCrossing => return Some(0),
        CrossingVerdict::DegeneratePair => return None,
        CrossingVerdict::Crossings(crossings) => {
            super::witness::event("r4.membership", "ray_cert_analytic_used"); // @witness(r4.membership.ray_cert_analytic_used)
            let cached_samples = pre_chart
                .or_else(|| chart_cell.and_then(|cell| cell.get()))
                .map_or(&[][..], |c| c.samples.as_slice());
            let mut hits: Vec<Point> = Vec::new();
            for crossing in crossings {
                if crossing.t.sup() <= 0.0 {
                    continue;
                }
                let q = [
                    crossing.q[0].mid(),
                    crossing.q[1].mid(),
                    crossing.q[2].mid(),
                ];
                let uv = nearest_uv_from_samples(surface, cached_samples, q);
                let s = surface.subs(uv[0], uv[1]);
                if norm(sub([s.x, s.y, s.z], q)) > 1.0e-6 * scale {
                    // Crossing lies on another face/patch of the infinite carrier.
                    continue;
                }
                if crossing.t.contains(0.0) {
                    return None;
                }
                if trim.on_side(uv, UV_SLACK) {
                    return None;
                }
                if !trim.inside(uv) {
                    continue;
                }
                if !hits.iter().any(|h| norm(sub(*h, q)) <= 1.0e-7 * scale) {
                    hits.push(q);
                }
            }
            return Some(hits.len());
        }
        CrossingVerdict::UnsupportedCarrier => {
            super::witness::event("r4.membership", "ray_cert_unsupported_fallback");
            // @witness(r4.membership.ray_cert_unsupported_fallback)
        }
    }

    let chart = get_or_ref_chart()?;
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
    let dd = dot(d, d);
    let mut starts: Vec<([f64; 2], f64, f64)> = Vec::new();
    for cell in &chart.cells {
        let pad_sag = cell.sag.max(chart.global_sag);
        let Some((_, exit)) = ray_box(origin, d, cell.lo, cell.hi, pad_sag) else {
            continue;
        };
        if exit < 0.0 {
            continue;
        }
        let t = (dot(sub(cell.mid_pt, origin), d) / dd).max(0.0);
        starts.push((cell.uv_mid, t, pad_sag));
    }
    super::witness::event_by("r4.membership", "ray_newton_starts", starts.len() as u64); // @witness(r4.membership.ray_newton_starts)
    stats::bump(&stats::RAY_FACES, 1);
    stats::bump(&stats::RAY_STARTS, starts.len() as u64);
    let _ = (t0, t1);
    let mut hits: Vec<Point> = Vec::new();
    for ([u0, v0], t_start, cell_sag) in starts {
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
                best_in_trim = t > 0.0 && (trim.inside([u, v]) || trim.on_side([u, v], UV_SLACK));
            }
            if res_norm <= 1.0e-10 * scale {
                converged = true;
                break;
            }
            let m = [
                [su.x, sv.x, -d[0]],
                [su.y, sv.y, -d[1]],
                [su.z, sv.z, -d[2]],
            ];
            let dm = det(m);
            if !(dm.abs() > 1.0e-14 * (1.0 + su.magnitude() * sv.magnitude())) {
                if t > 0.0
                    && res_norm <= cell_sag.max(1.0e-6 * scale)
                    && (trim.inside([u, v]) || trim.on_side([u, v], UV_SLACK))
                {
                    singular_near = true;
                }
                break;
            }
            let rhs = [-res[0], -res[1], -res[2]];
            let col = |c: usize| {
                let mut copy = m;
                for row in 0..3 {
                    copy[row][c] = rhs[row];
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
        if trim.on_side(uv, UV_SLACK) {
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
    scale: f64,
}

impl LeafRegions {
    fn build(leaf: &LeafSolid) -> Self {
        let vertices = leaf.boundary().vertices();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let scale = 1.0
            + vertices
                .iter()
                .flat_map(|p| p.iter())
                .fold(0.0f64, |m, x| m.max(x.abs()));
        let faces: Vec<Option<Region>> = (0..leaf.boundary().faces().len())
            .map(|index| Region::build(leaf, index, scale))
            .collect();
        let mut boxes = Vec::with_capacity(faces.len());
        let mut all_shaped = true;
        for region in &faces {
            match region {
                Some(region) => {
                    boxes.push((region.lo, region.hi));
                    for k in 0..3 {
                        lo[k] = lo[k].min(region.lo[k]);
                        hi[k] = hi[k].max(region.hi[k]);
                    }
                }
                None => {
                    all_shaped = false;
                    boxes.push(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]));
                }
            }
        }
        let extent = if lo[0].is_finite() {
            (0..3).map(|k| hi[k] - lo[k]).fold(0.0f64, f64::max)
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
            scale,
        }
    }

    fn near(&self, p: Point, pad: f64) -> bool {
        (0..3).all(|k| p[k] >= self.lo[k] - pad && p[k] <= self.hi[k] + pad)
    }

    fn coincident_band(&self) -> f64 {
        (COINCIDENT_BAND * self.extent).max(coincident_floor(self.scale))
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
    let band = BOUNDARY_BAND * regions(leaf).extent.max(1.0);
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
        if let Some(region) = regions.faces[i].as_ref() {
            if region
                .project(p)
                .is_some_and(|projection| projection.gap <= band && projection.in_trim)
            {
                return true;
            }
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
            .map(|f| (0..3).map(|k| f.hi[k] - f.lo[k]).fold(0.0, f64::max))
            .filter(|d| d.is_finite())
            .collect();
        sizes.sort_by(f64::total_cmp);
        let extent = regions.iter().map(|r| r.extent).fold(1.0, f64::max);
        let median = sizes.get(sizes.len() / 2).copied().unwrap_or(extent);
        let cell = median.max(extent * 1.0e-4).max(1.0e-9);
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
                let span = (0..3)
                    .map(|k| (b[k] - a[k] + 1).max(1) as u64)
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
    for k in 0..3 {
        let ta = (lo[k] - pad - origin[k]) * inv_d[k];
        let tb = (hi[k] + pad - origin[k]) * inv_d[k];
        t0 = t0.max(ta.min(tb));
        t1 = t1.min(ta.max(tb));
    }
    t0 <= t1
}

/// M1 with its evidence: whether `p` is inside `leaf`.
pub(crate) fn classify_point(p: Point, leaf: &LeafSolid) -> Membership {
    stats::bump(&stats::IN_LEAF, 1);
    let regions = regions(leaf);
    let band = BOUNDARY_BAND * regions.extent.max(1.0);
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
            if let Some(region) = regions.faces[i].as_ref() {
                if let Some(projection) = region.project(p) {
                    if projection.gap <= band && projection.in_trim {
                        super::witness::event("r4.membership", "authority_on_boundary"); // @witness(r4.membership)
                        return Membership::Boundary;
                    }
                }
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
            if let Some(region) = regions.faces[i].as_ref() {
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
        if votes.len() == 2 && votes[0] == votes[1] {
            return if votes[0] {
                Membership::Inside { agreeing: 2 }
            } else {
                Membership::Outside { agreeing: 2 }
            };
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
        let theirs = &index.regions[other];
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
    let own_band = regions(&leaves[owner]).coincident_band();
    let mut found: Vec<(usize, bool)> = Vec::new();
    for (other, other_face) in partners {
        if !super::interact::leaves_interact(owner, other)
            || found.iter().any(|(leaf, _)| *leaf == other)
        {
            continue;
        }
        let theirs = regions(&leaves[other]);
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
pub(crate) fn co_surface_pairs(
    leaves: &[LeafSolid],
) -> std::sync::Arc<BTreeSet<((usize, u32), (usize, u32))>> {
    super::witness::event("ran", "co_surface_pairs"); // @witness(ran.co_surface_pairs)
    type Pairs = std::sync::Arc<BTreeSet<((usize, u32), (usize, u32))>>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<u64, Pairs>>> =
        std::sync::OnceLock::new();
    let key = leaf_set_key(leaves);
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return found;
    }
    let built: Pairs = std::sync::Arc::new(super::carrier::same_carrier_pairs(leaves));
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
    fn holed_plate() -> LeafSolid {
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
        let boundary = LeafBoundary::from_face_inputs(vertices, faces).expect("the plate closes");
        LeafSolid::from_boundary(0, boundary)
    }

    #[test]
    fn a_point_in_a_face_hole_is_outside_the_leaf() {
        let leaf = holed_plate();
        assert_eq!(point_in_leaf([1.0, 5.0, 0.5], &leaf), Some(true));
        assert_eq!(point_in_leaf([5.0, 5.0, 0.5], &leaf), Some(false));
        assert_eq!(point_in_leaf([5.0, 5.0, 3.0], &leaf), Some(false));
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
    fn stacked_boxes_share_a_face_with_opposite_normals() {
        let leaves = vec![
            cube([0.0; 3], [1.0; 3]),
            cube([0.0, 0.0, 1.0], [1.0, 1.0, 2.0]),
        ];
        let top = (0..6)
            .find(|&f| {
                let regions = regions(&leaves[0]);
                regions.faces[f]
                    .as_ref()
                    .and_then(Region::plane)
                    .is_some_and(|(n, _)| n[2] > 0.5)
            })
            .unwrap() as u32;
        let found = coincident([0.5, 0.5, 1.0], 0, top, &leaves).unwrap();
        assert_eq!(found, vec![(1, false)]);
        // a sample outside the other leaf's face is not coincident
        let wide = vec![
            cube([0.0; 3], [2.0, 2.0, 1.0]),
            cube([0.0, 0.0, 1.0], [1.0, 1.0, 2.0]),
        ];
        let top = (0..6)
            .find(|&f| {
                regions(&wide[0]).faces[f]
                    .as_ref()
                    .and_then(Region::plane)
                    .is_some_and(|(n, _)| n[2] > 0.5)
            })
            .unwrap() as u32;
        assert_eq!(coincident([1.5, 1.5, 1.0], 0, top, &wide).unwrap(), vec![]);
        assert_eq!(
            coincident([0.5, 0.5, 1.0], 0, top, &wide).unwrap(),
            vec![(1, false)]
        );
    }

    #[test]
    fn a_quad_plate_with_hole_without_hole_uvs_still_excludes_the_hole() {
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
        let boundary = LeafBoundary::from_face_inputs(vertices, faces).expect("closed quad plate");
        let leaf = LeafSolid::from_boundary(99, boundary);
        // Point inside the square through-hole must be Outside (not Inside).
        assert_eq!(point_in_leaf([5.0, 5.0, 0.5], &leaf), Some(false));
        // Point in the solid rim must be Inside.
        assert_eq!(point_in_leaf([1.0, 5.0, 0.5], &leaf), Some(true));
    }

    #[test]
    fn ray_cert_handles_canonical_analytic_carriers_and_falls_back_on_bspline() {
        use super::super::fast_surface::SharedSurface;
        use super::super::ray_cert::{
            analytic_ray_crossings_verdict, AnalyticRayCarrier, CrossingVerdict,
        };
        use std::f64::consts::FRAC_1_SQRT_2;
        use truck_base::cgmath64::{Point3, Vector3, Vector4};
        use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface};

        let unit_trim = UvTrim {
            outer: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            holes: Vec::new(),
        };

        // 1. Canonical Cylinder quarter patch (radius 2 along +Z, first quadrant).
        let cyl_surf = SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(2.0, 0.0, 0.0, 1.0),
                    Vector4::new(2.0, 0.0, 4.0, 1.0),
                ],
                vec![
                    Vector4::new(2.0 * FRAC_1_SQRT_2, 2.0 * FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
                    Vector4::new(
                        2.0 * FRAC_1_SQRT_2,
                        2.0 * FRAC_1_SQRT_2,
                        4.0 * FRAC_1_SQRT_2,
                        FRAC_1_SQRT_2,
                    ),
                ],
                vec![
                    Vector4::new(0.0, 2.0, 0.0, 1.0),
                    Vector4::new(0.0, 2.0, 4.0, 1.0),
                ],
            ],
        )));
        let cyl_carrier = detect_ray_carrier(&cyl_surf);
        assert!(
            matches!(cyl_carrier, AnalyticRayCarrier::Cylinder { radius, .. } if (radius - 2.0).abs() < 1.0e-9),
            "expected Cylinder carrier, got {cyl_carrier:?}"
        );
        let cyl_cell = std::sync::OnceLock::new();
        // Ray through the first quadrant hits once without building ChartData; ray missing cylinder hits 0.
        assert_eq!(
            surface_ray_hits_with_carrier(
                &cyl_surf,
                &cyl_carrier,
                &cyl_cell,
                5.0,
                &unit_trim,
                [5.0, 0.5, 2.0],
                [-1.0, 0.0, 0.0],
                0.0,
                20.0,
                5.0,
            ),
            Some(1)
        );
        assert_eq!(
            surface_ray_hits_with_carrier(
                &cyl_surf,
                &cyl_carrier,
                &cyl_cell,
                5.0,
                &unit_trim,
                [5.0, 3.0, 2.0],
                [-1.0, 0.0, 0.0],
                0.0,
                20.0,
                5.0,
            ),
            Some(0)
        );
        assert!(
            cyl_cell.get().is_none(),
            "canonical Cylinder hits must not eagerly build ChartData"
        );

        // 2. Canonical Cone frustum quarter patch (r0=2 at z=0, r1=1 at z=2, axis +Z).
        let cone_surf = SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(2.0, 0.0, 0.0, 1.0),
                    Vector4::new(1.0, 0.0, 2.0, 1.0),
                ],
                vec![
                    Vector4::new(2.0 * FRAC_1_SQRT_2, 2.0 * FRAC_1_SQRT_2, 0.0, FRAC_1_SQRT_2),
                    Vector4::new(
                        1.0 * FRAC_1_SQRT_2,
                        1.0 * FRAC_1_SQRT_2,
                        2.0 * FRAC_1_SQRT_2,
                        FRAC_1_SQRT_2,
                    ),
                ],
                vec![
                    Vector4::new(0.0, 2.0, 0.0, 1.0),
                    Vector4::new(0.0, 1.0, 2.0, 1.0),
                ],
            ],
        )));
        let cone_carrier = detect_ray_carrier(&cone_surf);
        assert!(
            matches!(cone_carrier, AnalyticRayCarrier::Cone { .. }),
            "expected Cone carrier, got {cone_carrier:?}"
        );
        let cone_cell = std::sync::OnceLock::new();
        assert_eq!(
            surface_ray_hits_with_carrier(
                &cone_surf,
                &cone_carrier,
                &cone_cell,
                5.0,
                &unit_trim,
                [4.0, 0.5, 1.0],
                [-1.0, 0.0, 0.0],
                0.0,
                20.0,
                5.0,
            ),
            Some(1)
        );
        assert!(
            cone_cell.get().is_none(),
            "canonical Cone hits must not eagerly build ChartData"
        );

        // 3. Canonical Sphere octant patch (radius 2 centered at origin, unit-octant).
        let w = FRAC_1_SQRT_2;
        let sph_surf = SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(2)),
            vec![
                vec![
                    Vector4::new(2.0, 0.0, 0.0, 1.0),
                    Vector4::new(2.0 * w, 0.0, 2.0 * w, w),
                    Vector4::new(0.0, 0.0, 2.0, 1.0),
                ],
                vec![
                    Vector4::new(2.0 * w, 2.0 * w, 0.0, w),
                    Vector4::new(2.0 * 0.5, 2.0 * 0.5, 2.0 * 0.5, 0.5),
                    Vector4::new(0.0, 0.0, 2.0 * w, w),
                ],
                vec![
                    Vector4::new(0.0, 2.0, 0.0, 1.0),
                    Vector4::new(0.0, 2.0 * w, 2.0 * w, w),
                    Vector4::new(0.0, 0.0, 2.0, 1.0),
                ],
            ],
        )));
        let sph_carrier = detect_ray_carrier(&sph_surf);
        assert!(
            matches!(sph_carrier, AnalyticRayCarrier::Sphere { radius, .. } if (radius - 2.0).abs() < 1.0e-9),
            "expected Sphere carrier, got {sph_carrier:?}"
        );
        let sph_cell = std::sync::OnceLock::new();
        assert_eq!(
            surface_ray_hits_with_carrier(
                &sph_surf,
                &sph_carrier,
                &sph_cell,
                5.0,
                &unit_trim,
                [5.0, 0.5, 0.5],
                [-1.0, 0.0, 0.0],
                0.0,
                20.0,
                5.0,
            ),
            Some(1)
        );
        assert!(
            sph_cell.get().is_none(),
            "canonical Sphere hits must not eagerly build ChartData"
        );

        // 4. Tightly folded B-spline patch: ray_cert returns UnsupportedCarrier,
        // build_chart adaptively subdivides beyond 17x17, and generic path finds hits.
        let mut ctrl = Vec::with_capacity(6);
        for iu in 0..=5 {
            let u = iu as f64 / 5.0;
            let z = if iu == 2 {
                2.5
            } else if iu == 3 {
                -2.5
            } else {
                0.0
            };
            let mut row = Vec::with_capacity(2);
            for iv in 0..=1 {
                let v = iv as f64;
                row.push(Vector4::new(u, v, z, 1.0));
            }
            ctrl.push(row);
        }
        let folded_bspline = SharedSurface::from_nurbs(NurbsSurface::new(BSplineSurface::new(
            (KnotVec::uniform_knot(3, 3), KnotVec::bezier_knot(1)),
            ctrl,
        )));
        let bspline_carrier = detect_ray_carrier(&folded_bspline);
        assert_eq!(bspline_carrier, AnalyticRayCarrier::Unsupported);
        assert_eq!(
            analytic_ray_crossings_verdict(
                &bspline_carrier,
                Point3::new(0.5, 0.5, -1.0),
                Vector3::unit_z(),
            ),
            CrossingVerdict::UnsupportedCarrier
        );
        let bspline_chart = build_chart(&folded_bspline, 3.0);
        assert!(
            bspline_chart.cells.len() > 256,
            "curvature-adaptive chart must subdivide tight B-spline fold (got {} cells)",
            bspline_chart.cells.len()
        );
        // Ray along +Z at (0.5, 0.5) from z = -1.0 crosses the S-fold once at z = 0.0.
        assert_eq!(
            surface_ray_hits(
                &folded_bspline,
                &bspline_chart,
                &unit_trim,
                [0.5, 0.5, -1.0],
                [0.0, 0.0, 1.0],
                0.0,
                10.0,
                3.0,
            ),
            Some(1)
        );
    }
}
