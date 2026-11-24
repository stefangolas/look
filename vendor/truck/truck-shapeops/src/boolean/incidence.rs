#![allow(dead_code)] // P1: primitives + shadow census only; consumers switch in P2.
//! Curve-incidence primitives (docs/INCIDENCE_AUTHORITY_PLAN.md, P1).
//!
//! Three types, built once from R1's exact nets and read by everything that
//! asks "is this point on that edge / on that face":
//!
//! - [`EdgeCurve`], keyed by `(leaf, lo, hi)`: the exact restriction of a face
//!   surface to the edge's straight uv side, parameter `t` from 0 at `lo` to 1
//!   at `hi`. Every incident face's side is a straight uv segment carrying the
//!   SAME parameter (invariant E1, asserted at build: an edge whose faces
//!   disagree refuses here instead of being averaged).
//! - [`FaceRegion`], one per authored face: the exact surface, its trim as the
//!   loop of EdgeCurves, and a plane certificate when planar.
//! - [`SupportPoint`]: a point named by `(support, t)`. Only this module
//!   constructs one.
//!
//! Tolerances are millimetres scaled by `1 + |coordinates|` (the identity
//! table's convention). No bare uv tolerances. Every decision carries a
//! [`P2Grade`]; nothing here is certified except identity by vertex index.

use std::collections::BTreeMap;

use truck_base::cgmath64::{InnerSpace, Point3, Vector3, Vector4};
use truck_epistemics::P2Grade;
use truck_geometry::prelude::{NurbsSurface, ParametricSurface};

use super::float_cover::{authored_loop_uv, face_surface};
use super::nary::{FaceRef, LeafSolid};

/// The rounding band shared with the identity policy (S9a), in mm per unit
/// of `1 + |coordinate|`.
pub(super) const SAME_POINT: f64 = 1.0e-6;

/// How close (per unit of scale) an edge's curve must be to its chord, with
/// the chord's parameter, for the projection to use the chord: rounding.
const STRAIGHT_ROUNDING: f64 = 1.0e-12;

/// Samples of the coarse scan before refinement (curve projection).
const SCAN: usize = 64;

fn scale_of(points: &[[f64; 3]]) -> f64 {
    1.0 + points
        .iter()
        .flat_map(|p| p.iter())
        .fold(0.0f64, |m, x| m.max(x.abs()))
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn arr(p: Point3) -> [f64; 3] {
    [p.x, p.y, p.z]
}

/// One undirected authored edge of one leaf (`lo < hi`, vertex indices).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct EdgeKey {
    pub(super) leaf: usize,
    pub(super) lo: usize,
    pub(super) hi: usize,
}

impl EdgeKey {
    pub(super) fn new(leaf: usize, a: usize, b: usize) -> Self {
        Self {
            leaf,
            lo: a.min(b),
            hi: a.max(b),
        }
    }
}

/// One face's view of an edge: the loop side index and the uv of the edge's
/// `lo` and `hi` ends on that face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Side {
    pub(super) face: u32,
    pub(super) index: usize,
    pub(super) uv_lo: [f64; 2],
    pub(super) uv_hi: [f64; 2],
    /// Whether the face carries a recorded net (otherwise its surface is the
    /// bilinear corner quad).
    pub(super) netted: bool,
}

impl Side {
    fn uv(&self, t: f64) -> [f64; 2] {
        [
            self.uv_lo[0] + t * (self.uv_hi[0] - self.uv_lo[0]),
            self.uv_lo[1] + t * (self.uv_hi[1] - self.uv_lo[1]),
        ]
    }
}

/// Why an edge has no curve.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum EdgeRefusal {
    /// No incident face has an exact surface and an authored loop parameter.
    NoSide,
    /// Two incident faces' restrictions differ (E1) by `gap` mm.
    Disagree { gap: f64 },
}

/// The exact curve of one authored edge.
#[derive(Clone, Debug)]
pub(super) struct EdgeCurve {
    key: EdgeKey,
    lo_point: [f64; 3],
    hi_point: [f64; 3],
    sides: Vec<Side>,
    /// The side the curve is evaluated on (netted first, lowest face index).
    primary: usize,
    surface: NurbsSurface<Vector4>,
    straight: bool,
    /// The worst E1 gap between this edge's sides (0 with one side).
    agreement: f64,
    scale: f64,
}

/// A point projected onto an edge curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CurveProjection {
    pub(super) t: f64,
    pub(super) point: [f64; 3],
    pub(super) gap: f64,
}

impl EdgeCurve {
    pub(super) fn key(&self) -> EdgeKey {
        self.key
    }

    pub(super) fn sides(&self) -> &[Side] {
        &self.sides
    }

    pub(super) fn is_straight(&self) -> bool {
        self.straight
    }

    pub(super) fn agreement(&self) -> f64 {
        self.agreement
    }

    /// The rounding band of this edge, in mm.
    pub(super) fn band(&self) -> f64 {
        SAME_POINT * self.scale
    }

    /// The curve point at `t`. The ends are the authored vertices exactly
    /// (identity by index, never by evaluation).
    pub(super) fn eval(&self, t: f64) -> [f64; 3] {
        if t <= 0.0 {
            return self.lo_point;
        }
        if t >= 1.0 {
            return self.hi_point;
        }
        let uv = self.sides[self.primary].uv(t);
        arr(self.surface.subs(uv[0], uv[1]))
    }

    /// The uv of `t` on `face`'s side of this edge (exact: a side is a
    /// straight uv segment and E1 holds the parameter common).
    pub(super) fn uv_on(&self, face: u32, t: f64) -> Option<[f64; 2]> {
        self.sides
            .iter()
            .find(|side| side.face == face)
            .map(|side| side.uv(t.clamp(0.0, 1.0)))
    }

    /// The nearest curve point to `p`: a coarse scan, golden section around
    /// the best sample, then Newton on `(C(t) - p) . C'(t) = 0`, a step kept
    /// only when it does not increase the gap. One primitive for every
    /// point-to-edge question (it replaces `side_param`, `closest_on_edge`,
    /// chord ratios and 3D chord gates).
    pub(super) fn project(&self, p: [f64; 3]) -> CurveProjection {
        if self.straight {
            let (a, b) = (self.lo_point, self.hi_point);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let len2 = ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2];
            let t = if len2 > 0.0 {
                (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / len2)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };
            let point = self.eval(t);
            return CurveProjection {
                t,
                point,
                gap: dist(point, p),
            };
        }
        let side = self.sides[self.primary];
        project_on_side(&self.surface, side.uv_lo, side.uv_hi, p, |t| self.eval(t))
    }

    /// The support point at parameter `t`.
    pub(super) fn point_at(&self, t: f64) -> SupportPoint {
        let t = t.clamp(0.0, 1.0);
        let grade = if t == 0.0 || t == 1.0 {
            // the authored vertex, by index (D7)
            P2Grade::Certified
        } else {
            P2Grade::FloatDecided
        };
        SupportPoint {
            support: Support::Edge(self.key),
            t,
            point: self.eval(t),
            grade,
        }
    }

    /// The support point naming `p` on this edge, when `p` is within
    /// `band_mm` of the curve. Ends snap to the authored vertex when within
    /// the edge's own rounding band.
    pub(super) fn support_of(&self, p: [f64; 3], band_mm: f64) -> Option<SupportPoint> {
        let projection = self.project(p);
        if projection.gap > band_mm {
            return None;
        }
        let band = self.band();
        if dist(p, self.lo_point) <= band {
            return Some(self.point_at(0.0));
        }
        if dist(p, self.hi_point) <= band {
            return Some(self.point_at(1.0));
        }
        Some(SupportPoint {
            support: Support::Edge(self.key),
            t: projection.t,
            point: projection.point,
            grade: P2Grade::FloatDecided,
        })
    }
}

/// Whether `curve(t)` is the chord `lo -> hi` at the chord's own parameter,
/// to rounding, at interior probes.
fn is_chord(curve: impl Fn(f64) -> [f64; 3], lo: [f64; 3], hi: [f64; 3], scale: f64) -> bool {
    [0.125, 0.25, 0.5, 0.75, 0.875].iter().all(|&t| {
        let chord = [
            lo[0] + t * (hi[0] - lo[0]),
            lo[1] + t * (hi[1] - lo[1]),
            lo[2] + t * (hi[2] - lo[2]),
        ];
        dist(curve(t), chord) <= STRAIGHT_ROUNDING * scale
    })
}

/// Nearest point of the surface restricted to the uv segment `uv_a -> uv_b`.
/// `eval(t)` must return the curve point (ends exact).
pub(super) fn project_on_side(
    surface: &NurbsSurface<Vector4>,
    uv_a: [f64; 2],
    uv_b: [f64; 2],
    p: [f64; 3],
    eval: impl Fn(f64) -> [f64; 3],
) -> CurveProjection {
    let gap2 = |t: f64| {
        let q = eval(t);
        (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)
    };
    let step = 1.0 / SCAN as f64;
    let best = (0..=SCAN)
        .map(|k| k as f64 * step)
        .min_by(|x, y| gap2(*x).total_cmp(&gap2(*y)))
        .unwrap_or(0.0);
    let (mut lo, mut hi) = ((best - step).max(0.0), (best + step).min(1.0));
    let phi = 0.5 * (5.0f64.sqrt() - 1.0);
    for _ in 0..60 {
        let (x1, x2) = (hi - phi * (hi - lo), lo + phi * (hi - lo));
        if gap2(x1) <= gap2(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    let mut t = 0.5 * (lo + hi);
    let mut g = gap2(t);
    // Newton on f(t) = (C - p) . C', C' = Su du + Sv dv,
    // f' = C'.C' + (C - p) . (Suu du^2 + 2 Suv du dv + Svv dv^2).
    // A step is kept when it reduces |f| (the squared gap is flat to rounding
    // near the foot, so it cannot judge the last digits of t) and does not
    // raise the gap beyond rounding.
    let (du, dv) = (uv_b[0] - uv_a[0], uv_b[1] - uv_a[1]);
    let residual = |t: f64| {
        let (u, v) = (uv_a[0] + t * du, uv_a[1] + t * dv);
        let c = surface.subs(u, v);
        let r = Vector3::new(c.x - p[0], c.y - p[1], c.z - p[2]);
        let d1 = surface.uder(u, v) * du + surface.vder(u, v) * dv;
        let d2 = surface.uuder(u, v) * (du * du)
            + surface.uvder(u, v) * (2.0 * du * dv)
            + surface.vvder(u, v) * (dv * dv);
        (r.dot(d1), d1.dot(d1) + r.dot(d2))
    };
    let (mut f, mut fp) = residual(t);
    for _ in 0..8 {
        if !(fp > 0.0) || !f.is_finite() || f == 0.0 {
            break;
        }
        let next = (t - f / fp).clamp(0.0, 1.0);
        if next == t {
            break;
        }
        let gn = gap2(next);
        let (fn_, fpn) = residual(next);
        if !(fn_.abs() < f.abs()) || !(gn <= g * (1.0 + 1.0e-9) + 1.0e-30) {
            break;
        }
        t = next;
        g = gn;
        f = fn_;
        fp = fpn;
    }
    CurveProjection {
        t,
        point: eval(t),
        gap: g.sqrt(),
    }
}

/// What a point is supported by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Support {
    Edge(EdgeKey),
    /// A trace curve, by its shared arc identity (constructed in P2).
    Trace(u64),
}

/// A point named by its support and parameter. Fields are private: only the
/// authorities in this module mint one.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SupportPoint {
    support: Support,
    t: f64,
    point: [f64; 3],
    grade: P2Grade,
}

impl SupportPoint {
    pub(super) fn support(&self) -> Support {
        self.support
    }
    pub(super) fn t(&self) -> f64 {
        self.t
    }
    pub(super) fn point(&self) -> [f64; 3] {
        self.point
    }
    pub(super) fn grade(&self) -> &P2Grade {
        &self.grade
    }
}

/// The ordered points of one support. Every face incident to the support
/// reads this one list (K6 by construction).
#[derive(Clone, Debug, Default)]
pub(super) struct SupportList {
    points: Vec<SupportPoint>,
}

impl SupportList {
    /// Inserts `point`, merging it into an existing entry within `band_mm`
    /// (model distance). Returns the index of the entry that names it.
    pub(super) fn insert(&mut self, point: SupportPoint, band_mm: f64) -> usize {
        if let Some(index) = self
            .points
            .iter()
            .position(|q| dist(q.point, point.point) <= band_mm)
        {
            return index;
        }
        let at = self.points.partition_point(|q| q.t < point.t);
        self.points.insert(at, point);
        at
    }

    pub(super) fn points(&self) -> &[SupportPoint] {
        &self.points
    }
}

/// A point projected onto a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FaceProjection {
    pub(super) uv: [f64; 2],
    pub(super) gap: f64,
    /// Whether the inverse verified within the inverter's tolerance.
    pub(super) verified: bool,
    pub(super) in_trim: bool,
}

/// One authored face: exact surface and trim.
#[derive(Clone, Debug)]
pub(super) struct FaceRegion {
    face: (usize, u32),
    surface: NurbsSurface<Vector4>,
    corners_uv: Vec<[f64; 2]>,
    /// The loop's edges in loop order, with whether the loop runs lo -> hi.
    edges: Vec<(EdgeKey, bool)>,
    plane: Option<([f64; 3], f64)>,
    netted: bool,
}

