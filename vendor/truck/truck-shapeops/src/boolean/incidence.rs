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

/// What [`place_on_edges`] did, for the witness line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PlaceReport {
    /// Points whose uv was set onto an edge side.
    pub(super) moved: usize,
    /// Placed points that were arc ends.
    pub(super) ends: usize,
    /// Placed points inside along-edge runs.
    pub(super) run_points: usize,
    /// Interior points within band of an edge but with no on-edge neighbour:
    /// a near miss is not an incidence; left in place.
    pub(super) isolated: usize,
    /// Points within band of two or more edges: left in place.
    pub(super) ambiguous: usize,
    /// Runs whose edge parameter is not monotone along the arc: left in place.
    pub(super) nonmonotone_runs: usize,
    /// Candidates whose face residual |S(uv_new) - p| exceeded the band.
    pub(super) residual_rejected: usize,
    /// Arcs skipped because canonical and uv lengths differ.
    pub(super) misaligned: usize,
    /// Largest uv displacement applied, and largest accepted residual (mm).
    pub(super) max_uv_shift: f64,
    pub(super) max_residual: f64,
}

/// P2 switch, facts I1/I2 (opt-in LOOK_INCIDENCE_PLACE=1). Proximity alone is
/// never taken as incidence. A point is placed on authored edge E of its own
/// face, at `uv_on(face, t)`, only when
/// - it is within E's rounding band of E's exact curve, interior to E, and
///   within band of no OTHER edge of the face (else: ambiguous);
/// - it is an arc END (an SSI arc ends on a face boundary by construction),
///   or it lies in a run of >= 2 consecutive points on E whose parameter is
///   monotone (the arc runs along E). An isolated interior point near E is a
///   near miss and is left alone;
/// - the face residual |S_f(uv_new) - p| is within E's band.
/// Ids and canonical points are kept (the canonical point is the identity
/// table's; only its uv on this face was marched). Every placement is a
/// Snapped decision charged at most the band; none is certified.
pub(super) fn place_on_edges(
    incidence: &Incidence,
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> PlaceReport {
    let mut report = PlaceReport::default();
    // LOOK_INCIDENCE_PLACE=1 places arc ENDS only. `runs` / `both` also
    // snap along-edge runs: measured 2026-11-22 to break 24 of 33 gridshell
    // cases (R3 parity: a run's interior points become border vertices on
    // one face only). A run is the edge itself; its correct treatment is to
    // cut the arc at the run ends (fact I2), not to snap it. Diagnostic only.
    let mode = std::env::var("LOOK_INCIDENCE_PLACE").unwrap_or_default();
    let want_runs = mode == "runs" || mode == "both";
    let want_ends = mode != "runs";
    for (face, arcs) in out.iter_mut() {
        let Some(region) = incidence.region(*face) else {
            continue;
        };
        let curves: Vec<&EdgeCurve> = region
            .edges()
            .iter()
            .filter_map(|(key, _)| incidence.edge(*key))
            .collect();
        for arc in arcs.iter_mut() {
            let n = arc.points.len();
            if arc.canonical.len() != n {
                report.misaligned += 1;
                continue;
            }
            // per point: the single qualifying edge (key, t, uv target, band)
            let mut candidate: Vec<Option<(EdgeKey, f64, [f64; 2], f64)>> = Vec::with_capacity(n);
            for p in &arc.canonical {
                let mut found: Vec<(EdgeKey, f64, [f64; 2], f64)> = curves
                    .iter()
                    .filter_map(|curve| {
                        let band = curve.band();
                        let sp = curve.support_of(*p, band)?;
                        if !(sp.t() > 0.0 && sp.t() < 1.0) {
                            return None;
                        }
                        let target = curve.uv_on(face.1, sp.t())?;
                        Some((curve.key(), sp.t(), target, band))
                    })
                    .collect();
                if found.len() > 1 {
                    report.ambiguous += 1;
                    candidate.push(None);
                } else {
                    candidate.push(found.pop());
                }
            }
            let mut i = 0;
            while i < n {
                let Some((key, _, _, _)) = candidate[i] else {
                    i += 1;
                    continue;
                };
                let start = i;
                while i + 1 < n && candidate[i + 1].is_some_and(|c| c.0 == key) {
                    i += 1;
                }
                let run = start..=i;
                let is_end = |k: usize| k == 0 || k + 1 == n;
                let eligible: Vec<usize> = if i > start {
                    let ts: Vec<f64> = run
                        .clone()
                        .filter_map(|k| candidate[k].map(|c| c.1))
                        .collect();
                    let up = ts.windows(2).all(|w| w[1] > w[0]);
                    let down = ts.windows(2).all(|w| w[1] < w[0]);
                    if !want_runs {
                        Vec::new()
                    } else if up || down {
                        report.run_points += i - start + 1;
                        run.collect()
                    } else {
                        report.nonmonotone_runs += 1;
                        Vec::new()
                    }
                } else if is_end(start) && !want_ends {
                    Vec::new()
                } else if is_end(start) {
                    report.ends += 1;
                    vec![start]
                } else {
                    report.isolated += 1;
                    Vec::new()
                };
                for k in eligible {
                    let Some((_, _, target, band)) = candidate[k] else {
                        continue;
                    };
                    let q = arr(region.surface().subs(target[0], target[1]));
                    let residual = dist(q, arc.canonical[k]);
                    if residual > band {
                        report.residual_rejected += 1;
                        continue;
                    }
                    let uv = &mut arc.points[k];
                    if target != *uv {
                        let shift =
                            ((target[0] - uv[0]).powi(2) + (target[1] - uv[1]).powi(2)).sqrt();
                        report.max_uv_shift = report.max_uv_shift.max(shift);
                        report.max_residual = report.max_residual.max(residual);
                        *uv = target;
                        report.moved += 1;
                    }
                }
                i += 1;
            }
        }
    }
    report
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

/// Fact I6 across leaves (default; LOOK_NO_INCIDENCE_XSPLIT=1 = off): an arc END with a
/// shared identity, on a face of one leaf, that lies on an authored edge E of
/// ANOTHER leaf (within a tight band of E's exact curve, interior to E) splits
/// E on every face of E: each face of E lacking that identity gets a spike
/// (the edge point at `uv_on(face, t)` and a tip 1e-6 inward in uv), as
/// `share_edge_splits` does within a leaf. Measured case: gridshell
/// kink_capface_solid, a chord along a prism's kink edge E on the coplanar
/// cap is cut at the cap's fan diagonal; the prism's faces of E were never
/// split there (K6, R6). Returns (candidate ends, spikes added).
pub(super) fn cross_leaf_edge_splits(
    incidence: &Incidence,
    leaves: &[LeafSolid],
    out: &mut BTreeMap<(usize, u32), Vec<super::float_cover::FaceArc>>,
) -> (usize, usize) {
    let extent = super::support_audit::model_extent(leaves);
    let cell = (extent / 64.0).max(1.0e-3);
    let key_of = |p: [f64; 3]| {
        [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ]
    };
    // edge boxes from 9 curve samples, padded by 1% of the span
    let curves: Vec<&EdgeCurve> = incidence.edges.values().collect();
    let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    // per edge: its padded box, the cheap rejection before a projection
    let mut boxes: Vec<([f64; 3], [f64; 3])> = vec![([0.0; 3], [0.0; 3]); curves.len()];
    for (index, curve) in curves.iter().enumerate() {
        let samples: Vec<[f64; 3]> = (0..=8).map(|k| curve.eval(k as f64 / 8.0)).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &samples {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let pad = 0.01 * dist(curve.lo_point, curve.hi_point) + curve.band();
        boxes[index] = (
            [lo[0] - pad, lo[1] - pad, lo[2] - pad],
            [hi[0] + pad, hi[1] + pad, hi[2] + pad],
        );
        let (a, b) = (
            key_of([lo[0] - pad, lo[1] - pad, lo[2] - pad]),
            key_of([hi[0] + pad, hi[1] + pad, hi[2] + pad]),
        );
        // a curve spanning too many cells is skipped (never expected here)
        let cells = (b[0] - a[0] + 1) * (b[1] - a[1] + 1) * (b[2] - a[2] + 1);
        if !(1..=4096).contains(&cells) {
            continue;
        }
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    grid.entry([x, y, z]).or_default().push(index);
                }
            }
        }
    }
    // candidate ends: (face it lies on, id, model point)
    let mut ends: Vec<((usize, u32), u64, [f64; 3])> = Vec::new();
    for (face, arcs) in out.iter() {
        for arc in arcs {
            let n = arc.ids.len();
            if n == 0 || arc.canonical.len() != n {
                continue;
            }
            for k in [0, n - 1] {
                let id = arc.ids[k];
                if super::nassemble::is_shared_identity(id) {
                    ends.push((*face, id, arc.canonical[k]));
                }
            }
        }
    }
    ends.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    ends.dedup_by(|a, b| a.0 == b.0 && a.1 == b.1);
    let mut spikes: Vec<((usize, u32), super::float_cover::FaceArc)> = Vec::new();
    let mut serial = 0u64;
    let candidates = ends.len();
    for (face, id, p) in ends {
        let Some(list) = grid.get(&key_of(p)) else {
            continue;
        };
        for &index in list {
            let curve = curves[index];
            if curve.key.leaf == face.0 {
                continue;
            }
            let (lo, hi) = boxes[index];
            if (0..3).any(|k| p[k] < lo[k] || p[k] > hi[k]) {
                continue;
            }
            let projection = curve.project(p);
            if projection.gap > 1.0e-3 * curve.band() {
                continue;
            }
            // interior to E: away from both vertices by the identity band
            if dist(p, curve.lo_point) <= curve.band() || dist(p, curve.hi_point) <= curve.band() {
                continue;
            }
            // Only a TRANSVERSAL crossing: when the host face has an own edge
            // through p that runs along E there (coincident rims of coaxial
            // lofts sharing a cap plane), the split is a sameness fact (I3),
            // not a crossing; measured: spiking it broke gridshell coaxial_*
            // and three_caps, F1 airbox m000, hypercar aero and brakes.
            let along = incidence.region(face).is_some_and(|host| {
                host.edges().iter().any(|(own, _)| {
                    let Some(own_curve) = incidence.edge(*own) else {
                        return false;
                    };
                    let at = own_curve.project(p);
                    if at.gap > own_curve.band() {
                        return false;
                    }
                    [-0.05, 0.05].iter().any(|dt| {
                        let t = (at.t + dt).clamp(0.0, 1.0);
                        t != at.t && curve.project(own_curve.eval(t)).gap <= curve.band()
                    })
                })
            });
            if along {
                continue;
            }
            for side in curve.sides() {
                let target = (curve.key.leaf, side.face);
                // already split there: by this identity, or by a point at the
                // same place under another identity (that is a K1/K2 identity
                // question, not a missing split; a second vertex there
                // breaks the face)
                let carries = out.get(&target).is_some_and(|arcs| {
                    arcs.iter().any(|arc| {
                        arc.ids.contains(&id)
                            || arc.canonical.iter().any(|q| dist(*q, p) <= curve.band())
                    })
                }) || spikes
                    .iter()
                    .any(|(f, arc)| *f == target && arc.ids.contains(&id));
                if carries {
                    continue;
                }
                let Some(region) = incidence.region(target) else {
                    continue;
                };
                let uv = side.uv(projection.t);
                let corners = region.corners_uv();
                let n = corners.len() as f64;
                let centre = corners
                    .iter()
                    .fold([0.0, 0.0], |acc, c| [acc[0] + c[0] / n, acc[1] + c[1] / n]);
                let (dx, dy) = (centre[0] - uv[0], centre[1] - uv[1]);
                let norm = (dx * dx + dy * dy).sqrt();
                if !(norm > 0.0) {
                    continue;
                }
                let inward = [uv[0] + 1.0e-6 * dx / norm, uv[1] + 1.0e-6 * dy / norm];
                let tip = arr(region.surface().subs(inward[0], inward[1]));
                serial += 1;
                spikes.push((
                    target,
                    super::float_cover::FaceArc {
                        points: vec![uv, inward],
                        ids: vec![
                            id,
                            super::nassemble::shared_arc_identity(0x00e9_0000 + serial, 0),
                        ],
                        canonical: vec![p, tip],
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
    (candidates, added)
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
    let extent = super::support_audit::model_extent(leaves);
    let cell = (extent / 64.0).max(1.0e-3);
    let key_of = |p: [f64; 3]| {
        [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ]
    };
    let curves: Vec<&EdgeCurve> = incidence.edges.values().collect();
    let mut grid: BTreeMap<[i64; 3], Vec<usize>> = BTreeMap::new();
    let mut boxes: Vec<([f64; 3], [f64; 3])> = vec![([0.0; 3], [0.0; 3]); curves.len()];
    for (index, curve) in curves.iter().enumerate() {
        let samples: Vec<[f64; 3]> = (0..=8).map(|k| curve.eval(k as f64 / 8.0)).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &samples {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        let pad = 0.01 * dist(curve.lo_point, curve.hi_point) + curve.band();
        boxes[index] = (
            [lo[0] - pad, lo[1] - pad, lo[2] - pad],
            [hi[0] + pad, hi[1] + pad, hi[2] + pad],
        );
        let (a, b) = (key_of(boxes[index].0), key_of(boxes[index].1));
        let cells = (b[0] - a[0] + 1) * (b[1] - a[1] + 1) * (b[2] - a[2] + 1);
        if !(1..=4096).contains(&cells) {
            continue;
        }
        for x in a[0]..=b[0] {
            for y in a[1]..=b[1] {
                for z in a[2]..=b[2] {
                    grid.entry([x, y, z]).or_default().push(index);
                }
            }
        }
    }
    // the edges a point lies on (interior or end), with its parameter
    let on_edges = |p: [f64; 3]| -> Vec<(usize, f64)> {
        let mut found = Vec::new();
        let Some(list) = grid.get(&key_of(p)) else {
            return found;
        };
        for &index in list {
            let (lo, hi) = boxes[index];
            if (0..3).any(|k| p[k] < lo[k] || p[k] > hi[k]) {
                continue;
            }
            let curve = curves[index];
            let projection = curve.project(p);
            if projection.gap <= curve.band() {
                found.push((index, projection.t));
            }
        }
        found
    };
    // per edge: the list (t, point, id); per edge: its copies
    // (face, span, carried points, producer)
    type Copy = ((usize, u32), (f64, f64), Vec<[f64; 3]>, usize);
    let mut lists: BTreeMap<usize, Vec<(f64, [f64; 3], u64)>> = BTreeMap::new();
    let mut copies: BTreeMap<usize, Vec<Copy>> = BTreeMap::new();
    let mut own: BTreeMap<(usize, (usize, u32)), Vec<[f64; 3]>> = BTreeMap::new();
    for (face, arcs) in fin {
        for arc in arcs {
            let n = arc.ids.len().min(arc.canonical.len());
            let hits: Vec<Vec<(usize, f64)>> = (0..n).map(|k| on_edges(arc.canonical[k])).collect();
            for k in 0..n {
                for &(index, t) in &hits[k] {
                    let curve = curves[index];
                    if t > 0.0 && t < 1.0 {
                        lists
                            .entry(index)
                            .or_default()
                            .push((t, arc.canonical[k], arc.ids[k]));
                    }
                    if curve.key.leaf == face.0
                        && curve.sides().iter().any(|side| side.face == face.1)
                    {
                        own.entry((index, *face))
                            .or_default()
                            .push(arc.canonical[k]);
                    }
                }
            }
            // runs: consecutive points on the same edge
            let mut k = 0;
            while k + 1 < n {
                for &(index, t0) in &hits[k] {
                    if !hits[k + 1].iter().any(|(i, _)| *i == index) {
                        continue;
                    }
                    // a run starts here only if the previous point is off E
                    if k > 0 && hits[k - 1].iter().any(|(i, _)| *i == index) {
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
                    let curve = curves[index];
                    // E's own faces are counted whole below
                    if curve.key.leaf == face.0
                        && curve.sides().iter().any(|side| side.face == face.1)
                    {
                        continue;
                    }
                    copies.entry(index).or_default().push((
                        *face,
                        (t0.min(t1), t0.max(t1)),
                        arc.canonical[k..=end].to_vec(),
                        producer_of(arc),
                    ));
                }
                k += 1;
            }
        }
    }
    for ((index, face), points) in own {
        copies
            .entry(index)
            .or_default()
            .push((face, (0.0, 1.0), points, 6));
    }
    let mut edges_with_foreign = 0usize;
    let (mut foreign_copies, mut own_copies) = (0usize, 0usize);
    let (mut missing_foreign, mut missing_own) = (0usize, 0usize);
    let mut missing_by_producer = [0usize; 7];
    let mut examples: Vec<String> = Vec::new();
    for (index, list) in &copies {
        let curve = curves[*index];
        let band = curve.band();
        let Some(points) = lists.get(index) else {
            continue;
        };
        if list.iter().any(|c| c.3 != 6) {
            edges_with_foreign += 1;
        } else {
            // only E's own faces carry it: split_census covers that
            continue;
        }
        // the edge's list, merged by distance
        let mut merged: Vec<(f64, [f64; 3], u64)> = Vec::new();
        for &(t, p, id) in points {
            if !merged.iter().any(|q| dist(q.1, p) <= band) {
                merged.push((t, p, id));
            }
        }
        for (face, (t0, t1), carried, producer) in list {
            if *producer == 6 {
                own_copies += 1;
            } else {
                foreign_copies += 1;
            }
            for (t, p, id) in &merged {
                // strictly inside the span (by the band in 3D)
                if !(*t > *t0 && *t < *t1) {
                    continue;
                }
                if dist(*p, curve.eval(*t0)) <= band || dist(*p, curve.eval(*t1)) <= band {
                    continue;
                }
                if carried.iter().any(|q| dist(*q, *p) <= band) {
                    continue;
                }
                if *producer == 6 {
                    missing_own += 1;
                } else {
                    missing_foreign += 1;
                }
                missing_by_producer[*producer] += 1;
                if examples.len() < 8 {
                    examples.push(format!(
                        "{:?} on {face:?} by {} t={t:.6} id={id:#x} span=[{t0:.4},{t1:.4}]",
                        curve.key,
                        if *producer == 6 {
                            "own"
                        } else {
                            PRODUCER_NAMES[*producer]
                        }
                    ));
                }
            }
        }
    }
    format!(
        "INCIDENCE P2-COPIES edges_with_foreign_copies={edges_with_foreign} foreign_copies={foreign_copies} own_copies={own_copies} missing_foreign={missing_foreign} missing_own={missing_own} missing_by[trace,imprint,bow,spike,other,unowned,own]={missing_by_producer:?} examples={examples:?}"
    )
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