impl FaceRegion {
    pub(super) fn face(&self) -> (usize, u32) {
        self.face
    }
    pub(super) fn surface(&self) -> &NurbsSurface<Vector4> {
        &self.surface
    }
    pub(super) fn corners_uv(&self) -> &[[f64; 2]] {
        &self.corners_uv
    }
    pub(super) fn edges(&self) -> &[(EdgeKey, bool)] {
        &self.edges
    }
    /// The plane `(unit normal, offset)` when the face's SURFACE is planar.
    pub(super) fn plane(&self) -> Option<([f64; 3], f64)> {
        self.plane
    }

    /// Whether `uv` is inside the trim (the corner polygon: every side is a
    /// straight uv segment, so this is exact up to rounding). Points on the
    /// polygon's boundary count as inside.
    pub(super) fn uv_in_trim(&self, uv: [f64; 2]) -> bool {
        uv_in_polygon(&self.corners_uv, uv)
    }

    /// Projects `p` onto the face surface (the robust inverter of
    /// surface_measure, hinted by `hint`).
    pub(super) fn project(&self, p: [f64; 3], hint: Option<[f64; 2]>) -> FaceProjection {
        let ((u, v), verified) =
            super::surface_measure::invert(&self.surface, p, hint.map(|h| (h[0], h[1])));
        let q = arr(self.surface.subs(u, v));
        FaceProjection {
            uv: [u, v],
            gap: dist(q, p),
            verified,
            in_trim: self.uv_in_trim([u, v]),
        }
    }
}

/// Crossing-number containment with a boundary-inclusive test.
pub(super) fn uv_in_polygon(polygon: &[[f64; 2]], uv: [f64; 2]) -> bool {
    let n = polygon.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        if super::float_cover::point_segment_gap_uv(uv, a, b) <= 1.0e-14 {
            return true;
        }
        if (a[1] > uv[1]) != (b[1] > uv[1]) {
            let x = a[0] + (uv[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if uv[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// The P1 authority: every edge curve and face region of the leaves.
#[derive(Debug, Default)]
pub(super) struct Incidence {
    edges: BTreeMap<EdgeKey, EdgeCurve>,
    refused: BTreeMap<EdgeKey, EdgeRefusal>,
    regions: BTreeMap<(usize, u32), FaceRegion>,
    /// Faces with no exact surface or no authored loop parameters.
    unregioned: Vec<(usize, u32)>,
}

impl Incidence {
    /// Builds every curve and region once.
    pub(super) fn build(leaves: &[LeafSolid]) -> Self {
        let mut out = Incidence::default();
        let extent = super::support_audit::model_extent(leaves);
        for (leaf_index, leaf) in leaves.iter().enumerate() {
            let boundary = leaf.boundary();
            let vertices = boundary.vertices();
            let mut sides: BTreeMap<EdgeKey, Vec<(Side, NurbsSurface<Vector4>)>> = BTreeMap::new();
            let mut all_keys: Vec<EdgeKey> = Vec::new();
            for (face_index, face) in boundary.faces().iter().enumerate() {
                let reference = FaceRef::new(leaf_index, face_index as u32);
                let loop_ = face.loop_();
                let count = loop_.len();
                let edges: Vec<(EdgeKey, bool)> = (0..count)
                    .map(|i| {
                        let (a, b) = (loop_[i], loop_[(i + 1) % count]);
                        (EdgeKey::new(leaf_index, a, b), a < b)
                    })
                    .collect();
                all_keys.extend(edges.iter().map(|(key, _)| *key));
                let (Ok(surface), Some(corners)) = (
                    face_surface(leaf, reference).map(|s| s.surface),
                    authored_loop_uv(leaf, reference),
                ) else {
                    out.unregioned.push((leaf_index, face_index as u32));
                    continue;
                };
                if corners.len() != count {
                    out.unregioned.push((leaf_index, face_index as u32));
                    continue;
                }
                let netted = face.net().is_some();
                for (i, (key, forward)) in edges.iter().enumerate() {
                    let (start, end) = (corners[i], corners[(i + 1) % count]);
                    let (uv_lo, uv_hi) = if *forward { (start, end) } else { (end, start) };
                    sides.entry(*key).or_default().push((
                        Side {
                            face: face_index as u32,
                            index: i,
                            uv_lo,
                            uv_hi,
                            netted,
                        },
                        surface.clone(),
                    ));
                }
                let plane = super::support_audit::face_plane(
                    leaves,
                    (leaf_index, face_index as u32),
                    extent,
                );
                out.regions.insert(
                    (leaf_index, face_index as u32),
                    FaceRegion {
                        face: (leaf_index, face_index as u32),
                        surface,
                        corners_uv: corners,
                        edges,
                        plane,
                        netted,
                    },
                );
            }
            all_keys.sort();
            all_keys.dedup();
            for key in all_keys {
                let (Some(&lo_point), Some(&hi_point)) =
                    (vertices.get(key.lo), vertices.get(key.hi))
                else {
                    out.refused.insert(key, EdgeRefusal::NoSide);
                    continue;
                };
                let Some(mut users) = sides.remove(&key) else {
                    out.refused.insert(key, EdgeRefusal::NoSide);
                    continue;
                };
                // netted first, then lowest face index: deterministic
                users.sort_by_key(|(side, _)| (!side.netted, side.face));
                let scale = scale_of(&[lo_point, hi_point]);
                let at = |side: &Side, surface: &NurbsSurface<Vector4>, t: f64| {
                    let uv = side.uv(t);
                    arr(surface.subs(uv[0], uv[1]))
                };
                let probes = [0.125, 0.25, 0.5, 0.75, 0.875];
                let mut agreement = 0.0f64;
                for (side, surface) in users.iter().skip(1) {
                    // a bilinear quad side is a chord: it is only compared when
                    // both sides are exact nets (E1 is about the two nets)
                    if !(side.netted && users[0].0.netted) {
                        continue;
                    }
                    for t in probes {
                        agreement = agreement
                            .max(dist(at(side, surface, t), at(&users[0].0, &users[0].1, t)));
                    }
                }
                if agreement > SAME_POINT * scale {
                    out.refused
                        .insert(key, EdgeRefusal::Disagree { gap: agreement });
                    continue;
                }
                let (primary_side, surface) = (users[0].0, users[0].1.clone());
                // Straight means the curve IS the chord with the chord's own
                // parameter, to rounding (1e-12 of scale): the projection's
                // fast path evaluates the chord ratio. The identity band
                // (1e-6 of scale, ~2e-3 mm at hypercar scale) admits curved
                // and non-uniform edges (measured 2026-11-22: on-curve gaps
                // to 7.6e-4 mm on suspension_rear with the band here).
                let straight = is_chord(
                    |t| at(&primary_side, &surface, t),
                    lo_point,
                    hi_point,
                    scale,
                );
                out.edges.insert(
                    key,
                    EdgeCurve {
                        key,
                        lo_point,
                        hi_point,
                        sides: users.iter().map(|(side, _)| *side).collect(),
                        primary: 0,
                        surface,
                        straight,
                        agreement,
                        scale,
                    },
                );
            }
        }
        out
    }

    pub(super) fn edge(&self, key: EdgeKey) -> Option<&EdgeCurve> {
        self.edges.get(&key)
    }

    /// Every built (non-refused) edge curve, in key order.
    pub(super) fn edge_curves(&self) -> impl Iterator<Item = &EdgeCurve> {
        self.edges.values()
    }

    pub(super) fn refusal(&self, key: EdgeKey) -> Option<&EdgeRefusal> {
        self.refused.get(&key)
    }

    pub(super) fn region(&self, face: (usize, u32)) -> Option<&FaceRegion> {
        self.regions.get(&face)
    }

    /// Fact I2: whether the uv polyline `points` on `face` runs along edge
    /// `key` of that face: every point, evaluated on the face's exact surface,
    /// within the edge's band of its curve, the parameter monotone, and at
    /// least one point interior to the edge (two vertices alone are not a
    /// run). Proximity of a whole monotone run, not of one point.
    pub(super) fn run_along(&self, face: (usize, u32), key: EdgeKey, points: &[[f64; 2]]) -> bool {
        if points.len() < 2 {
            return false;
        }
        let (Some(region), Some(curve)) = (self.regions.get(&face), self.edges.get(&key)) else {
            return false;
        };
        if !region.edges.iter().any(|(k, _)| *k == key) {
            return false;
        }
        // diagnostic: LOOK_INCIDENCE_I2_BAND scales the identity band
        let factor = std::env::var("LOOK_INCIDENCE_I2_BAND")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(1.0);
        let band = curve.band() * factor;
        let mut ts = Vec::with_capacity(points.len());
        for uv in points {
            let p = arr(region.surface.subs(uv[0], uv[1]));
            let projection = curve.project(p);
            if projection.gap > band {
                return false;
            }
            ts.push(projection.t);
        }
        let up = ts.windows(2).all(|w| w[1] > w[0]);
        let down = ts.windows(2).all(|w| w[1] < w[0]);
        (up || down) && ts.iter().any(|t| *t > 0.0 && *t < 1.0)
    }

    /// Fact I2 for a chord whose ends lie on edge `key` of `face`: whether
    /// it CUTS the face, i.e. some point is off the edge's exact curve by
    /// more than a tight band (the trace's accuracy, not the identity band:
    /// at 1e-5 mm a real feature sits inside the identity band) and lies
    /// inside the face's trim. A chord that only bulges outward is not on
    /// this face; one that stays on the curve is the edge itself.
    pub(super) fn chord_cuts(&self, face: (usize, u32), key: EdgeKey, points: &[[f64; 2]]) -> bool {
        let (Some(region), Some(curve)) = (self.regions.get(&face), self.edges.get(&key)) else {
            return false;
        };
        let factor = std::env::var("LOOK_INCIDENCE_CHORD_BAND")
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(1.0e-3);
        let band = curve.band() * factor;
        // per point: 0 on the edge, 1 off and inside the trim, 2 off and outside
        let states: Vec<u8> = points
            .iter()
            .map(|uv| {
                let p = arr(region.surface.subs(uv[0], uv[1]));
                if curve.project(p).gap <= band {
                    0
                } else if region.uv_in_trim(*uv) {
                    1
                } else {
                    2
                }
            })
            .collect();
        if super::diag::on("LOOK_BORDER_CHORD_TRACE") {
            let count = |k: u8| states.iter().filter(|s| **s == k).count();
            let changes = states.windows(2).filter(|w| w[0] != w[1]).count();
            let worst = points
                .iter()
                .map(|uv| curve.project(arr(region.surface.subs(uv[0], uv[1]))).gap)
                .fold(0.0f64, f64::max);
            let other_faces: Vec<u32> = curve.sides().iter().map(|s| s.face).collect();
            eprintln!(
                "CHORDCUTS face={face:?} edge={key:?} faces_of_edge={other_faces:?} straight={} on={} in={} out={} changes={changes} worst_gap_mm={worst:.3e} plane={:?} corners={:?} uv0={:?} uvmid={:?} uvlast={:?} pmid={:?}",
                curve.is_straight(),
                count(0),
                count(1),
                count(2),
                region.plane(),
                region.corners_uv(),
                points.first(),
                points.get(points.len() / 2),
                points.last(),
                points
                    .get(points.len() / 2)
                    .map(|uv| arr(region.surface.subs(uv[0], uv[1])))
            );
            let corner3: Vec<[f64; 3]> = region
                .corners_uv()
                .iter()
                .map(|uv| arr(region.surface.subs(uv[0], uv[1])))
                .collect();
            // winding of the chord midpoint against the face's TRUE boundary
            // (its edge curves, sampled), in the (y, z) plane
            if let Some(pm) = points
                .get(points.len() / 2)
                .map(|uv| arr(region.surface.subs(uv[0], uv[1])))
            {
                let mut ring: Vec<[f64; 2]> = Vec::new();
                for (k, forward) in region.edges() {
                    if let Some(c) = self.edges.get(k) {
                        for j in 0..64 {
                            let t = j as f64 / 64.0;
                            let q = c.eval(if *forward { t } else { 1.0 - t });
                            ring.push([q[1], q[2]]);
                        }
                    }
                }
                let inside = uv_in_polygon(&ring, [pm[1], pm[2]]);
                let rim: Vec<[f64; 2]> = ring.iter().step_by(16).copied().collect();
                eprintln!("CHORDWIND face={face:?} pmid_inside_true_boundary={inside} ring_samples={rim:?}");
            }
            let mid_uv = [0.5, 0.25];
            eprintln!(
                "CHORDFACE face={face:?} edges={:?} corner3={corner3:?} chart_mid={:?}",
                region.edges(),
                arr(region.surface.subs(mid_uv[0], mid_uv[1]))
            );
        }
        states.contains(&1)
    }

    /// The loop edge of `face` that `p` lies on (within `band_mm`), with its
    /// parameter: the nearest such edge.
    pub(super) fn on_border(
        &self,
        face: (usize, u32),
        p: [f64; 3],
        band_mm: f64,
    ) -> Option<(EdgeKey, CurveProjection)> {
        let region = self.regions.get(&face)?;
        region
            .edges
            .iter()
            .filter_map(|(key, _)| {
                let curve = self.edges.get(key)?;
                let projection = curve.project(p);
                (projection.gap <= band_mm).then_some((*key, projection))
            })
            .min_by(|a, b| a.1.gap.total_cmp(&b.1.gap))
    }
}

/// Shadow census (LOOK_INCIDENCE_SHADOW): builds the authority beside the
/// existing code and compares its projection with `side_param` and
/// `closest_on_edge` on on-curve and offset probes, and the face projection
/// round trip. Decides nothing. Returns one report line.
pub(super) fn shadow_census(leaves: &[LeafSolid]) -> String {
    let incidence = Incidence::build(leaves);
    let mut straight = 0usize;
    let mut probes = 0usize;
    // worst |gap_new - gap_old| over probes, and how often old was worse
    let (mut worst_side, mut worst_closest) = (0.0f64, 0.0f64);
    let (mut new_better, mut old_better) = (0usize, 0usize);
    let mut worst_on_curve = 0.0f64;
    let mut examples: Vec<String> = Vec::new();
    for curve in incidence.edges.values() {
        if curve.straight {
            straight += 1;
        }
        let side = curve.sides[curve.primary];
        let span = dist(curve.lo_point, curve.hi_point).max(1.0e-3);
        for (k, t) in [0.1, 0.37, 0.5, 0.81].into_iter().enumerate() {
            let on = curve.eval(t);
            // deterministic offsets off the curve: 1e-3 and 1e-2 of the span
            for (j, offset) in [0.0, 1.0e-3, 1.0e-2].into_iter().enumerate() {
                let dir = [
                    ((k + j) % 3 == 0) as u8 as f64,
                    ((k + j) % 3 == 1) as u8 as f64,
                    ((k + j) % 3 == 2) as u8 as f64,
                ];
                let p = [
                    on[0] + offset * span * dir[0],
                    on[1] + offset * span * dir[1],
                    on[2] + offset * span * dir[2],
                ];
                probes += 1;
                let new = curve.project(p);
                if offset == 0.0 {
                    worst_on_curve = worst_on_curve.max(new.gap);
                }
                let (_, old_gap) =
                    super::float_cover::side_param(&curve.surface, side.uv_lo, side.uv_hi, p);
                let closest = super::float_trace::closest_on_edge(
                    &curve.surface,
                    side.uv_lo,
                    side.uv_hi,
                    Point3::new(p[0], p[1], p[2]),
                )
                .map(|(_, _, d)| d);
                let d_side = (new.gap - old_gap).abs();
                worst_side = worst_side.max(d_side);
                if let Some(c) = closest {
                    worst_closest = worst_closest.max((new.gap - c).abs());
                }
                if new.gap + 1.0e-9 < old_gap {
                    new_better += 1;
                }
                if old_gap + 1.0e-9 < new.gap {
                    old_better += 1;
                    if examples.len() < 4 {
                        examples.push(format!(
                            "{:?} t={t} off={offset} new={:.3e} old={:.3e}",
                            curve.key, new.gap, old_gap
                        ));
                    }
                }
            }
        }
    }
    // face round trip: interior uv points must invert to themselves, in trim
    let (mut face_probes, mut face_miss, mut trim_miss) = (0usize, 0usize, 0usize);
    let mut worst_face = 0.0f64;
    let mut planes = 0usize;
    for region in incidence.regions.values() {
        if region.plane.is_some() {
            planes += 1;
        }
        let n = region.corners_uv.len() as f64;
        let centroid = region.corners_uv.iter().fold([0.0, 0.0], |acc, uv| {
            [acc[0] + uv[0] / n, acc[1] + uv[1] / n]
        });
        for corner in &region.corners_uv {
            for w in [0.25, 0.75] {
                let uv = [
                    centroid[0] + w * (corner[0] - centroid[0]),
                    centroid[1] + w * (corner[1] - centroid[1]),
                ];
                let p = arr(region.surface.subs(uv[0], uv[1]));
                face_probes += 1;
                let projection = region.project(p, None);
                worst_face = worst_face.max(projection.gap);
                if projection.gap > SAME_POINT * scale_of(&[p]) {
                    face_miss += 1;
                }
                // a convex combination of the corners is inside a convex trim;
                // only count misses where the source uv itself is in trim
                if region.uv_in_trim(uv) && !projection.in_trim {
                    trim_miss += 1;
                }
            }
        }
    }
    let disagree = incidence
        .refused
        .values()
        .filter(|r| matches!(r, EdgeRefusal::Disagree { .. }))
        .count();
    format!(
        "INCIDENCE P1 edges={} straight={straight} refused_noside={} refused_e1={disagree} regions={} planes={planes} unregioned={} probes={probes} on_curve_worst={worst_on_curve:.3e} vs_side_param_worst={worst_side:.3e} vs_closest_worst={worst_closest:.3e} new_better={new_better} old_better={old_better} face_probes={face_probes} face_worst={worst_face:.3e} face_miss={face_miss} trim_miss={trim_miss} examples={examples:?}",
        incidence.edges.len(),
        incidence.refused.len() - disagree,
        incidence.regions.len(),
        incidence.unregioned.len(),
    )
}

/// P3 membership authority: the crossings of the ray `origin + t direction`
/// (t > 0) with the EXACT surface of face `face_index` of `leaf`, inside the
/// face's uv trim. The ray is sampled inside the surface's control box, each
/// sample projected onto the surface, then refined by Newton on
/// S(u, v) = origin + t d; hits are de-duplicated in model space. `None`
/// (undecided) when the face has no exact surface or when a hit lies within
/// 1e-9 in uv of the trim boundary (a ray through an edge counts on both
/// faces). A tangent ray (singular Newton) contributes no hit and is not
/// detected here: FloatDecided.
pub(super) fn exact_face_ray_hits(
    leaf: &LeafSolid,
    face_index: usize,
    origin: [f64; 3],
    direction: [f64; 3],
) -> Option<usize> {
    let reference = FaceRef::new(0, face_index as u32);
    let surface = face_surface(leaf, reference).ok()?.surface;
    let corners = authored_loop_uv(leaf, reference)?;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for row in surface.control_points() {
        for c in row {
            if c.w == 0.0 {
                continue;
            }
            let p = [c.x / c.w, c.y / c.w, c.z / c.w];
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let scale = scale_of(&[lo, hi]);
    let pad = 1.0e-6 * scale;
    let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
    for k in 0..3 {
        let (a, b) = (lo[k] - pad, hi[k] + pad);
        if direction[k].abs() < 1.0e-300 {
            if origin[k] < a || origin[k] > b {
                return Some(0);
            }
            continue;
        }
        let (mut ta, mut tb) = (
            (a - origin[k]) / direction[k],
            (b - origin[k]) / direction[k],
        );
        if ta > tb {
            std::mem::swap(&mut ta, &mut tb);
        }
        t0 = t0.max(ta);
        t1 = t1.min(tb);
    }
    if t0 > t1 {
        return Some(0);
    }
    let ray = |t: f64| {
        [
            origin[0] + t * direction[0],
            origin[1] + t * direction[1],
            origin[2] + t * direction[2],
        ]
    };
    let det = |m: [[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    const STEPS: usize = 96;
    let mut hits: Vec<[f64; 3]> = Vec::new();
    for i in 0..=STEPS {
        let t_start = t0 + (t1 - t0) * i as f64 / STEPS as f64;
        let ((u0, v0), _) = super::surface_measure::invert(&surface, ray(t_start), None);
        let (mut u, mut v, mut t) = (u0, v0, t_start);
        let mut converged = false;
        for _ in 0..40 {
            let s = surface.subs(u, v);
            let r = ray(t);
            let res = [s.x - r[0], s.y - r[1], s.z - r[2]];
            if (res[0] * res[0] + res[1] * res[1] + res[2] * res[2]).sqrt() <= 1.0e-10 * scale {
                converged = true;
                break;
            }
            let su = surface.uder(u, v);
            let sv = surface.vder(u, v);
            let m = [
                [su.x, sv.x, -direction[0]],
                [su.y, sv.y, -direction[1]],
                [su.z, sv.z, -direction[2]],
            ];
            let d = det(m);
            if !(d.abs() > 1.0e-14 * (1.0 + su.magnitude() * sv.magnitude())) {
                break;
            }
            let rhs = [-res[0], -res[1], -res[2]];
            let col = |c: usize| {
                let mut copy = m;
                for row in 0..3 {
                    copy[row][c] = rhs[row];
                }
                det(copy) / d
            };
            let (du, dv, dt) = (col(0), col(1), col(2));
            u += du;
            v += dv;
            t += dt;
            if !(u.is_finite() && v.is_finite() && t.is_finite()) {
                break;
            }
        }
        if !converged
            || t <= 0.0
            || !(-1.0e-12..=1.0 + 1.0e-12).contains(&u)
            || !(-1.0e-12..=1.0 + 1.0e-12).contains(&v)
        {
            continue;
        }
        let uv = [u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)];
        if !uv_in_polygon(&corners, uv) {
            continue;
        }
        let on_trim_edge = (0..corners.len()).any(|k| {
            super::float_cover::point_segment_gap_uv(
                uv,
                corners[k],
                corners[(k + 1) % corners.len()],
            ) <= 1.0e-9
        });
        if on_trim_edge {
            return None;
        }
        let q = ray(t);
        if !hits.iter().any(|h| dist(*h, q) <= 1.0e-7 * scale) {
            hits.push(q);
        }
    }
    Some(hits.len())
}

/// The K6 uv rule (`subdivision_census`): a uv point is on the side when its
/// foot parameter is interior by 1e-9 and the foot is within 1e-9 in uv.
fn uv_rule_on_side(uv: [f64; 2], lo: [f64; 2], hi: [f64; 2]) -> bool {
    let d = [hi[0] - lo[0], hi[1] - lo[1]];
    let len2 = d[0] * d[0] + d[1] * d[1];
    if !(len2 > 0.0) {
        return false;
    }
    let t = ((uv[0] - lo[0]) * d[0] + (uv[1] - lo[1]) * d[1]) / len2;
    if !(t > 1.0e-9 && t < 1.0 - 1.0e-9) {
        return false;
    }
    let foot = [lo[0] + t * d[0], lo[1] + t * d[1]];
    (foot[0] - uv[0]).abs() <= 1.0e-9 && (foot[1] - uv[1]).abs() <= 1.0e-9
}

/// P2 shadow, fact I6 (LOOK_INCIDENCE_SHADOW): the split list of every
/// authored edge as the authority would decide it ONCE, from the arcs as
/// built (before any cover pass): every arc point within the edge's rounding
/// band of its exact curve, interior to it, merged by model distance. It is
/// compared with what the passes left on each face of the edge (`fin`), and
/// the K6 uv rule is compared with the 3D test on the final points. Decides
/// nothing. Returns one report line.
pub(super) fn split_census(
    leaves: &[LeafSolid],
    built: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> String {
    let incidence = Incidence::build(leaves);
    let mut misaligned = 0usize;
    // along-edge runs: [as built, final]
    let mut runs = [0usize; 2];
    let mut lists = |arcs_by_face: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
                     per_face: bool|
     -> BTreeMap<(EdgeKey, Option<(usize, u32)>), SupportList> {
        let mut out: BTreeMap<(EdgeKey, Option<(usize, u32)>), SupportList> = BTreeMap::new();
        for (face, arcs) in arcs_by_face {
            let Some(region) = incidence.region(*face) else {
                continue;
            };
            for (key, _) in region.edges() {
                let Some(curve) = incidence.edge(*key) else {
                    continue;
                };
                let band = curve.band();
                for arc in arcs {
                    if arc.canonical.len() != arc.points.len() {
                        misaligned += 1;
                        continue;
                    }
                    // A run of consecutive points on the edge is the arc
                    // running ALONG it (fact I2): only the run's ends split
                    // the edge; its interior points are the edge itself.
                    let on: Vec<Option<SupportPoint>> = arc
                        .canonical
                        .iter()
                        .map(|p| curve.support_of(*p, band))
                        .collect();
                    let n = on.len();
                    let mut i = 0;
                    while i < n {
                        if on[i].is_none() {
                            i += 1;
                            continue;
                        }
                        let start = i;
                        while i + 1 < n && on[i + 1].is_some() {
                            i += 1;
                        }
                        if i > start {
                            runs[per_face as usize] += 1;
                        }
                        let mut ends = vec![start];
                        if i > start {
                            ends.push(i);
                        }
                        for end in ends {
                            if let Some(sp) = on[end].clone() {
                                if sp.t() > 0.0 && sp.t() < 1.0 {
                                    out.entry((*key, per_face.then_some(*face)))
                                        .or_default()
                                        .insert(sp, band);
                                }
                            }
                        }
                        i += 1;
                    }
                }
            }
        }
        out
    };
    let table = lists(built, false);
    let after = lists(fin, true);
    let near = |list: &SupportList, p: [f64; 3], band: f64| {
        list.points().iter().any(|q| dist(q.point(), p) <= band)
    };
    let (mut table_points, mut table_edges) = (0usize, 0usize);
    let (mut missing, mut extra_moved, mut extra_new) = (0usize, 0usize, 0usize);
    // misses on a face the passes left with no arcs (an uncut face)
    let mut missing_on_whole = 0usize;
    let mut sides_differ = 0usize;
    let mut examples: Vec<String> = Vec::new();
    let mut edges: Vec<EdgeKey> = table.keys().map(|(key, _)| *key).collect();
    edges.extend(after.keys().map(|(key, _)| *key));
    edges.sort();
    edges.dedup();
    let empty = SupportList::default();
    for key in edges {
        let Some(curve) = incidence.edge(key) else {
            continue;
        };
        let band = curve.band();
        let authority = table.get(&(key, None)).unwrap_or(&empty);
        if !authority.points().is_empty() {
            table_edges += 1;
            table_points += authority.points().len();
        }
        let mut counts = Vec::new();
        for side in curve.sides() {
            let face = (key.leaf, side.face);
            let have = after.get(&(key, Some(face))).unwrap_or(&empty);
            counts.push(have.points().len());
            for q in authority.points() {
                if !near(have, q.point(), band) {
                    missing += 1;
                    let arcs = fin.get(&face).map_or(0, Vec::len);
                    if arcs == 0 {
                        missing_on_whole += 1;
                    }
                    if examples.len() < 6 {
                        examples.push(format!(
                            "missing {key:?} on {face:?} t={:.6} face_arcs={arcs}",
                            q.t()
                        ));
                    }
                }
            }
            for q in have.points() {
                if near(authority, q.point(), band) {
                    continue;
                }
                if near(authority, q.point(), 1.0e3 * band) {
                    extra_moved += 1;
                } else {
                    extra_new += 1;
                    if examples.len() < 6 {
                        examples.push(format!("extra {key:?} on {face:?} t={:.6}", q.t()));
                    }
                }
            }
        }
        if counts.windows(2).any(|w| w[0] != w[1]) {
            sides_differ += 1;
        }
    }
    // the K6 uv rule against the 3D test, on the final points
    let (mut uv_only, mut d3_only, mut both) = (0usize, 0usize, 0usize);
    // d3_only points by their uv distance to the side: <=1e-8, <=1e-6,
    // <=1e-4, <=1e-2, more
    let mut d3_only_uv_gap = [0usize; 5];
    for (face, arcs) in fin {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        for (key, _) in region.edges() {
            let Some(curve) = incidence.edge(*key) else {
                continue;
            };
            let Some(side) = curve.sides().iter().find(|s| s.face == face.1) else {
                continue;
            };
            let band = curve.band();
            for arc in arcs {
                if arc.canonical.len() != arc.points.len() {
                    continue;
                }
                for (uv, p) in arc.points.iter().zip(&arc.canonical) {
                    let uv_on = uv_rule_on_side(*uv, side.uv_lo, side.uv_hi);
                    let d3_on = curve
                        .support_of(*p, band)
                        .is_some_and(|sp| sp.t() > 0.0 && sp.t() < 1.0);
                    match (uv_on, d3_on) {
                        (true, true) => both += 1,
                        (true, false) => uv_only += 1,
                        (false, true) => {
                            d3_only += 1;
                            let gap = super::float_cover::point_segment_gap_uv(
                                *uv, side.uv_lo, side.uv_hi,
                            );
                            let bucket = [1.0e-8, 1.0e-6, 1.0e-4, 1.0e-2]
                                .iter()
                                .position(|limit| gap <= *limit)
                                .unwrap_or(4);
                            d3_only_uv_gap[bucket] += 1;
                        }
                        (false, false) => {}
                    }
                }
            }
        }
    }
    format!(
        "INCIDENCE P2-I6 table_edges={table_edges} table_points={table_points} missing={missing} missing_on_whole={missing_on_whole} extra_moved={extra_moved} extra_new={extra_new} sides_differ={sides_differ} final_on_both={both} uv_only={uv_only} d3_only={d3_only} d3_only_uvgap={} misaligned={misaligned} runs_built={} runs_final={} examples={examples:?}",
        d3_only_uv_gap
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("/"),
        runs[0],
        runs[1],
    )
}

/// The producer of one arc copy, from its origin ordinal (for attribution).
fn producer_of(arc: &super::float_cover::FaceArc) -> usize {
    match arc.origin.map(|(ordinal, _)| ordinal as u64) {
        None => 5,
        Some(o) if o < 0x00c0_0000 => 0, // trace arc / edge chord
        Some(o) if o < 0x00c8_0000 => 1, // coplanar imprint
        Some(o) if o < 0x00d0_0000 => 2, // imprint bow
        Some(o) if o < 0x00f0_0000 => 3, // spikes, point splits
        Some(_) => 4,                    // other serial producers
    }
}

/// Producer names, aligned with [`producer_of`].
const PRODUCER_NAMES: [&str; 6] = ["trace", "imprint", "bow", "spike", "other", "unowned"];

/// P2 shadow, fact I6 over EVERY copy of an authored edge (LOOK_INCIDENCE_SHADOW):
/// [`split_census`] reads E's own faces only; a stretch of E also lies on
/// another leaf's face wherever the leaves touch along it (an imprint chord,
/// an edge chord, a coincident rim), and that copy must carry the same split
/// points. One list per E: every arc point on E, on any face (runs along E
/// and single crossings). A copy is E's own face (span 0..1) or a run of
/// consecutive arc points on E on any face (its t span). A list point inside
/// a copy's span that the copy does not carry is a missing split: the R6
/// shape of gridshell capcut_bare and hypercar brakes (2026-11-23). Decides
/// nothing.
pub(super) fn edge_copy_census(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> String {
    let found = EdgeCopies::collect(incidence, leaves, fin);
    let mut edges_with_foreign = 0usize;
    let (mut foreign_copies, mut own_copies) = (0usize, 0usize);
    let (mut missing_foreign, mut missing_own) = (0usize, 0usize);
    let mut missing_by_producer = [0usize; 7];
    let mut conflicts = 0usize;
    let mut missing_kind = [0usize; 5];
    let mut examples: Vec<String> = Vec::new();
    for (index, list) in &found.copies {
        if !list.iter().any(|c| c.producer != OWN) {
            // only E's own faces carry it: split_census covers that
            continue;
        }
        edges_with_foreign += 1;
        let curve = found.curves[*index];
        let (merged, conflicted) = found.merged(*index);
        conflicts += conflicted;
        for copy in list {
            if copy.producer == OWN {
                own_copies += 1;
            } else {
                foreign_copies += 1;
            }
            for (t, _, id) in found.missing(curve, &merged, copy) {
                if copy.producer == OWN {
                    missing_own += 1;
                } else {
                    missing_foreign += 1;
                }
                missing_by_producer[copy.producer] += 1;
                missing_kind[super::identity_census::id_kind(id)] += 1;
                if examples.len() < 8 {
                    examples.push(format!(
                        "{:?} on {:?} by {} t={t:.6} id={id:#x} span=[{:.4},{:.4}]",
                        curve.key,
                        copy.face,
                        if copy.producer == OWN {
                            "own"
                        } else {
                            PRODUCER_NAMES[copy.producer]
                        },
                        copy.span.0,
                        copy.span.1
                    ));
                }
            }
        }
    }
    format!(
        "INCIDENCE P2-COPIES edges_with_foreign_copies={edges_with_foreign} foreign_copies={foreign_copies} own_copies={own_copies} missing_foreign={missing_foreign} missing_own={missing_own} conflicts={conflicts} missing_kind[seed,arc,spike,triple,other]={missing_kind:?} missing_by[trace,imprint,bow,spike,other,unowned,own]={missing_by_producer:?} examples={examples:?}"
    )
}

/// A spatial index of every built edge curve: cells of 1/64 of the model
/// extent, each edge in every cell its padded sample box touches.
pub(super) struct CurveGrid<'a> {
    curves: Vec<&'a EdgeCurve>,
    cell: f64,
    cells: BTreeMap<[i64; 3], Vec<usize>>,
    boxes: Vec<([f64; 3], [f64; 3])>,
}

impl<'a> CurveGrid<'a> {
    pub(super) fn new(incidence: &'a Incidence, leaves: &[LeafSolid]) -> Self {
        let extent = super::support_audit::model_extent(leaves);
        let cell = (extent / 64.0).max(1.0e-3);
        let curves: Vec<&EdgeCurve> = incidence.edges.values().collect();
        let mut grid = CurveGrid {
            curves,
            cell,
            cells: BTreeMap::new(),
            boxes: Vec::new(),
        };
        for index in 0..grid.curves.len() {
            let curve = grid.curves[index];
            let samples: Vec<[f64; 3]> = (0..=8).map(|k| curve.eval(k as f64 / 8.0)).collect();
            let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
            for p in &samples {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            let pad = 0.01 * dist(curve.lo_point, curve.hi_point) + curve.band();
            let bounds = (
                [lo[0] - pad, lo[1] - pad, lo[2] - pad],
                [hi[0] + pad, hi[1] + pad, hi[2] + pad],
            );
            grid.boxes.push(bounds);
            let (a, b) = (grid.key(bounds.0), grid.key(bounds.1));
            let count = (b[0] - a[0] + 1) * (b[1] - a[1] + 1) * (b[2] - a[2] + 1);
            if !(1..=4096).contains(&count) {
                continue;
            }
            for x in a[0]..=b[0] {
                for y in a[1]..=b[1] {
                    for z in a[2]..=b[2] {
                        grid.cells.entry([x, y, z]).or_default().push(index);
                    }
                }
            }
        }
        grid
    }

    fn key(&self, p: [f64; 3]) -> [i64; 3] {
        [
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
            (p[2] / self.cell).floor() as i64,
        ]
    }

    /// The curve at an index.
    pub(super) fn curve(&self, index: usize) -> &'a EdgeCurve {
        self.curves[index]
    }

    /// Every edge `p` lies on (within the edge's band), with its parameter.
    pub(super) fn on_edges(&self, p: [f64; 3]) -> Vec<(usize, f64)> {
        let mut found = Vec::new();
        let Some(list) = self.cells.get(&self.key(p)) else {
            return found;
        };
        for &index in list {
            let (lo, hi) = self.boxes[index];
            if (0..3).any(|k| p[k] < lo[k] || p[k] > hi[k]) {
                continue;
            }
            let curve = self.curves[index];
            let projection = curve.project(p);
            if projection.gap <= curve.band() {
                found.push((index, projection.t));
            }
        }
        found
    }
}

/// The authored vertices that lie on ANOTHER leaf's boundary: strictly
/// inside one of its edges (within the edge's band, farther than the band
/// from both of its ends: the rule [`EdgeLists::build`] names a foreign
/// vertex by), or on one of its faces (membership's true surface and trim,
/// within the same-point band: a trace seed there is this vertex). Such a
/// vertex is a two-leaf incidence, so its class id must be shared
/// (`identity_table::authored_vertex_classes` promotes it); a singleton id
/// `(leaf << 32) | v` is admitted on its own leaf's faces only (R3 I-ID).
pub(super) fn vertices_on_other_leaves(
    leaves: &[LeafSolid],
) -> std::collections::BTreeSet<(usize, usize)> {
    let clock = std::time::Instant::now();
    let timing = super::diag::on("LOOK_TABLE_TIMING");
    let lap = |what: &str| {
        if timing {
            eprintln!(
                "PROMOTETIME {what} {:.1} ms",
                clock.elapsed().as_secs_f64() * 1e3
            );
        }
    };
    let incidence = Incidence::build(leaves);
    lap("incidence");
    let grid = CurveGrid::new(&incidence, leaves);
    lap("grid");
    let surfaces = super::membership::SurfaceIndex::new(leaves);
    lap("surface_index");
    let mut found = std::collections::BTreeSet::new();
    for (leaf, solid) in leaves.iter().enumerate() {
        if leaf % 16 == 0 {
            lap(&format!("leaf {leaf}"));
        }
        for (vertex, &point) in solid.boundary().vertices().iter().enumerate() {
            let inside_foreign = grid.on_edges(point).into_iter().any(|(index, _)| {
                let curve = grid.curve(index);
                let band = curve.band();
                curve.key.leaf != leaf
                    && dist(point, curve.lo_point) > band
                    && dist(point, curve.hi_point) > band
            });
            let band = SAME_POINT * scale_of(&[point]);
            let on_face = || surfaces.on_other_surface(point, leaf, band);
            if inside_foreign || on_face() {
                found.insert((leaf, vertex));
            }
        }
    }
    found
}

/// The largest distance (mm) between a curved edge and the chord between two
/// consecutive table samples. The tracer's own steps allow ~0.03 mm (0.5 mm
/// steps, 0.5 rad turns); the table is finer and, unlike the trace, the same
/// on every copy of the edge.
pub(super) const SAMPLE_SAG: f64 = 1.0e-3;

/// The first arc ordinal of table samples: `shared_arc_identity(base +
/// edge ordinal, k)`. Below the spike ordinals (0x00d0_0000), above the bow
/// points (0x00c8_0000), so id kind reads "arc".
pub(super) const SAMPLE_ORDINAL_BASE: u64 = 0x00cc_0000;

/// The sample parameters of an edge, strictly inside (0, 1), by bisection
/// until, on every interval, (1) the edge is within [`SAMPLE_SAG`] of its
/// chord (midpoint and quarter points: an S has a straight midpoint) and
/// (2) on every host face the edge's run lies on, the host chart's image of
/// the uv midpoint is within [`SAMPLE_SAG`] of the edge (a straight edge on a
/// curved-sided cap chart bows: gridshell capcut_flat_bare 0.125 mm). One
/// set per edge, the union over its hosts: every copy reads the same points.
fn edge_samples(curve: &EdgeCurve, hosts: &[&FaceRegion]) -> Vec<f64> {
    struct Ctx<'c> {
        curve: &'c EdgeCurve,
        hosts: &'c [&'c FaceRegion],
        uv: BTreeMap<(usize, u64), Option<[f64; 2]>>,
        /// per host, the parameter runs `[c, d]` where the edge lies on it
        runs: Vec<Vec<(f64, f64)>>,
        /// per host, its control-point box padded by the band: a point
        /// outside it is off the host without an inversion (an off-host
        /// inversion never verifies and runs every fallback of `invert`)
        boxes: Vec<([f64; 3], [f64; 3])>,
        /// per host, a 17x17 sample of its chart: the nearest sample is the
        /// starting guess of a probe with no neighbouring guess
        charts: Vec<Vec<([f64; 2], [f64; 3])>>,
    }
    impl Ctx<'_> {
        fn host_uv(&mut self, host: usize, t: f64) -> Option<[f64; 2]> {
            self.host_uv_from(host, t, None)
        }
        /// `host_uv` with a starting guess (a neighbouring parameter's uv).
        fn host_uv_from(
            &mut self,
            host: usize,
            t: f64,
            hint: Option<[f64; 2]>,
        ) -> Option<[f64; 2]> {
            let key = (host, t.to_bits());
            if let Some(uv) = self.uv.get(&key) {
                return *uv;
            }
            let p = self.curve.eval(t);
            let (lo, hi) = self.boxes[host];
            if (0..3).any(|k| p[k] < lo[k] || p[k] > hi[k]) {
                self.uv.insert(key, None);
                return None;
            }
            // "on this host within the band, and where": a hinted Newton
            // search, then one unhinted search, each kept only in the chart's
            // domain and within the band. (The robust `invert` runs every
            // fallback - up to a 33x33 dense sample - whenever its far tighter
            // tolerance is missed, which a point within the band but not to
            // rounding always does: drivetrain m010, 17 s of sampling.)
            use truck_geometry::prelude::SearchNearestParameter;
            let surface = self.hosts[host].surface();
            let target = Point3::new(p[0], p[1], p[2]);
            let band = self.curve.band();
            let accept = |uv: Option<(f64, f64)>| {
                uv.filter(|&(u, v)| {
                    (-1.0e-9..=1.0 + 1.0e-9).contains(&u)
                        && (-1.0e-9..=1.0 + 1.0e-9).contains(&v)
                        && dist(arr(surface.subs(u, v)), p) <= band
                })
                .map(|(u, v)| [u, v])
            };
            let nearest = || {
                self.charts[host]
                    .iter()
                    .min_by(|a, b| dist(a.1, p).total_cmp(&dist(b.1, p)))
                    .map(|sample| sample.0)
            };
            let uv = hint
                .and_then(|h| {
                    accept(surface.search_nearest_parameter(target, Some((h[0], h[1])), 30))
                })
                .or_else(|| {
                    nearest().and_then(|h| {
                        accept(surface.search_nearest_parameter(target, Some((h[0], h[1])), 30))
                    })
                });
            self.uv.insert(key, uv);
            uv
        }
        /// Where the edge lies on `host`, found once: on/off at 65 grid
        /// points, each change of state bisected to the boundary (a host can
        /// cover a small part of a long edge: gridshell capcut_bare 1:6/1:8).
        fn find_runs(&mut self, host: usize) -> Vec<(f64, f64)> {
            const GRID: usize = 64;
            let mut hint = None;
            let on: Vec<bool> = (0..=GRID)
                .map(|k| {
                    let uv = self.host_uv_from(host, k as f64 / GRID as f64, hint);
                    if uv.is_some() {
                        hint = uv;
                    }
                    uv.is_some()
                })
                .collect();
            let boundary = |this: &mut Self, mut inside: f64, mut outside: f64| {
                for _ in 0..20 {
                    let m = 0.5 * (inside + outside);
                    let near = this.uv.get(&(host, inside.to_bits())).copied().flatten();
                    if this.host_uv_from(host, m, near).is_some() {
                        inside = m;
                    } else {
                        outside = m;
                    }
                }
                inside
            };
            let mut runs = Vec::new();
            let mut k = 0;
            while k <= GRID {
                if !on[k] {
                    k += 1;
                    continue;
                }
                let start = k;
                while k < GRID && on[k + 1] {
                    k += 1;
                }
                let t = |i: usize| i as f64 / GRID as f64;
                let c = if start == 0 {
                    0.0
                } else {
                    boundary(self, t(start), t(start - 1))
                };
                let d = if k == GRID {
                    1.0
                } else {
                    boundary(self, t(k), t(k + 1))
                };
                // a run no longer than the band is a contact point (an edge
                // end touching the host), not a run: there is no chord to bow
                // (drivetrain m010: edge 0:0-3 touches 1:40 at its chart pole)
                if dist(self.curve.eval(c), self.curve.eval(d)) > self.curve.band() {
                    runs.push((c, d));
                }
                k += 1;
            }
            runs
        }
        fn bad(&mut self, a: f64, b: f64) -> bool {
            let (pa, pb) = (self.curve.eval(a), self.curve.eval(b));
            let lerp = |f: f64| {
                [
                    pa[0] + f * (pb[0] - pa[0]),
                    pa[1] + f * (pb[1] - pa[1]),
                    pa[2] + f * (pb[2] - pa[2]),
                ]
            };
            let m = 0.5 * (a + b);
            let sag = dist(self.curve.eval(m), lerp(0.5))
                .max(dist(self.curve.eval(0.5 * (a + m)), lerp(0.25)))
                .max(dist(self.curve.eval(0.5 * (m + b)), lerp(0.75)));
            if sag > SAMPLE_SAG {
                return true;
            }
            // each host's chart along the part of [a, b] that lies on it
            for host in 0..self.hosts.len() {
                let overlaps: Vec<(f64, f64)> = self.runs[host]
                    .iter()
                    .map(|&(c, d)| (c.max(a), d.min(b)))
                    .filter(|(c, d)| d > c)
                    .collect();
                for (c, d) in overlaps {
                    let (Some(uc), Some(ud)) = (self.host_uv(host, c), self.host_uv(host, d))
                    else {
                        continue;
                    };
                    // both ends at one chart point (a degenerate side or pole
                    // of the chart): the host's copy of this piece is a point
                    if (uc[0] - ud[0]).abs() <= 1.0e-12 && (uc[1] - ud[1]).abs() <= 1.0e-12 {
                        continue;
                    }
                    let image = arr(self.hosts[host]
                        .surface()
                        .subs(0.5 * (uc[0] + ud[0]), 0.5 * (uc[1] + ud[1])));
                    if dist(image, self.curve.eval(0.5 * (c + d))) > SAMPLE_SAG {
                        if d - c < 1.0e-4 && super::diag::on("LOOK_SAMPLE_TRACE") {
                            eprintln!(
                                "SAMPLECAP edge={:?} host={:?} c={c:.6} d={d:.6} uc={uc:?} ud={ud:?} miss={:.3e} runs={:?}",
                                self.curve.key,
                                self.hosts[host].face(),
                                dist(image, self.curve.eval(0.5 * (c + d))),
                                self.runs[host]
                            );
                        }
                        return true;
                    }
                }
            }
            false
        }
        fn split(&mut self, a: f64, b: f64, depth: u32, out: &mut Vec<f64>) {
            if !self.bad(a, b) {
                return;
            }
            if depth == 0 {
                // still bad at the cap: an edge whose test never passes
                super::witness::event_by("incidence", "sample_cap", 1); // @witness(incidence.sample_cap)
                return;
            }
            let m = 0.5 * (a + b);
            self.split(a, m, depth - 1, out);
            out.push(m);
            self.split(m, b, depth - 1, out);
        }
    }
    let mut ctx = Ctx {
        curve,
        hosts,
        uv: BTreeMap::new(),
        runs: Vec::new(),
        boxes: hosts
            .iter()
            .map(|region| {
                let pad = curve.band();
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                for row in region.surface().control_points() {
                    for c in row {
                        if c.w != 0.0 {
                            let q = [c.x / c.w, c.y / c.w, c.z / c.w];
                            for k in 0..3 {
                                lo[k] = lo[k].min(q[k] - pad);
                                hi[k] = hi[k].max(q[k] + pad);
                            }
                        }
                    }
                }
                (lo, hi)
            })
            .collect(),
        charts: hosts
            .iter()
            .map(|region| {
                const N: usize = 16;
                let mut samples = Vec::with_capacity((N + 1) * (N + 1));
                for i in 0..=N {
                    for j in 0..=N {
                        let uv = [i as f64 / N as f64, j as f64 / N as f64];
                        samples.push((uv, arr(region.surface().subs(uv[0], uv[1]))));
                    }
                }
                samples
            })
            .collect(),
    };
    ctx.runs = (0..hosts.len()).map(|host| ctx.find_runs(host)).collect();
    let mut out = Vec::new();
    ctx.split(0.0, 1.0, 16, &mut out);
    super::witness::event_by("incidence", "edge_samples", out.len() as u64); // @witness(incidence.edge_samples)
    super::witness::event_by("incidence", "edge_sampled", 1); // @witness(incidence.edge_sampled)
    out
}

/// The authored edges some traced arc runs along (fact I2, decided in 3D):
/// on either face of the arc, its first, middle and last points evaluated on
/// that face's exact surface all lie within the band of one of the face's
/// own edge curves. These edges get table samples; the other face of the
/// pair is a host of the run.
pub(super) fn runs_along_edges(
    incidence: &Incidence,
    arcs: &[super::float_trace::TraceArc],
) -> BTreeMap<EdgeKey, std::collections::BTreeSet<(usize, u32)>> {
    let mut out: BTreeMap<EdgeKey, std::collections::BTreeSet<(usize, u32)>> = BTreeMap::new();
    for arc in arcs {
        for (face, points, host) in [
            (arc.pair.0, &arc.left_points, arc.pair.1),
            (arc.pair.1, &arc.right_points, arc.pair.0),
        ] {
            if points.len() < 2 {
                continue;
            }
            let Some(region) = incidence.region(face) else {
                continue;
            };
            let probe: Vec<[f64; 3]> = [0, points.len() / 2, points.len() - 1]
                .iter()
                .map(|&k| arr(region.surface().subs(points[k][0], points[k][1])))
                .collect();
            for (key, _) in region.edges() {
                let Some(curve) = incidence.edge(*key) else {
                    continue;
                };
                if probe.iter().all(|p| curve.project(*p).gap <= curve.band()) {
                    out.entry(*key).or_default().insert(host);
                }
            }
        }
    }
    out
}

/// One named point on an authored edge (I6): its parameter, identity and
/// model point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EdgePoint {
    pub(super) t: f64,
    pub(super) id: u64,
    pub(super) point: [f64; 3],
}

/// The frozen split lists (P2, fact I6): per authored edge, every named
/// point strictly inside it, ordered by `t`, one name per point. Built once
/// per evaluation from the trace seeds and the authored-vertex classes,
/// before any cover pass; every copy of the edge reads it.
#[derive(Clone, Debug, Default)]
pub(super) struct EdgeLists {
    lists: BTreeMap<EdgeKey, Vec<EdgePoint>>,
    /// Points within one edge's band carrying two different names (an
    /// identity the classes left split).
    pub(super) conflicts: usize,
    /// One name per point: each losing name of such a pair, mapped to the
    /// kept (higher-priority) name and its point.
    renames: BTreeMap<u64, (u64, [f64; 3])>,
}

impl EdgeLists {
    /// Builds the lists. `seeds` with their class ids and positions; the
    /// authored-vertex classes with their positions.
    pub(super) fn build(
        incidence: &Incidence,
        leaves: &[LeafSolid],
        seeds: &[super::float_trace::EdgeFaceSeed],
        seed_ids: &BTreeMap<super::float_trace::SeedId, u64>,
        seed_models: &BTreeMap<super::float_trace::SeedId, [f64; 3]>,
        vertex_ids: &BTreeMap<(usize, usize), u64>,
        vertex_points: &BTreeMap<(usize, usize), [f64; 3]>,
        sampled: &BTreeMap<EdgeKey, std::collections::BTreeSet<(usize, u32)>>,
        overlay_nodes: Option<&BTreeMap<(usize, usize, usize), Vec<(u64, [f64; 3])>>>,
    ) -> Self {
        // Name priority at one point (lower first): the overlay's support
        // node (its consumers look points up by that name), an authored-vertex
        // class, a trace seed class, a curve sample (shape, never identity).
        const RANK_OVERLAY: u8 = 0;
        const RANK_VERTEX: u8 = 1;
        const RANK_SEED: u8 = 2;
        const RANK_SAMPLE: u8 = 3;
        let clock = std::time::Instant::now();
        let timing = super::diag::on("LOOK_TABLE_TIMING");
        let lap = |what: &str| {
            if timing {
                eprintln!(
                    "LISTTIME {what} {:.1} ms",
                    clock.elapsed().as_secs_f64() * 1e3
                );
            }
        };
        let grid = CurveGrid::new(incidence, leaves);
        let mut raw: BTreeMap<EdgeKey, Vec<(u8, EdgePoint)>> = BTreeMap::new();
        lap("grid");
        if let Some(nodes) = overlay_nodes {
            for (&(leaf, lo, hi), list) in nodes {
                let key = EdgeKey::new(leaf, lo, hi);
                let Some(curve) = incidence.edge(key) else {
                    continue;
                };
                let band = curve.band();
                for &(id, point) in list {
                    let projection = curve.project(point);
                    if projection.gap > band
                        || dist(point, curve.lo_point) <= band
                        || dist(point, curve.hi_point) <= band
                    {
                        continue;
                    }
                    raw.entry(key).or_default().push((
                        RANK_OVERLAY,
                        EdgePoint {
                            t: projection.t,
                            id,
                            point,
                        },
                    ));
                }
            }
        }
        let mut add =
            |grid: &CurveGrid<'_>, index: usize, t: f64, id: u64, point: [f64; 3], rank: u8| {
                let curve = grid.curve(index);
                let band = curve.band();
                if dist(point, curve.lo_point) <= band || dist(point, curve.hi_point) <= band {
                    return;
                }
                raw.entry(curve.key)
                    .or_default()
                    .push((rank, EdgePoint { t, id, point }));
            };
        lap("overlay_nodes");
        let traced = split_trace_id();
        for seed in seeds {
            let Some(&id) = seed_ids.get(&seed.id) else {
                continue;
            };
            let point = seed_models.get(&seed.id).copied().unwrap_or(seed.model);
            if traced == Some(id) {
                eprintln!(
                    "SPLITTRACE seed {:?} model={point:?} on_edges={:?}",
                    seed.id,
                    grid.on_edges(point)
                        .iter()
                        .map(|(i, t)| (grid.curve(*i).key, *t))
                        .collect::<Vec<_>>()
                );
                for curve in grid.curves.iter() {
                    let (a, b) = (curve.lo_point, curve.hi_point);
                    if dist(a, point).min(dist(b, point)) > 0.05 {
                        continue;
                    }
                    let projection = curve.project(point);
                    eprintln!(
                        "SPLITTRACE   near {:?} straight={} gap={:.3e} t={:.6} band={:.3e} d_lo={:.3e} d_hi={:.3e}",
                        curve.key,
                        curve.is_straight(),
                        projection.gap,
                        projection.t,
                        curve.band(),
                        dist(a, point),
                        dist(b, point)
                    );
                }
            }
            for (index, t) in grid.on_edges(point) {
                add(&grid, index, t, id, point, RANK_SEED);
            }
        }
        lap("seeds");
        for (&(leaf, vertex), &id) in vertex_ids {
            let Some(&point) = vertex_points.get(&(leaf, vertex)) else {
                continue;
            };
            for (index, t) in grid.on_edges(point) {
                // a vertex is an end of its own leaf's edges, never interior
                if grid.curve(index).key.leaf == leaf {
                    continue;
                }
                add(&grid, index, t, id, point, RANK_VERTEX);
            }
        }
        lap("vertices");
        // Curve samples of every edge a traced arc runs along (its copies on
        // other faces need interior points; one set for all of them).
        for (ordinal, (key, host_faces)) in sampled.iter().enumerate() {
            let Some(curve) = incidence.edge(*key) else {
                continue;
            };
            let hosts: Vec<&FaceRegion> = host_faces
                .iter()
                .filter_map(|face| incidence.region(*face))
                .collect();
            let samples = edge_samples(curve, &hosts);
            // LOOK_EDGE_LIST_TRACE (debug only): which edge each sample ordinal is
            if std::env::var_os("LOOK_EDGE_LIST_TRACE").is_some() {
                eprintln!(
                    "EDGELIST ordinal={:#x} key={key:?} straight={} samples={} own_faces={:?} hosts={host_faces:?}",
                    SAMPLE_ORDINAL_BASE + ordinal as u64,
                    curve.is_straight(),
                    samples.len(),
                    curve.sides().iter().map(|side| side.face).collect::<Vec<_>>()
                );
            }
            for (k, t) in samples.into_iter().enumerate() {
                raw.entry(*key).or_default().push((
                    RANK_SAMPLE,
                    EdgePoint {
                        t,
                        id: super::nassemble::shared_arc_identity(
                            SAMPLE_ORDINAL_BASE + ordinal as u64,
                            k as u64 + 1,
                        ),
                        point: curve.eval(t),
                    },
                ));
            }
        }
        lap("samples");
        let mut lists = EdgeLists::default();
        for (key, mut points) in raw {
            let band = incidence.edge(key).map_or(0.0, EdgeCurve::band);
            // the better name first at every point; a sample never names
            // The winner of a collision is global (rank, then the lowest id),
            // never this edge's parameter order: one point pair on two
            // edges of opposite direction otherwise renames a->b on one and
            // b->a on the other, and the chain swaps the names instead of
            // merging them (hypercar suspension_front 0x6c / 0x1e3).
            points.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then(a.1.id.cmp(&b.1.id))
                    .then(a.1.t.total_cmp(&b.1.t))
            });
            let mut merged: Vec<EdgePoint> = Vec::new();
            for (rank, point) in points {
                match merged.iter().find(|q| dist(q.point, point.point) <= band) {
                    Some(q) if q.id == point.id => {}
                    Some(_) if rank == RANK_SAMPLE => {}
                    Some(q) => {
                        lists.conflicts += 1;
                        lists.renames.entry(point.id).or_insert((q.id, q.point));
                    }
                    None => merged.push(point),
                }
            }
            merged.sort_by(|a, b| a.t.total_cmp(&b.t));
            lists.lists.insert(key, merged);
        }
        lists
    }

    /// The kept name and point of `id` (following renames; a name that
    /// was never renamed maps to nothing).
    pub(super) fn renamed(&self, id: u64) -> Option<(u64, [f64; 3])> {
        let mut current = *self.renames.get(&id)?;
        let mut seen = vec![id, current.0];
        while let Some(next) = self.renames.get(&current.0) {
            if seen.contains(&next.0) {
                // a cycle (renames decided outside the lists can still close
                // one): every name on it is one point, named by its lowest id
                let lowest = *seen.iter().min().unwrap_or(&current.0);
                if lowest == id {
                    return None;
                }
                let point = self
                    .renames
                    .values()
                    .find(|winner| winner.0 == lowest)
                    .map_or(current.1, |winner| winner.1);
                return Some((lowest, point));
            }
            current = *next;
            seen.push(current.0);
        }
        Some(current)
    }

    /// Adds renames decided outside the lists (a seed class at a shared
    /// vertex: `identity_table`); an id the lists already rename keeps that.
    pub(super) fn add_renames(&mut self, extra: impl IntoIterator<Item = (u64, (u64, [f64; 3]))>) {
        for (loser, winner) in extra {
            if loser != winner.0 {
                self.renames.entry(loser).or_insert(winner);
            }
        }
    }

    /// Applies the renames to every arc: one name, one point (P2 table mode).
    /// Returns the number of placements renamed.
    pub(super) fn apply_renames(
        &self,
        out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    ) -> usize {
        if self.renames.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for arcs in out.values_mut() {
            for arc in arcs.iter_mut() {
                for k in 0..arc.ids.len() {
                    if let Some((id, point)) = self.renamed(arc.ids[k]) {
                        arc.ids[k] = id;
                        if let Some(c) = arc.canonical.get_mut(k) {
                            *c = point;
                        }
                        count += 1;
                    }
                }
                // a rename can make two neighbours one point
                let mut k = 1;
                while k < arc.ids.len() {
                    if arc.ids[k] == arc.ids[k - 1] && arc.ids.len() > 2 {
                        arc.ids.remove(k);
                        if k < arc.points.len() {
                            arc.points.remove(k);
                        }
                        if k < arc.canonical.len() {
                            arc.canonical.remove(k);
                        }
                    } else {
                        k += 1;
                    }
                }
            }
        }
        count
    }

    /// The named points strictly inside one edge, ordered by `t`.
    pub(super) fn points(&self, key: EdgeKey) -> &[EdgePoint] {
        self.lists.get(&key).map_or(&[], Vec::as_slice)
    }

    /// Every edge with a nonempty list.
    pub(super) fn edges(&self) -> impl Iterator<Item = (&EdgeKey, &Vec<EdgePoint>)> {
        self.lists.iter()
    }
}

/// Step-1 check of the frozen lists (LOOK_INCIDENCE_SHADOW): the points the
/// final arcs put strictly inside each authored edge, against the table.
/// `table_missing`: final points no table entry names (a source the table
/// lacks), by id kind; `table_unused`: table points no face carries;
/// `renamed`: a final point at a table point under another id.
pub(super) fn edge_list_census(
    lists: &EdgeLists,
    incidence: &Incidence,
    leaves: &[LeafSolid],
    fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> String {
    let found = EdgeCopies::collect(incidence, leaves, fin);
    let mut missing_kind = [0usize; 5];
    let (mut renamed, mut unused, mut table_points, mut final_points) =
        (0usize, 0usize, 0usize, 0usize);
    let mut examples: Vec<String> = Vec::new();
    let mut seen: std::collections::BTreeSet<EdgeKey> = std::collections::BTreeSet::new();
    for (index, raw) in &found.lists {
        let curve = found.curves[*index];
        let band = curve.band();
        seen.insert(curve.key);
        let table = lists.points(curve.key);
        let mut merged: Vec<(f64, [f64; 3], u64)> = Vec::new();
        for &(t, p, id) in raw {
            if dist(p, curve.lo_point) <= band || dist(p, curve.hi_point) <= band {
                continue;
            }
            if !merged.iter().any(|q| dist(q.1, p) <= band) {
                merged.push((t, p, id));
            }
        }
        final_points += merged.len();
        for (t, p, id) in &merged {
            match table.iter().find(|q| dist(q.point, *p) <= band) {
                Some(q) if q.id == *id => {}
                Some(_) => renamed += 1,
                None => {
                    let kind = super::identity_census::id_kind(*id);
                    missing_kind[kind] += 1;
                    if examples.len() < 8 && kind != 1 {
                        examples.push(format!("missing {:?} t={t:.6} id={id:#x}", curve.key));
                    }
                }
            }
        }
        for q in table {
            table_points += 1;
            if !merged.iter().any(|m| dist(m.1, q.point) <= band) {
                unused += 1;
            }
        }
    }
    for (key, points) in lists.edges() {
        if !seen.contains(key) {
            table_points += points.len();
            unused += points.len();
        }
    }
    format!(
        "INCIDENCE P2-TABLE table_points={table_points} final_points={final_points} table_missing_kind[seed,arc,spike,triple,other]={missing_kind:?} renamed={renamed} table_unused={unused} conflicts={} examples={examples:?}",
        lists.conflicts
    )
}

/// The producer index of an edge's own face (the whole edge is its border).
const OWN: usize = 6;

/// One copy of an authored edge: E's own face (span 0..1, `at` None) or a
/// run of consecutive arc points on E on another face (`at` = arc index and
/// the run's first and last point index).
#[derive(Clone, Debug)]
struct EdgeCopy {
    face: (usize, u32),
    span: (f64, f64),
    carried: Vec<[f64; 3]>,
    producer: usize,
    at: Option<(usize, usize, usize)>,
}

/// Every copy of every authored edge in a set of face arcs, and every arc
/// point on each edge (the edge's list before merging).
struct EdgeCopies<'a> {
    curves: Vec<&'a EdgeCurve>,
    lists: BTreeMap<usize, Vec<(f64, [f64; 3], u64)>>,
    copies: BTreeMap<usize, Vec<EdgeCopy>>,
}

impl<'a> EdgeCopies<'a> {
    fn collect(
        incidence: &'a Incidence,
        leaves: &[LeafSolid],
        fin: &BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
    ) -> Self {
        let grid = CurveGrid::new(incidence, leaves);
        let curves: Vec<&EdgeCurve> = grid.curves.clone();
        let on_edges = |p: [f64; 3]| -> Vec<(usize, f64)> { grid.on_edges(p) };
        let is_own = |index: usize, face: (usize, u32)| {
            let curve: &EdgeCurve = curves[index];
            curve.key.leaf == face.0 && curve.sides().iter().any(|side| side.face == face.1)
        };
        let mut lists: BTreeMap<usize, Vec<(f64, [f64; 3], u64)>> = BTreeMap::new();
        let mut copies: BTreeMap<usize, Vec<EdgeCopy>> = BTreeMap::new();
        let mut own: BTreeMap<(usize, (usize, u32)), Vec<[f64; 3]>> = BTreeMap::new();
        for (face, arcs) in fin {
            for (arc_index, arc) in arcs.iter().enumerate() {
                let n = arc.ids.len().min(arc.canonical.len());
                // A spike tip (ordinal from 0x00d0_0000: the inward point of a
                // border split, 1e-6 in uv) lies within the band of the
                // border but is a drawing aid, not a split point.
                let hits: Vec<Vec<(usize, f64)>> = (0..n)
                    .map(|k| {
                        if super::identity_census::id_kind(arc.ids[k]) == 2 {
                            Vec::new()
                        } else {
                            on_edges(arc.canonical[k])
                        }
                    })
                    .collect();
                for k in 0..n {
                    for &(index, t) in &hits[k] {
                        if t > 0.0 && t < 1.0 {
                            lists
                                .entry(index)
                                .or_default()
                                .push((t, arc.canonical[k], arc.ids[k]));
                        }
                        if is_own(index, *face) {
                            own.entry((index, *face))
                                .or_default()
                                .push(arc.canonical[k]);
                        }
                    }
                }
                // runs: consecutive points on the same edge
                for k in 0..n.saturating_sub(1) {
                    for &(index, t0) in &hits[k] {
                        if !hits[k + 1].iter().any(|(i, _)| *i == index) {
                            continue;
                        }
                        // a run starts here only if the previous point is off E
                        if k > 0 && hits[k - 1].iter().any(|(i, _)| *i == index) {
                            continue;
                        }
                        if is_own(index, *face) {
                            // E's own faces are counted whole below
                            continue;
                        }
                        let mut end = k + 1;
                        while end + 1 < n && hits[end + 1].iter().any(|(i, _)| *i == index) {
                            end += 1;
                        }
                        let t1 = hits[end]
                            .iter()
                            .find(|(i, _)| *i == index)
                            .map_or(t0, |(_, t)| *t);
                        copies.entry(index).or_default().push(EdgeCopy {
                            face: *face,
                            span: (t0.min(t1), t0.max(t1)),
                            carried: arc.canonical[k..=end].to_vec(),
                            producer: producer_of(arc),
                            at: Some((arc_index, k, end)),
                        });
                    }
                }
            }
        }
        for ((index, face), points) in own {
            copies.entry(index).or_default().push(EdgeCopy {
                face,
                span: (0.0, 1.0),
                carried: points,
                producer: OWN,
                at: None,
            });
        }
        EdgeCopies {
            curves,
            lists,
            copies,
        }
    }

    /// The edge's list merged by the edge's band, sorted by t, and the number
    /// of merged points that carried two different ids (two names for one
    /// point: an identity question, never resolved here; those are left out).
    fn merged(&self, index: usize) -> (Vec<(f64, [f64; 3], u64)>, usize) {
        let band = self.curves[index].band();
        let mut merged: Vec<(f64, [f64; 3], u64, bool)> = Vec::new();
        for &(t, p, id) in self.lists.get(&index).into_iter().flatten() {
            match merged.iter_mut().find(|q| dist(q.1, p) <= band) {
                Some(q) => {
                    if q.2 != id {
                        q.3 = true;
                    }
                }
                None => merged.push((t, p, id, false)),
            }
        }
        let conflicts = merged.iter().filter(|q| q.3).count();
        let mut out: Vec<(f64, [f64; 3], u64)> = merged
            .into_iter()
            .filter(|q| !q.3)
            .map(|q| (q.0, q.1, q.2))
            .collect();
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        (out, conflicts)
    }

    /// The list points strictly inside a copy's span (by the band in 3D)
    /// that the copy does not carry.
    fn missing(
        &self,
        curve: &EdgeCurve,
        merged: &[(f64, [f64; 3], u64)],
        copy: &EdgeCopy,
    ) -> Vec<(f64, [f64; 3], u64)> {
        let band = curve.band();
        let (t0, t1) = copy.span;
        let (e0, e1) = (curve.eval(t0), curve.eval(t1));
        merged
            .iter()
            .filter(|(t, p, _)| {
                *t > t0
                    && *t < t1
                    && dist(*p, e0) > band
                    && dist(*p, e1) > band
                    && !copy.carried.iter().any(|q| dist(*q, *p) <= band)
            })
            .copied()
            .collect()
    }
}

/// LOOK_SPLIT_TRACE=<hex id> (diagnostic only): the id whose edge-list
/// membership and own-face split decisions are printed.
fn split_trace_id() -> Option<u64> {
    let raw = std::env::var("LOOK_SPLIT_TRACE").ok()?;
    u64::from_str_radix(raw.trim_start_matches("0x"), 16).ok()
}

/// One point, one name (P2), for arc ends: an arc END lying within the band
/// of a named point of an edge list of its own face, on that edge, takes
/// the list's name and point, on every face that carries it. The table
/// names list points (vertices, seeds, overlay nodes, samples) but not the
/// ends the trace gave arcs; an end that started 6e-4 mm from a seed under
/// its own arc-point name split one face's edge at the seed and the
/// neighbour's at the arc point (hypercar suspension_rear, leaf 3 faces
/// 5/6: seed 0xecb vs arc point 0x5000_21c3_000001). An end within the band
/// of two different list points is ambiguous and keeps its name (counted).
/// Returns (ends renamed, ambiguous ends).
pub(super) fn join_arc_ends_to_lists(
    incidence: &Incidence,
    lists: &EdgeLists,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    let listed: std::collections::BTreeSet<u64> = lists
        .edges()
        .flat_map(|(_, points)| points.iter().map(|q| q.id))
        .collect();
    let mut map: BTreeMap<u64, Option<(u64, [f64; 3])>> = BTreeMap::new();
    for (face, arcs) in out.iter() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        for arc in arcs {
            if arc.ids.len() < 2 || arc.canonical.len() != arc.ids.len() {
                continue;
            }
            for k in [0, arc.ids.len() - 1] {
                let (id, at) = (arc.ids[k], arc.canonical[k]);
                if listed.contains(&id) || super::identity_census::id_kind(id) == 2 {
                    continue;
                }
                for (key, _) in region.edges() {
                    let (Some(curve), points) = (incidence.edge(*key), lists.points(*key)) else {
                        continue;
                    };
                    let band = curve.band();
                    if curve.project(at).gap > band {
                        continue;
                    }
                    for q in points.iter().filter(|q| dist(q.point, at) <= band) {
                        match map.get(&id) {
                            None => {
                                map.insert(id, Some((q.id, q.point)));
                            }
                            Some(Some((other, _))) if *other != q.id => {
                                map.insert(id, None);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    let ambiguous = map.values().filter(|v| v.is_none()).count();
    let mut renamed = 0usize;
    for arcs in out.values_mut() {
        for arc in arcs.iter_mut() {
            for k in 0..arc.ids.len() {
                if let Some(Some((id, point))) = map.get(&arc.ids[k]) {
                    arc.ids[k] = *id;
                    if let Some(c) = arc.canonical.get_mut(k) {
                        *c = *point;
                    }
                    renamed += 1;
                }
            }
        }
    }
    (renamed, ambiguous)
}

/// P2 step 3, the one own-face splitter (table mode): every
/// point of an edge's frozen list that some arc in the cover uses splits the
/// edge on each of its own faces that does not carry it yet, as a border
/// spike at the edge's exact side uv (the same parameter on every face of the
/// edge). Replaces the edge-point spikes, `share_edge_splits`,
/// `cross_leaf_edge_splits` and `overlay_border_splits`, which each split
/// own faces from their own list. Returns (added, unplaced).
pub(super) fn split_own_faces(
    incidence: &Incidence,
    lists: &EdgeLists,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    let is_tip = |id: u64| super::identity_census::id_kind(id) == 2;
    let used: std::collections::BTreeSet<u64> = out
        .values()
        .flatten()
        .flat_map(|arc| arc.ids.iter().copied())
        .filter(|id| !is_tip(*id))
        .collect();
    // Three phases, in this order: (1) place every carried list point at
    // its edge uv, (2) drop the arcs that then lie on their own face's
    // border, (3) spike every face of the edge that no longer carries the
    // point. Deciding "carries" before the drop leaves a face whose only
    // carrier was a border arc split nowhere (hypercar details face 2:258,
    // seed 0xd5; suspension_front face 13:301).
    let mut placed = 0usize;
    for (key, points) in lists.edges() {
        let Some(curve) = incidence.edge(*key) else {
            continue;
        };
        let band = curve.band();
        for q in points.iter().filter(|q| used.contains(&q.id)) {
            for side in curve.sides() {
                let face = (key.leaf, side.face);
                // The list places q ON this edge, so every face of the edge
                // that carries q carries it at the edge's own uv: an arc
                // point named q lying within the band of the edge but off it
                // in uv (corner m002 leaf 7: shared vertex 0x244 2.6e-4 off
                // edge 56-57, an arc end on face 26, a spike on face 27)
                // would leave one face split at q and its partner not.
                if let (Some(arcs), Some(region)) = (out.get_mut(&face), incidence.region(face)) {
                    placed += place_on_edge(arcs, q.id, side.uv(q.t), q.point, region, band);
                }
            }
        }
    }
    super::witness::event_by("incidence", "list_point_placed", placed as u64); // @witness(incidence.list_point_placed)
    let dropped = drop_border_arcs(incidence, out);
    super::witness::event_by("incidence", "border_arc_dropped", dropped as u64); // @witness(incidence.border_arc_dropped)
    let mut spikes: Vec<((usize, u32), super::float_cover::FaceArc)> = Vec::new();
    let mut unplaced = 0usize;
    let traced = split_trace_id();
    if let Some(id) = traced {
        for (key, points) in lists.edges() {
            if let Some(q) = points.iter().find(|q| q.id == id) {
                eprintln!(
                    "SPLITTRACE list edge={key:?} t={:.9} used={} sides={:?}",
                    q.t,
                    used.contains(&id),
                    incidence.edge(*key).map(|c| c
                        .sides()
                        .iter()
                        .map(|s| s.face)
                        .collect::<Vec<_>>())
                );
            }
        }
    }
    for (key, points) in lists.edges() {
        let Some(curve) = incidence.edge(*key) else {
            continue;
        };
        for q in points.iter().filter(|q| used.contains(&q.id)) {
            for side in curve.sides() {
                let face = (key.leaf, side.face);
                // Carried AT THIS EDGE: the face names q at the edge's own uv
                // (an arc point placed there in phase 1, or a spike). A face
                // that carries q only on another of its edges still needs the
                // split here: a point within the band of two edges of a
                // sub-band sliver (chassis leaf 4 face 1195, seed 0x329 2.8e-3
                // from vertex d, on edges e-d and f-d) splits both, and the
                // sub-band tip between them is a zero-area slit the cover drops.
                let at = side.uv(q.t);
                let here = |uv: &[f64; 2]| {
                    (uv[0] - at[0]).abs() <= 1.0e-9 && (uv[1] - at[1]).abs() <= 1.0e-9
                };
                let carries = out.get(&face).is_some_and(|arcs| {
                    arcs.iter().any(|arc| {
                        arc.ids
                            .iter()
                            .zip(&arc.points)
                            .any(|(id, uv)| *id == q.id && here(uv))
                    })
                }) || spikes
                    .iter()
                    .any(|(f, arc)| *f == face && arc.ids[0] == q.id && here(&arc.points[0]));
                if traced == Some(q.id) {
                    eprintln!("SPLITTRACE decide edge={key:?} face={face:?} carries={carries}");
                }
                if carries {
                    continue;
                }
                let Some(region) = incidence.region(face) else {
                    unplaced += 1;
                    continue;
                };
                let uv = side.uv(q.t);
                let corners = region.corners_uv();
                // The spike steps off the side along its own normal, by at
                // most a quarter of the gap to the face's nearest other side,
                // on the side whose tip lies inside the trim: a fixed 1e-6
                // toward the corner centroid lands outside a sub-band sliver
                // (chassis face 1195 near vertex d) and the arrangement drops
                // the spike, leaving the edge unsplit on that face.
                let (a, b) = (side.uv(0.0), side.uv(1.0));
                let (sx, sy) = (b[0] - a[0], b[1] - a[1]);
                let length = (sx * sx + sy * sy).sqrt();
                if !(length > 0.0) {
                    unplaced += 1;
                    continue;
                }
                let normal = [-sy / length, sx / length];
                let gap = (0..corners.len())
                    .map(|k| {
                        super::float_cover::point_segment_gap_uv(
                            uv,
                            corners[k],
                            corners[(k + 1) % corners.len()],
                        )
                    })
                    .filter(|g| *g > 1.0e-15)
                    .fold(f64::INFINITY, f64::min);
                let step = 1.0e-6f64.min(0.25 * gap);
                let candidates = [
                    [uv[0] + step * normal[0], uv[1] + step * normal[1]],
                    [uv[0] - step * normal[0], uv[1] - step * normal[1]],
                ];
                let Some(inward) = candidates
                    .into_iter()
                    .find(|p| step > 0.0 && uv_in_polygon(corners, *p))
                else {
                    unplaced += 1;
                    continue;
                };
                let tip = arr(region.surface().subs(inward[0], inward[1]));
                let serial = spikes.len() as u64 + 1;
                spikes.push((
                    face,
                    super::float_cover::FaceArc {
                        points: vec![uv, inward],
                        ids: vec![
                            q.id,
                            super::nassemble::shared_arc_identity(0x00eb_0000 + serial, 0),
                        ],
                        canonical: vec![q.point, tip],
                        partner: None,
                        origin: None,
                        also: Vec::new(),
                    },
                ));
            }
        }
    }
    let added = spikes.len();
    for (face, arc) in spikes {
        out.entry(face).or_default().push(arc);
    }
    (added, unplaced)
}

/// Drops every arc of a face that lies, point for point, within the band of
/// one of that face's own authored edges: it splits nothing there (the edge
/// already bounds the face, split at the same list points on both its
/// faces), and kept as an interior arc it encloses a zero-area sliver with
/// the edge (suspension_rear m000 face 0:376: trace arc 0x29-0x81 along the
/// edge to face 0:433, the cell used three times). The arc's copy on the
/// other leaf's face is a real split there and stays. Spikes (a tip id) are
/// never dropped. Returns the number of arcs dropped.
fn drop_border_arcs(
    incidence: &Incidence,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> usize {
    let is_tip = |id: u64| super::identity_census::id_kind(id) == 2;
    let mut dropped = 0;
    for (face, arcs) in out.iter_mut() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        let curves: Vec<&EdgeCurve> = region
            .edges()
            .iter()
            .filter_map(|(key, _)| incidence.edge(*key))
            .collect();
        if curves.is_empty() {
            continue;
        }
        let on = |curve: &EdgeCurve, p: [f64; 3]| curve.project(p).gap <= curve.band();
        let before = arcs.len();
        arcs.retain(|arc| {
            if arc.canonical.len() < 2 || arc.ids.iter().any(|id| is_tip(*id)) {
                return true;
            }
            let (first, last) = (arc.canonical[0], arc.canonical[arc.canonical.len() - 1]);
            !curves.iter().any(|curve| {
                // every point and every chord midpoint: a chord across a
                // curved edge has its ends on the edge but not its middle
                on(curve, first)
                    && on(curve, last)
                    && arc.canonical.iter().all(|p| on(curve, *p))
                    && arc.canonical.windows(2).all(|w| {
                        // a polyline along a curved edge sags between its points
                        // (0.5 mm trace steps on r = 50: 6e-4 mm, over the
                        // band): the table's own chord tolerance applies
                        let mid = [
                            (w[0][0] + w[1][0]) / 2.0,
                            (w[0][1] + w[1][1]) / 2.0,
                            (w[0][2] + w[1][2]) / 2.0,
                        ];
                        curve.project(mid).gap <= curve.band().max(SAMPLE_SAG)
                    })
            })
        });
        dropped += before - arcs.len();
    }
    dropped
}

/// Moves every arc point named `id` on one face onto the edge position `uv`
/// (3D `point`) when it is the same place: within `band` of the edge point in
/// 3D and nearer than a quarter of the face's uv diagonal (so the twin of a
/// seam vertex, the same 3D point at the other side of the chart, stays).
/// Returns the number of points moved.
fn place_on_edge(
    arcs: &mut [super::float_cover::FaceArc],
    id: u64,
    uv: [f64; 2],
    point: [f64; 3],
    region: &FaceRegion,
    band: f64,
) -> usize {
    let corners = region.corners_uv();
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for c in corners {
        for k in 0..2 {
            lo[k] = lo[k].min(c[k]);
            hi[k] = hi[k].max(c[k]);
        }
    }
    let diag = ((hi[0] - lo[0]).powi(2) + (hi[1] - lo[1]).powi(2)).sqrt();
    if !(diag > 0.0) {
        return 0;
    }
    let mut moved = 0;
    for arc in arcs.iter_mut() {
        for k in 0..arc.ids.len() {
            if arc.ids[k] != id || arc.points[k] == uv {
                continue;
            }
            let at = arc.points[k];
            let gap = ((at[0] - uv[0]).powi(2) + (at[1] - uv[1]).powi(2)).sqrt();
            if gap > 0.25 * diag || dist(arr(region.surface().subs(at[0], at[1])), point) > band {
                continue;
            }
            arc.points[k] = uv;
            arc.canonical[k] = point;
            moved += 1;
        }
    }
    moved
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    reason = "unit tests: a failed expectation is the test failure"
)]
mod tests {
    use super::*;
    use truck_geometry::prelude::{BSplineSurface, KnotVec};

    /// The exact quarter-cylinder band: u around (rational quadratic quarter
    /// circle of radius r in the y-z plane), v along x in [0, len].
    fn quarter_band(r: f64, len: f64) -> NurbsSurface<Vector4> {
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let ring = [
            [0.0, r, 0.0, 1.0],
            [0.0, r * w, r * w, w],
            [0.0, 0.0, r, 1.0],
        ];
        let control: Vec<Vec<Vector4>> = ring
            .iter()
            .map(|c| {
                vec![
                    Vector4::new(c[0], c[1], c[2], c[3]),
                    Vector4::new(len * c[3], c[1], c[2], c[3]),
                ]
            })
            .collect();
        NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            control,
        ))
    }

    fn arc_curve(r: f64) -> (NurbsSurface<Vector4>, impl Fn(f64) -> [f64; 3]) {
        let surface = quarter_band(r, 10.0);
        let s = surface.clone();
        // the v = 0 side: the quarter circle in x = 0
        let eval = move |t: f64| arr(s.subs(t, 0.0));
        (surface, eval)
    }

    #[test]
    fn vertices_on_another_leafs_face_are_promoted_and_only_those() {
        // box 1 stands on box 0's top face: its four bottom corners lie on
        // that face (inside its trim), nothing of box 0 touches box 1
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            stacked_box(1, [0.25, 0.25, 1.0], [0.75, 0.75, 2.0]),
        ];
        let found = vertices_on_other_leaves(&leaves);
        let expected: std::collections::BTreeSet<(usize, usize)> = (0..4).map(|v| (1, v)).collect();
        assert_eq!(found, expected);
    }

    fn stacked_box(leaf: usize, lo: [f64; 3], hi: [f64; 3]) -> LeafSolid {
        use super::super::nary::{CarrierClass, LeafBoundary};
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

    /// The copy census can fail: box 1 stands on box 0's top face, so box 1's
    /// bottom edge 0-1 ((2,2,10)-(8,2,10)) has a foreign copy on face 0:1.
    /// Box 1's own side face 2 carries a split at x = 3.5; the host copy
    /// that skips it is one missing foreign split, the one that carries it
    /// is none.
    #[test]
    fn copy_census_counts_a_split_missing_on_a_foreign_copy() {
        use super::super::float_cover::FaceArc;
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
            stacked_box(1, [2.0, 2.0, 10.0], [8.0, 8.0, 20.0]),
        ];
        let incidence = Incidence::build(&leaves);
        assert!(incidence.edge(EdgeKey::new(1, 0, 1)).is_some());
        let (a, x, b) = (
            0x4000_0000_0000_0001u64,
            0x4000_0000_0000_0002,
            0x4000_0000_0000_0003,
        );
        let host = |carry: bool| {
            let mut points = vec![[2.0, 2.0, 10.0]];
            let mut ids = vec![a];
            if carry {
                points.push([3.5, 2.0, 10.0]);
                ids.push(x);
            }
            points.push([8.0, 2.0, 10.0]);
            ids.push(b);
            FaceArc {
                points: points.iter().map(|p| [p[0] / 10.0, p[1] / 10.0]).collect(),
                ids,
                canonical: points,
                origin: Some((7, (1, 0))),
                ..FaceArc::default()
            }
        };
        let spike = FaceArc {
            points: vec![[0.25, 0.0], [0.25, 1.0e-6]],
            ids: vec![x, 0x5000_00d0_0000_0001],
            canonical: vec![[3.5, 2.0, 10.0], [3.5, 2.0 + 1.0e-3, 10.0]],
            ..FaceArc::default()
        };
        for (carry, expected) in [(false, "missing_foreign=1 "), (true, "missing_foreign=0 ")] {
            let mut fin: BTreeMap<(usize, u32), Vec<FaceArc>> = BTreeMap::new();
            fin.entry((0, 1)).or_default().push(host(carry));
            fin.entry((1, 2)).or_default().push(spike.clone());
            let line = edge_copy_census(&incidence, &leaves, &fin);
            assert!(line.contains(expected), "carry={carry}: {line}");
        }
    }

    /// The frozen list names a foreign authored vertex inside an edge: box
    /// 1's corner (5, 0, 10) lies inside box 0's top edge (0,0,10)-(10,0,10)
    /// (vertices 4-5), at t = 0.5, under the vertex's class id.
    #[test]
    fn a_rename_cycle_merges_to_the_lowest_id_instead_of_swapping() {
        let mut lists = EdgeLists::default();
        let (a, b) = (0x4000_0000_0000_006c_u64, 0x4000_0000_0000_01e3_u64);
        lists.renames.insert(b, (a, [0.0; 3]));
        lists.renames.insert(a, (b, [1.0; 3]));
        assert_eq!(lists.renamed(a), None, "the lowest id keeps its name");
        assert_eq!(lists.renamed(b).map(|r| r.0), Some(a));
        assert_eq!(lists.renamed(b).map(|r| r.1), Some([0.0; 3]));
    }

    #[test]
    fn edge_lists_name_a_foreign_vertex_inside_an_edge() {
        let leaves = vec![
            stacked_box(0, [0.0, 0.0, 0.0], [10.0, 10.0, 10.0]),
            stacked_box(1, [5.0, 0.0, 10.0], [15.0, 10.0, 20.0]),
        ];
        let incidence = Incidence::build(&leaves);
        let (vertex_ids, vertex_points) =
            super::super::identity_table::authored_vertex_classes(&leaves);
        let lists = EdgeLists::build(
            &incidence,
            &leaves,
            &[],
            &BTreeMap::new(),
            &BTreeMap::new(),
            &vertex_ids,
            &vertex_points,
            &BTreeMap::new(),
            None,
        );
        let top = lists.points(EdgeKey::new(0, 4, 5));
        assert_eq!(top.len(), 1, "{top:?}");
        assert!((top[0].t - 0.5).abs() < 1.0e-12);
        assert_eq!(top[0].id, vertex_ids[&(1, 0)]);
        // and symmetrically box 0's corner (10, 0, 10) inside box 1's bottom
        // edge (5,0,10)-(15,0,10); box 1's own corner never lists on it
        let bottom = lists.points(EdgeKey::new(1, 0, 1));
        assert_eq!(bottom.len(), 1, "{bottom:?}");
        assert_eq!(bottom[0].id, vertex_ids[&(0, 5)]);
        assert_eq!(lists.conflicts, 0);
    }

    #[test]
    fn project_matches_analytic_circle() {
        let r = 50.0;
        let (surface, eval) = arc_curve(r);
        for k in 1..40 {
            let angle = std::f64::consts::FRAC_PI_2 * k as f64 / 40.0;
            for radial in [0.0, 1.0e-3, 0.7, -3.0] {
                let rr = r + radial;
                let p = [0.0, rr * angle.cos(), rr * angle.sin()];
                let projection = project_on_side(&surface, [0.0, 0.0], [1.0, 0.0], p, &eval);
                // the nearest point of a circle is radial: gap = |radial|
                assert!(
                    (projection.gap - radial.abs()).abs() < 1.0e-9,
                    "angle {angle} radial {radial}: gap {} want {}",
                    projection.gap,
                    radial.abs()
                );
                let q = projection.point;
                let q_angle = q[2].atan2(q[1]);
                assert!(
                    (q_angle - angle).abs() < 1.0e-9,
                    "angle {angle} got {q_angle}"
                );
            }
        }
    }

    #[test]
    fn project_is_not_worse_than_side_param() {
        let r = 1000.0; // hypercar scale: side_param's golden section is flat here
        let (surface, eval) = arc_curve(r);
        let mut worst_new = 0.0f64;
        let mut worst_old = 0.0f64;
        for k in 1..200 {
            let angle = std::f64::consts::FRAC_PI_2 * k as f64 / 200.0;
            let p = [0.0, r * angle.cos(), r * angle.sin()];
            let projection = project_on_side(&surface, [0.0, 0.0], [1.0, 0.0], p, &eval);
            let (_, old) =
                crate::boolean::float_cover::side_param(&surface, [0.0, 0.0], [1.0, 0.0], p);
            worst_new = worst_new.max(projection.gap);
            worst_old = worst_old.max(old);
            assert!(projection.gap <= old + 1.0e-12);
        }
        assert!(worst_new < 1.0e-9, "on-curve projection gap {worst_new}");
        eprintln!("on-curve worst: new {worst_new:.3e} side_param {worst_old:.3e}");
    }

    #[test]
    fn ends_clamp_and_beyond() {
        let (surface, eval) = arc_curve(50.0);
        // beyond the lo end (angle < 0): the nearest point is the end itself
        let p = [0.0, 50.0, -10.0];
        let projection = project_on_side(&surface, [0.0, 0.0], [1.0, 0.0], p, &eval);
        assert_eq!(projection.t, 0.0);
        assert!((projection.gap - 10.0).abs() < 1.0e-12);
    }

    #[test]
    fn nonuniform_line_is_not_a_chord() {
        // a straight degree-2 edge whose middle control point is 1e-3 mm off
        // centre: geometrically a line, but its parameter is not the chord
        // ratio (5e-4 mm at t = 0.5, inside the old 1e-6-of-scale band)
        let (lo, hi) = ([0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]);
        let mid = 500.001;
        let curve = |t: f64| [2.0 * t * (1.0 - t) * mid + t * t * 1000.0, 0.0, 0.0];
        let scale = scale_of(&[lo, hi]);
        assert!(!is_chord(curve, lo, hi, scale));
        assert!(dist(curve(0.5), [500.0, 0.0, 0.0]) < SAME_POINT * scale);
        let uniform = |t: f64| [1000.0 * t, 0.0, 0.0];
        assert!(is_chord(uniform, lo, hi, scale));
    }

    #[test]
    fn polygon_contains_boundary() {
        let square = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert!(uv_in_polygon(&square, [0.5, 0.5]));
        assert!(uv_in_polygon(&square, [1.0, 0.5]));
        assert!(uv_in_polygon(&square, [0.0, 0.0]));
        assert!(!uv_in_polygon(&square, [1.0 + 1.0e-9, 0.5]));
        let triangle = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        assert!(!uv_in_polygon(&triangle, [0.6, 0.6]));
        assert!(uv_in_polygon(&triangle, [0.5, 0.5]));
    }

    #[test]
    fn support_list_merges_and_orders() {
        let key = EdgeKey::new(0, 3, 1);
        assert_eq!((key.lo, key.hi), (1, 3));
        let mk = |t: f64, x: f64| SupportPoint {
            support: Support::Edge(key),
            t,
            point: [x, 0.0, 0.0],
            grade: P2Grade::FloatDecided,
        };
        let mut list = SupportList::default();
        list.insert(mk(0.5, 5.0), 1.0e-6);
        list.insert(mk(0.2, 2.0), 1.0e-6);
        assert_eq!(list.insert(mk(0.5000001, 5.0 + 1.0e-7), 1.0e-6), 1);
        list.insert(mk(0.9, 9.0), 1.0e-6);
        let ts: Vec<f64> = list.points().iter().map(|p| p.t()).collect();
        assert_eq!(ts, vec![0.2, 0.5, 0.9]);
    }
}
