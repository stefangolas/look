#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! Fast, cheaply-cloneable (`Arc`-backed) surface evaluator for authored faces.
//!
//! Avoids deep-cloning `NurbsSurface<Vector4>` (`Vec<Vec<Vector4>>` + knot
//! vectors) across R2/R3/R4 caches and accelerates surface evaluation,
//! derivatives, and nearest-parameter projection for the dominant authored face
//! classes:
//! - `Planar`: affine 2x2 unit-weight parallelogram (3-FMAD eval, constant
//!   normal, O(1) closed-form 2x2 projection).
//! - `Bilinear`: general 2x2 unit-weight quad (closed-form eval/derivatives).
//! - `Bezier`: single-span `[0, 1] x [0, 1]` rational Bezier of degree
//!   `<= 3 x 3` (stack-allocated control net, single-pass Bernstein `(S, Su, Sv)`
//!   and `(S, Su, Sv, Suu, Suv, Svv)` with zero heap allocations).
//! - `General`: fallback to the underlying `NurbsSurface<Vector4>`.

use std::ops::Deref;
use std::sync::Arc;

use super::carrier_spline::SpanIndex;
use super::nary::CarrierId;
use truck_base::cgmath64::{EuclideanSpace, InnerSpace, Matrix3, Point3, Vector3, Vector4};
use truck_base::newton::{self, CalcOutput};
use truck_geometry::prelude::{
    algo, BoundedSurface, KnotVec, NurbsSurface, ParameterRange, ParametricSurface,
    ParametricSurface3D, SPHint2D, SearchNearestParameter, SurfaceDers, D2,
};

/// Single-span Bezier presearch grid density. Degree <= 3 patches have at most
/// two inflections per axis, so a 12x12 stack-evaluated grid locates the basin
/// reliably while running ~15x fewer points than a generic 50x50 NURBS grid.
const BEZIER_PRESEARCH_DIV: usize = 12;

/// Rectangular parameter domain `[u[0], u[1]] x [v[0], v[1]]` of a surface.
///
/// Replaces hardcoded `[0, 1]^2` assumptions across tracing and cover stages
/// while remaining bit-identical to `[0, 1]^2` for single-span unit-knot nets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct UvDomain {
    pub(super) u: [f64; 2],
    pub(super) v: [f64; 2],
}

impl UvDomain {
    /// Canonical unit square `[0, 1] x [0, 1]`.
    pub(super) const UNIT: Self = Self {
        u: [0.0, 1.0],
        v: [0.0, 1.0],
    };

    /// Extracts `[u_min, u_max] x [v_min, v_max]` from two clamped knot vectors.
    pub(super) fn from_knots(ku: &KnotVec, kv: &KnotVec) -> Self {
        Self::from_slices(ku.as_slice(), kv.as_slice())
    }

    /// Extracts `[u_min, u_max] x [v_min, v_max]` from raw knot slices.
    pub(super) fn from_slices(ku: &[f64], kv: &[f64]) -> Self {
        let range = |knots: &[f64]| -> [f64; 2] {
            match (knots.first().copied(), knots.last().copied()) {
                (Some(lo), Some(hi)) if lo.is_finite() && hi.is_finite() && hi > lo => [lo, hi],
                _ => [0.0, 1.0],
            }
        };
        Self {
            u: range(ku),
            v: range(kv),
        }
    }

    /// Whether `uv` lies inside or on the boundary of this rectangular domain.
    #[inline]
    pub(super) fn contains(self, uv: [f64; 2]) -> bool {
        (self.u[0]..=self.u[1]).contains(&uv[0]) && (self.v[0]..=self.v[1]).contains(&uv[1])
    }

    /// Clamps `uv` into this rectangular domain.
    #[inline]
    pub(super) fn clamp(self, uv: [f64; 2]) -> [f64; 2] {
        [
            uv[0].clamp(self.u[0], self.u[1]),
            uv[1].clamp(self.v[0], self.v[1]),
        ]
    }

    /// Clamps one coordinate onto `[lo, hi]` only when it overshoots by at most `tol`.
    #[inline]
    pub(super) fn clamp_axis_overshoot(value: f64, bounds: [f64; 2], tol: f64) -> f64 {
        if value < bounds[0] && bounds[0] - value <= tol {
            bounds[0]
        } else if value > bounds[1] && value - bounds[1] <= tol {
            bounds[1]
        } else {
            value
        }
    }

    /// Clamps both coordinates onto the domain boundary when overshooting by at most `tol`.
    #[inline]
    pub(super) fn clamp_overshoot(self, uv: [f64; 2], tol: f64) -> [f64; 2] {
        [
            Self::clamp_axis_overshoot(uv[0], self.u, tol),
            Self::clamp_axis_overshoot(uv[1], self.v, tol),
        ]
    }

    /// Minimum distance from `uv` to any of the four domain sides.
    #[inline]
    pub(super) fn distance_to_boundary(self, uv: [f64; 2]) -> f64 {
        let du = (uv[0] - self.u[0]).abs().min((self.u[1] - uv[0]).abs());
        let dv = (uv[1] - self.v[0]).abs().min((self.v[1] - uv[1]).abs());
        du.min(dv).max(0.0)
    }

    /// Whether `uv` lies within `tol` of any of the four domain sides.
    #[inline]
    pub(super) fn on_boundary(self, uv: [f64; 2], tol: f64) -> bool {
        (uv[0] - self.u[0]).abs() <= tol
            || (self.u[1] - uv[0]).abs() <= tol
            || (uv[1] - self.v[0]).abs() <= tol
            || (self.v[1] - uv[1]).abs() <= tol
    }

    /// Index of the domain side nearest `uv`: `0 = u_min, 1 = u_max, 2 = v_min, 3 = v_max`.
    #[inline]
    pub(super) fn nearest_side(self, uv: [f64; 2]) -> u8 {
        let distances = [
            ((uv[0] - self.u[0]).abs(), 0u8),
            ((self.u[1] - uv[0]).abs(), 1),
            ((uv[1] - self.v[0]).abs(), 2),
            ((self.v[1] - uv[1]).abs(), 3),
        ];
        distances
            .iter()
            .min_by(|left, right| left.0.total_cmp(&right.0))
            .map(|(_, edge)| *edge)
            .unwrap_or(0)
    }

    /// If every point in `points` (len >= 2) lies within `tol` of the same
    /// domain side (`0 = u_min, 1 = u_max, 2 = v_min, 3 = v_max`), returns it.
    pub(super) fn side_of_points(self, points: &[[f64; 2]], tol: f64) -> Option<usize> {
        if points.len() < 2 {
            return None;
        }
        let on = |point: &[f64; 2], side: usize| match side {
            0 => (point[0] - self.u[0]).abs() <= tol,
            1 => (point[0] - self.u[1]).abs() <= tol,
            2 => (point[1] - self.v[0]).abs() <= tol,
            _ => (point[1] - self.v[1]).abs() <= tol,
        };
        (0..4).find(|&side| points.iter().all(|point| on(point, side)))
    }

    /// Maps normalized `(s, t) in [0, 1]^2` into this domain.
    #[inline]
    pub(super) fn eval_normalized(self, s: f64, t: f64) -> [f64; 2] {
        [
            self.u[0] + s * (self.u[1] - self.u[0]),
            self.v[0] + t * (self.v[1] - self.v[0]),
        ]
    }

    /// Parameter range tuple compatible with `truck_geometry::algo::surface::presearch`.
    #[inline]
    pub(super) fn parameter_ranges(self) -> ((f64, f64), (f64, f64)) {
        ((self.u[0], self.u[1]), (self.v[0], self.v[1]))
    }

    /// Whether this domain is exactly the unit square `[0, 1]^2`.
    #[inline]
    pub(super) fn is_unit(self) -> bool {
        self.u == [0.0, 1.0] && self.v == [0.0, 1.0]
    }
}

/// Cheaply-cloneable (`Arc`) handle to a [`FastSurface`].
#[derive(Clone, Debug)]
pub(super) struct SharedSurface(Arc<FastSurface>);

impl SharedSurface {
    /// Wraps a `NurbsSurface<Vector4>`, preclassifying planar, bilinear, and
    /// single-span degree <= 3x3 rational Bezier patches once.
    pub(super) fn from_nurbs(nurbs: NurbsSurface<Vector4>) -> Self {
        Self(Arc::new(FastSurface::from_nurbs(nurbs)))
    }

    /// Underlying `NurbsSurface<Vector4>`.
    #[inline]
    pub(super) fn nurbs(&self) -> &NurbsSurface<Vector4> {
        &self.0.nurbs
    }
}

impl Deref for SharedSurface {
    type Target = FastSurface;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Preclassified surface geometry paired with its canonical `NurbsSurface`.
#[derive(Debug)]
pub(super) struct FastSurface {
    nurbs: NurbsSurface<Vector4>,
    kind: SurfaceKind,
    domain: UvDomain,
    plane: Option<([f64; 3], [f64; 3], f64)>,
    affine_planar: bool,
    bbox: [[f64; 3]; 2],
    presearch: std::sync::OnceLock<super::float_trace::PresearchGrid>,
}

#[derive(Debug)]
enum SurfaceKind {
    Planar {
        origin: [f64; 3],
        du: [f64; 3],
        dv: [f64; 3],
        unit_normal: [f64; 3],
        inv_gram: [[f64; 2]; 2],
    },
    Bilinear {
        p00: [f64; 3],
        p10: [f64; 3],
        p01: [f64; 3],
        p11: [f64; 3],
    },
    /// Single-span `[0, 1] x [0, 1]` rational Bezier with `du, dv in 1..=3`.
    /// Stored in row-major `[i * 4 + j]` for `i in 0..=du`, `j in 0..=dv`,
    /// with coordinates shifted by `origin` (`[w*(P - origin), w]`) to prevent
    /// cancellation at large world coordinates.
    Bezier {
        du: u8,
        dv: u8,
        origin: [f64; 3],
        cp: [[f64; 4]; 16],
    },
    /// Multi-span clamped rational B-spline surface accelerated by a cached
    /// Layer-1/Layer-2 Bézier span grid + hierarchical Span-BVH (§9.1).
    MultiSpanBezier {
        index: Arc<SpanIndex>,
    },
    General,
}

impl FastSurface {
    fn from_nurbs(nurbs: NurbsSurface<Vector4>) -> Self {
        let bbox = control_bbox(&nurbs);
        let (ku, kv) = nurbs.knot_vecs();
        let domain = UvDomain::from_knots(ku, kv);
        let plane = detect_plane(&nurbs);
        let affine_planar = detect_affine_planar(&nurbs, plane.is_some());
        let kind = classify_kind(&nurbs);
        Self {
            nurbs,
            kind,
            domain,
            plane,
            affine_planar,
            bbox,
            presearch: std::sync::OnceLock::new(),
        }
    }

    /// Cached 50x50 presearch grid shared across all members referencing this surface.
    #[inline]
    pub(super) fn cached_presearch(
        &self,
        init: impl FnOnce() -> super::float_trace::PresearchGrid,
    ) -> &super::float_trace::PresearchGrid {
        self.presearch.get_or_init(init)
    }

    /// Rectangular parameter domain `[u_min, u_max] x [v_min, v_max]` of this surface.
    #[inline]
    pub(super) fn domain(&self) -> UvDomain {
        self.domain
    }

    #[inline]
    pub(super) fn control_points(&self) -> &Vec<Vec<Vector4>> {
        self.nurbs.control_points()
    }

    /// Whether every control point lies in a single plane.
    #[inline]
    pub(super) fn is_planar(&self) -> bool {
        self.plane.is_some()
    }

    /// Whether this surface is an affine planar 2x2 parallelogram in its own
    /// `(u, v)` parameters (unit weights, planar, parallelogram to `1e-12 * scale`).
    #[inline]
    pub(super) fn is_affine_planar(&self) -> bool {
        self.affine_planar
    }

    /// Precomputed `(origin, unit_normal, coord_scale)` when planar.
    #[inline]
    pub(super) fn plane(&self) -> Option<([f64; 3], [f64; 3], f64)> {
        self.plane
    }

    /// Precomputed control-point axis-aligned bounding box.
    #[inline]
    pub(super) fn bbox(&self) -> [[f64; 3]; 2] {
        self.bbox
    }

    /// Whether this surface uses the closed-form affine planar fast path.
    #[inline]
    pub(super) fn is_planar_fast(&self) -> bool {
        matches!(self.kind, SurfaceKind::Planar { .. })
    }

    /// Whether this surface is a single-span low-degree patch (`Planar`,
    /// `Bilinear`, or `Bezier` with degree <= 3x3).
    #[inline]
    pub(super) fn is_single_span_fast(&self) -> bool {
        matches!(
            self.kind,
            SurfaceKind::Planar { .. } | SurfaceKind::Bilinear { .. } | SurfaceKind::Bezier { .. }
        )
    }

    /// Underlying multi-span `SpanIndex` when this surface uses
    /// [`SurfaceKind::MultiSpanBezier`].
    #[inline]
    pub(super) fn span_index(&self) -> Option<&Arc<SpanIndex>> {
        match &self.kind {
            SurfaceKind::MultiSpanBezier { index } => Some(index),
            SurfaceKind::Planar { .. }
            | SurfaceKind::Bilinear { .. }
            | SurfaceKind::Bezier { .. }
            | SurfaceKind::General => None,
        }
    }

    /// True when every control point of this surface (with positive weights)
    /// lies strictly on one side of the plane `(origin, unit_normal)` by more
    /// than `margin`. By the convex-hull property of rational B-splines with
    /// positive weights, no point on the surface can come within `margin` of
    /// the plane.
    #[inline]
    pub(super) fn plane_side_separated(
        &self,
        origin: [f64; 3],
        unit_normal: [f64; 3],
        margin: f64,
    ) -> bool {
        let mut all_pos = true;
        let mut all_neg = true;
        let mut any = false;
        for row in self.nurbs.control_points() {
            for h in row {
                if !h.w.is_finite() || h.w <= 0.0 {
                    return false;
                }
                any = true;
                let inv_w = 1.0 / h.w;
                let d = (h.x * inv_w - origin[0]) * unit_normal[0]
                    + (h.y * inv_w - origin[1]) * unit_normal[1]
                    + (h.z * inv_w - origin[2]) * unit_normal[2];
                if d <= margin {
                    all_pos = false;
                }
                if d >= -margin {
                    all_neg = false;
                }
                if !all_pos && !all_neg {
                    return false;
                }
            }
        }
        any && (all_pos || all_neg)
    }

    /// Single-pass evaluation of `(S, Su, Sv)`.
    #[inline]
    pub(super) fn eval_ders1(&self, u: f64, v: f64) -> (Point3, Vector3, Vector3) {
        match &self.kind {
            SurfaceKind::Planar { origin, du, dv, .. } => {
                let p = Point3::new(
                    origin[0] + u * du[0] + v * dv[0],
                    origin[1] + u * du[1] + v * dv[1],
                    origin[2] + u * du[2] + v * dv[2],
                );
                (
                    p,
                    Vector3::new(du[0], du[1], du[2]),
                    Vector3::new(dv[0], dv[1], dv[2]),
                )
            }
            SurfaceKind::Bilinear { p00, p10, p01, p11 } => {
                let u1 = 1.0 - u;
                let v1 = 1.0 - v;
                let a = [
                    u1 * p00[0] + u * p10[0],
                    u1 * p00[1] + u * p10[1],
                    u1 * p00[2] + u * p10[2],
                ];
                let b = [
                    u1 * p01[0] + u * p11[0],
                    u1 * p01[1] + u * p11[1],
                    u1 * p01[2] + u * p11[2],
                ];
                let p = Point3::new(
                    v1 * a[0] + v * b[0],
                    v1 * a[1] + v * b[1],
                    v1 * a[2] + v * b[2],
                );
                let su = Vector3::new(
                    v1 * (p10[0] - p00[0]) + v * (p11[0] - p01[0]),
                    v1 * (p10[1] - p00[1]) + v * (p11[1] - p01[1]),
                    v1 * (p10[2] - p00[2]) + v * (p11[2] - p01[2]),
                );
                let sv = Vector3::new(b[0] - a[0], b[1] - a[1], b[2] - a[2]);
                (p, su, sv)
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders1(*du, *dv, *origin, cp, u, v)
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders1(u, v),
            SurfaceKind::General => (
                self.nurbs.subs(u, v),
                self.nurbs.uder(u, v),
                self.nurbs.vder(u, v),
            ),
        }
    }

    /// Single-pass evaluation of `(S, Su, Sv, Suu, Suv, Svv)`.
    #[inline]
    pub(super) fn eval_ders2(
        &self,
        u: f64,
        v: f64,
    ) -> (Point3, Vector3, Vector3, Vector3, Vector3, Vector3) {
        match &self.kind {
            SurfaceKind::Planar { .. } => {
                let (p, su, sv) = self.eval_ders1(u, v);
                let z = Vector3::new(0.0, 0.0, 0.0);
                (p, su, sv, z, z, z)
            }
            SurfaceKind::Bilinear { p00, p10, p01, p11 } => {
                let (p, su, sv) = self.eval_ders1(u, v);
                let z = Vector3::new(0.0, 0.0, 0.0);
                let suv = Vector3::new(
                    p00[0] - p10[0] - p01[0] + p11[0],
                    p00[1] - p10[1] - p01[1] + p11[1],
                    p00[2] - p10[2] - p01[2] + p11[2],
                );
                (p, su, sv, z, suv, z)
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders2(*du, *dv, *origin, cp, u, v)
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders2(u, v),
            SurfaceKind::General => (
                self.nurbs.subs(u, v),
                self.nurbs.uder(u, v),
                self.nurbs.vder(u, v),
                self.nurbs.uuder(u, v),
                self.nurbs.uvder(u, v),
                self.nurbs.vvder(u, v),
            ),
        }
    }

    /// Exact O(1) planar UV projection when this surface is an affine plane.
    #[inline]
    pub(super) fn project_planar(&self, point: Point3) -> Option<[f64; 2]> {
        match &self.kind {
            SurfaceKind::Planar {
                origin,
                du,
                dv,
                inv_gram,
                ..
            } => {
                let dx = point.x - origin[0];
                let dy = point.y - origin[1];
                let dz = point.z - origin[2];
                let b0 = dx * du[0] + dy * du[1] + dz * du[2];
                let b1 = dx * dv[0] + dy * dv[1] + dz * dv[2];
                let u = inv_gram[0][0] * b0 + inv_gram[0][1] * b1;
                let v = inv_gram[1][0] * b0 + inv_gram[1][1] * b1;
                (u.is_finite() && v.is_finite()).then_some([u, v])
            }
            SurfaceKind::Bilinear { .. }
            | SurfaceKind::Bezier { .. }
            | SurfaceKind::MultiSpanBezier { .. }
            | SurfaceKind::General => None,
        }
    }

    #[inline]
    fn eval_subs(&self, u: f64, v: f64) -> Point3 {
        match &self.kind {
            SurfaceKind::Planar { origin, du, dv, .. } => Point3::new(
                origin[0] + u * du[0] + v * dv[0],
                origin[1] + u * du[1] + v * dv[1],
                origin[2] + u * du[2] + v * dv[2],
            ),
            SurfaceKind::Bilinear { p00, p10, p01, p11 } => {
                let u1 = 1.0 - u;
                let v1 = 1.0 - v;
                Point3::new(
                    v1 * (u1 * p00[0] + u * p10[0]) + v * (u1 * p01[0] + u * p11[0]),
                    v1 * (u1 * p00[1] + u * p10[1]) + v * (u1 * p01[1] + u * p11[1]),
                    v1 * (u1 * p00[2] + u * p10[2]) + v * (u1 * p01[2] + u * p11[2]),
                )
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_subs(*du, *dv, *origin, cp, u, v)
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_subs(u, v),
            SurfaceKind::General => self.nurbs.subs(u, v),
        }
    }
}

impl ParametricSurface for SharedSurface {
    type Point = Point3;
    type Vector = Vector3;

    #[inline(always)]
    fn subs(&self, u: f64, v: f64) -> Point3 {
        self.0.eval_subs(u, v)
    }

    #[inline(always)]
    fn uder(&self, u: f64, v: f64) -> Vector3 {
        match &self.0.kind {
            SurfaceKind::Planar { du, .. } => Vector3::new(du[0], du[1], du[2]),
            SurfaceKind::Bilinear { p00, p10, p01, p11 } => {
                let v1 = 1.0 - v;
                Vector3::new(
                    v1 * (p10[0] - p00[0]) + v * (p11[0] - p01[0]),
                    v1 * (p10[1] - p00[1]) + v * (p11[1] - p01[1]),
                    v1 * (p10[2] - p00[2]) + v * (p11[2] - p01[2]),
                )
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders1(*du, *dv, *origin, cp, u, v).1
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders1(u, v).1,
            SurfaceKind::General => self.0.nurbs.uder(u, v),
        }
    }

    #[inline(always)]
    fn vder(&self, u: f64, v: f64) -> Vector3 {
        match &self.0.kind {
            SurfaceKind::Planar { dv, .. } => Vector3::new(dv[0], dv[1], dv[2]),
            SurfaceKind::Bilinear { p00, p10, p01, p11 } => {
                let u1 = 1.0 - u;
                Vector3::new(
                    u1 * (p01[0] - p00[0]) + u * (p11[0] - p10[0]),
                    u1 * (p01[1] - p00[1]) + u * (p11[1] - p10[1]),
                    u1 * (p01[2] - p00[2]) + u * (p11[2] - p10[2]),
                )
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders1(*du, *dv, *origin, cp, u, v).2
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders1(u, v).2,
            SurfaceKind::General => self.0.nurbs.vder(u, v),
        }
    }

    #[inline(always)]
    fn uuder(&self, u: f64, v: f64) -> Vector3 {
        match &self.0.kind {
            SurfaceKind::Planar { .. } | SurfaceKind::Bilinear { .. } => {
                Vector3::new(0.0, 0.0, 0.0)
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders2(*du, *dv, *origin, cp, u, v).3
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders2(u, v).3,
            SurfaceKind::General => self.0.nurbs.uuder(u, v),
        }
    }

    #[inline(always)]
    fn uvder(&self, u: f64, v: f64) -> Vector3 {
        match &self.0.kind {
            SurfaceKind::Planar { .. } => Vector3::new(0.0, 0.0, 0.0),
            SurfaceKind::Bilinear { p00, p10, p01, p11 } => Vector3::new(
                p00[0] - p10[0] - p01[0] + p11[0],
                p00[1] - p10[1] - p01[1] + p11[1],
                p00[2] - p10[2] - p01[2] + p11[2],
            ),
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders2(*du, *dv, *origin, cp, u, v).4
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders2(u, v).4,
            SurfaceKind::General => self.0.nurbs.uvder(u, v),
        }
    }

    #[inline(always)]
    fn vvder(&self, u: f64, v: f64) -> Vector3 {
        match &self.0.kind {
            SurfaceKind::Planar { .. } | SurfaceKind::Bilinear { .. } => {
                Vector3::new(0.0, 0.0, 0.0)
            }
            SurfaceKind::Bezier { du, dv, origin, cp } => {
                eval_bezier_ders2(*du, *dv, *origin, cp, u, v).5
            }
            SurfaceKind::MultiSpanBezier { index } => index.eval_ders2(u, v).5,
            SurfaceKind::General => self.0.nurbs.vvder(u, v),
        }
    }

    #[inline(always)]
    fn der_mn(&self, m: usize, n: usize, u: f64, v: f64) -> Vector3 {
        match (m, n) {
            (0, 0) => self.subs(u, v).to_vec(),
            (1, 0) => self.uder(u, v),
            (0, 1) => self.vder(u, v),
            (2, 0) => self.uuder(u, v),
            (1, 1) => self.uvder(u, v),
            (0, 2) => self.vvder(u, v),
            _ => match &self.0.kind {
                SurfaceKind::Planar { .. } => Vector3::new(0.0, 0.0, 0.0),
                SurfaceKind::Bilinear { .. } => Vector3::new(0.0, 0.0, 0.0),
                SurfaceKind::Bezier { .. }
                | SurfaceKind::MultiSpanBezier { .. }
                | SurfaceKind::General => self.0.nurbs.der_mn(m, n, u, v),
            },
        }
    }

    #[inline(always)]
    fn ders(&self, max_order: usize, u: f64, v: f64) -> SurfaceDers<Vector3> {
        let mut ders = SurfaceDers::new(max_order);
        {
            let mut rows = ders.slice_iter_mut();
            match max_order {
                0 => {
                    if let Some([s00, ..]) = rows.next() {
                        *s00 = self.0.eval_subs(u, v).to_vec();
                    }
                }
                1 => {
                    let (p, su, sv) = self.0.eval_ders1(u, v);
                    if let Some([s00, s01, ..]) = rows.next() {
                        *s00 = p.to_vec();
                        *s01 = sv;
                    }
                    if let Some([s10, ..]) = rows.next() {
                        *s10 = su;
                    }
                }
                2 => {
                    let (p, su, sv, suu, suv, svv) = self.0.eval_ders2(u, v);
                    if let Some([s00, s01, s02, ..]) = rows.next() {
                        *s00 = p.to_vec();
                        *s01 = sv;
                        *s02 = svv;
                    }
                    if let Some([s10, s11, ..]) = rows.next() {
                        *s10 = su;
                        *s11 = suv;
                    }
                    if let Some([s20, ..]) = rows.next() {
                        *s20 = suu;
                    }
                }
                _ => {
                    for (m, row) in rows.enumerate() {
                        for (n, slot) in row.iter_mut().enumerate() {
                            *slot = self.der_mn(m, n, u, v);
                        }
                    }
                }
            }
        }
        ders
    }

    #[inline(always)]
    fn parameter_range(&self) -> (ParameterRange, ParameterRange) {
        self.0.nurbs.parameter_range()
    }

    #[inline(always)]
    fn u_period(&self) -> Option<f64> {
        self.0.nurbs.u_period()
    }

    #[inline(always)]
    fn v_period(&self) -> Option<f64> {
        self.0.nurbs.v_period()
    }
}

impl ParametricSurface3D for SharedSurface {
    #[inline(always)]
    fn normal(&self, u: f64, v: f64) -> Vector3 {
        match &self.0.kind {
            SurfaceKind::Planar { unit_normal, .. } => {
                Vector3::new(unit_normal[0], unit_normal[1], unit_normal[2])
            }
            SurfaceKind::Bilinear { .. } | SurfaceKind::Bezier { .. } => {
                let (_, su, sv) = self.0.eval_ders1(u, v);
                su.cross(sv).normalize()
            }
            SurfaceKind::MultiSpanBezier { index } => index.normal(u, v),
            SurfaceKind::General => self.0.nurbs.normal(u, v),
        }
    }
}

impl BoundedSurface for SharedSurface {}

impl SearchNearestParameter<D2> for SharedSurface {
    type Point = Point3;

    #[inline]
    fn search_nearest_parameter<H: Into<SPHint2D>>(
        &self,
        point: Point3,
        hint: H,
        trials: usize,
    ) -> Option<(f64, f64)> {
        match &self.0.kind {
            SurfaceKind::Planar {
                origin,
                du,
                dv,
                inv_gram,
                ..
            } => {
                let dx = point.x - origin[0];
                let dy = point.y - origin[1];
                let dz = point.z - origin[2];
                let b0 = dx * du[0] + dy * du[1] + dz * du[2];
                let b1 = dx * dv[0] + dy * dv[1] + dz * dv[2];
                let u = inv_gram[0][0] * b0 + inv_gram[0][1] * b1;
                let v = inv_gram[1][0] * b0 + inv_gram[1][1] * b1;
                (u.is_finite() && v.is_finite()).then_some((u, v))
            }
            SurfaceKind::Bilinear { .. } | SurfaceKind::Bezier { .. } => {
                let init = match hint.into() {
                    SPHint2D::Parameter(x, y) => (x, y),
                    SPHint2D::Range(r0, r1) => {
                        algo::surface::presearch(self, point, (r0, r1), BEZIER_PRESEARCH_DIV)
                    }
                    SPHint2D::None => algo::surface::presearch(
                        self,
                        point,
                        self.0.domain.parameter_ranges(),
                        BEZIER_PRESEARCH_DIV,
                    ),
                };
                let function = move |param: Vector3| {
                    let (u, v, w) = (param.x, param.y, param.z);
                    let (s, su, sv, suu, suv, svv) = self.0.eval_ders2(u, v);
                    let uv_cross = su.cross(sv);
                    CalcOutput {
                        value: (s - point) + uv_cross * w,
                        derivation: Matrix3::from_cols(
                            su + (suu.cross(sv) + su.cross(suv)) * w,
                            sv + (suv.cross(sv) + su.cross(svv)) * w,
                            uv_cross,
                        ),
                    }
                };
                newton::solve(function, Vector3::new(init.0, init.1, 0.0), trials)
                    .ok()
                    .map(|sol| (sol.x, sol.y))
            }
            SurfaceKind::MultiSpanBezier { index } => match hint.into() {
                SPHint2D::Parameter(x, y) => {
                    let function = move |param: Vector3| {
                        let (u, v, w) = (param.x, param.y, param.z);
                        let (s, su, sv, suu, suv, svv) = index.eval_ders2(u, v);
                        let uv_cross = su.cross(sv);
                        CalcOutput {
                            value: (s - point) + uv_cross * w,
                            derivation: Matrix3::from_cols(
                                su + (suu.cross(sv) + su.cross(suv)) * w,
                                sv + (suv.cross(sv) + su.cross(svv)) * w,
                                uv_cross,
                            ),
                        }
                    };
                    newton::solve(function, Vector3::new(x, y, 0.0), trials)
                        .ok()
                        .map(|sol| (sol.x, sol.y))
                }
                SPHint2D::Range(r0, r1) => index.nearest_uv(point, Some((r0, r1)), trials),
                SPHint2D::None => index.nearest_uv(point, None, trials),
            },
            SurfaceKind::General => self.0.nurbs.search_nearest_parameter(point, hint, trials),
        }
    }
}

fn control_bbox(surface: &NurbsSurface<Vector4>) -> [[f64; 3]; 2] {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for row in surface.control_points() {
        for h in row {
            if h.w == 0.0 || !h.w.is_finite() {
                continue;
            }
            let p = [h.x / h.w, h.y / h.w, h.z / h.w];
            for ((lo_k, hi_k), &pk) in lo.iter_mut().zip(hi.iter_mut()).zip(p.iter()) {
                *lo_k = lo_k.min(pk);
                *hi_k = hi_k.max(pk);
            }
        }
    }
    [lo, hi]
}

fn detect_plane(surface: &NurbsSurface<Vector4>) -> Option<([f64; 3], [f64; 3], f64)> {
    let rows = surface.control_points();
    let points: Vec<[f64; 3]> = rows
        .iter()
        .flatten()
        .filter(|h| h.w != 0.0)
        .map(|h| [h.x / h.w, h.y / h.w, h.z / h.w])
        .collect();
    let origin = *points.first()?;
    let scale = points
        .iter()
        .flat_map(|p| p.iter())
        .fold(1.0_f64, |acc, value| acc.max(value.abs()));
    let mut normal = None;
    'outer: for (i, a) in points.iter().enumerate().skip(1) {
        for b in points.iter().skip(i + 1) {
            let u = [a[0] - origin[0], a[1] - origin[1], a[2] - origin[2]];
            let v = [b[0] - origin[0], b[1] - origin[1], b[2] - origin[2]];
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if length > 1.0e-9 * scale * scale {
                normal = Some([n[0] / length, n[1] / length, n[2] / length]);
                break 'outer;
            }
        }
    }
    let n = normal?;
    let all_on = points.iter().all(|p| {
        ((p[0] - origin[0]) * n[0] + (p[1] - origin[1]) * n[1] + (p[2] - origin[2]) * n[2]).abs()
            <= 1.0e-9 * scale
    });
    all_on.then_some((origin, n, scale))
}

const PARA_FLATNESS_REL: f64 = 1.0e-12; // H-3: dimensionless affine parallelogram flatness ratio

fn detect_affine_planar(surface: &NurbsSurface<Vector4>, is_planar: bool) -> bool {
    if !is_planar {
        return false;
    }
    let rows = surface.control_points();
    if rows.len() != 2 || rows.iter().any(|row| row.len() != 2) {
        return false;
    }
    let point = |i: usize, j: usize| -> Option<[f64; 3]> {
        let h = rows.get(i)?.get(j)?;
        ((h.w - 1.0).abs() <= 1.0e-12).then_some([h.x, h.y, h.z])
    };
    let (Some(p00), Some(p01), Some(p10), Some(p11)) =
        (point(0, 0), point(0, 1), point(1, 0), point(1, 1))
    else {
        return false;
    };
    let scale = [p00, p01, p10, p11]
        .iter()
        .flat_map(|p| p.iter())
        .fold(1.0f64, |m, v| m.max(v.abs()));
    // Parallelogram check `|p00 + p11 - p10 - p01| <= 1e-12 * scale` already
    // bounds the bilinear twist (and out-of-plane deviation of p11) to
    // 1e-12 * scale, matching `SurfaceKind::Planar` below. Requiring exact
    // arbitrary-precision `orient3d == Zero` rejected every rotated planar
    // face whose corners carry ~1 ULP rotation rounding, kicking rotated
    // box-box intersections out of `planar_exact_chord` into curved marching.
    p00.iter()
        .zip(p11.iter())
        .zip(p10.iter().zip(p01.iter()))
        .all(|((&a00, &a11), (&a10, &a01))| {
            (a00 + a11 - a10 - a01).abs() <= PARA_FLATNESS_REL * scale
        })
}

fn is_single_span_unit_knots(knots: &KnotVec, deg: usize) -> bool {
    let slice = knots.as_slice();
    if slice.len() != 2 * (deg + 1) {
        return false;
    }
    let (head, tail) = slice.split_at(deg + 1);
    head.iter().all(|&t| t == 0.0) && tail.iter().all(|&t| t == 1.0)
}

fn classify_kind(surface: &NurbsSurface<Vector4>) -> SurfaceKind {
    let (deg_u, deg_v) = surface.degrees();
    if deg_u == 0 || deg_v == 0 {
        return SurfaceKind::General;
    }
    let (ku, kv) = surface.knot_vecs();
    if deg_u > 3
        || deg_v > 3
        || !is_single_span_unit_knots(ku, deg_u)
        || !is_single_span_unit_knots(kv, deg_v)
    {
        if let Some(index) = SpanIndex::from_nurbs(CarrierId(0), surface) {
            return SurfaceKind::MultiSpanBezier {
                index: Arc::new(index),
            };
        }
        return SurfaceKind::General;
    }
    let rows = surface.control_points();
    if rows.len() != deg_u + 1 || rows.iter().any(|r| r.len() != deg_v + 1) {
        return SurfaceKind::General;
    }
    if deg_u == 1 && deg_v == 1 {
        let unit_weights = rows.iter().flatten().all(|h| (h.w - 1.0).abs() <= 1.0e-12);
        if unit_weights {
            let [row0, row1] = rows.as_slice() else {
                return SurfaceKind::General;
            };
            let ([h00, h01], [h10, h11]) = (row0.as_slice(), row1.as_slice()) else {
                return SurfaceKind::General;
            };
            let p00 = [h00.x, h00.y, h00.z];
            let p01 = [h01.x, h01.y, h01.z];
            let p10 = [h10.x, h10.y, h10.z];
            let p11 = [h11.x, h11.y, h11.z];
            let scale = [p00, p01, p10, p11]
                .iter()
                .flat_map(|p| p.iter())
                .fold(1.0_f64, |acc, v| acc.max(v.abs()));
            let is_parallelogram = p00
                .iter()
                .zip(p11.iter())
                .zip(p10.iter().zip(p01.iter()))
                .all(|((&a00, &a11), (&a10, &a01))| {
                    (a00 + a11 - a10 - a01).abs() <= PARA_FLATNESS_REL * scale
                });
            if is_parallelogram {
                let du = [p10[0] - p00[0], p10[1] - p00[1], p10[2] - p00[2]];
                let dv = [p01[0] - p00[0], p01[1] - p00[1], p01[2] - p00[2]];
                let n = [
                    du[1] * dv[2] - du[2] * dv[1],
                    du[2] * dv[0] - du[0] * dv[2],
                    du[0] * dv[1] - du[1] * dv[0],
                ];
                let n_len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                let g00 = du[0] * du[0] + du[1] * du[1] + du[2] * du[2];
                let g01 = du[0] * dv[0] + du[1] * dv[1] + du[2] * dv[2];
                let g11 = dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2];
                let det = g00 * g11 - g01 * g01;
                if n_len > 1.0e-12 * scale * scale && det > 1.0e-24 * g00 * g11 {
                    let inv_det = 1.0 / det;
                    return SurfaceKind::Planar {
                        origin: p00,
                        du,
                        dv,
                        unit_normal: [n[0] / n_len, n[1] / n_len, n[2] / n_len],
                        inv_gram: [
                            [g11 * inv_det, -g01 * inv_det],
                            [-g01 * inv_det, g00 * inv_det],
                        ],
                    };
                }
            }
            return SurfaceKind::Bilinear { p00, p10, p01, p11 };
        }
    }
    let Some(h00) = rows.first().and_then(|r| r.first()).copied() else {
        return SurfaceKind::General;
    };
    let origin = if h00.w != 0.0 && h00.w.is_finite() {
        [h00.x / h00.w, h00.y / h00.w, h00.z / h00.w]
    } else {
        [0.0, 0.0, 0.0]
    };
    let mut cp = [[0.0_f64; 4]; 16];
    for (row, cp_row) in rows.iter().zip(cp.chunks_exact_mut(4)) {
        for (h, cp_slot) in row.iter().zip(cp_row.iter_mut()) {
            *cp_slot = [
                h.x - h.w * origin[0],
                h.y - h.w * origin[1],
                h.z - h.w * origin[2],
                h.w,
            ];
        }
    }
    SurfaceKind::Bezier {
        du: deg_u as u8,
        dv: deg_v as u8,
        origin,
        cp,
    }
}

#[inline(always)]
fn lerp4(a: [f64; 4], b: [f64; 4], s: f64, t: f64) -> [f64; 4] {
    [
        s * a[0] + t * b[0],
        s * a[1] + t * b[1],
        s * a[2] + t * b[2],
        s * a[3] + t * b[3],
    ]
}

#[inline(always)]
fn sub4(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]]
}

#[inline(always)]
fn scale4(a: [f64; 4], k: f64) -> [f64; 4] {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}

/// 1D De Casteljau evaluation of value (degree 1..=3).
#[inline(always)]
fn dc0(deg: u8, c: &[[f64; 4]; 4], t: f64) -> [f64; 4] {
    let s = 1.0 - t;
    match deg {
        1 => lerp4(c[0], c[1], s, t),
        2 => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            lerp4(a0, a1, s, t)
        }
        _ => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let a2 = lerp4(c[2], c[3], s, t);
            let b0 = lerp4(a0, a1, s, t);
            let b1 = lerp4(a1, a2, s, t);
            lerp4(b0, b1, s, t)
        }
    }
}

/// 1D De Casteljau evaluation of `(value, first_derivative)` (degree 1..=3).
/// Computes derivatives from differences of adjacent intermediate points,
/// matching De Boor conditioning without large-coordinate cancellation.
#[inline(always)]
fn dc1(deg: u8, c: &[[f64; 4]; 4], t: f64) -> ([f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    match deg {
        1 => (lerp4(c[0], c[1], s, t), sub4(c[1], c[0])),
        2 => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            (lerp4(a0, a1, s, t), scale4(sub4(a1, a0), 2.0))
        }
        _ => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let a2 = lerp4(c[2], c[3], s, t);
            let b0 = lerp4(a0, a1, s, t);
            let b1 = lerp4(a1, a2, s, t);
            (lerp4(b0, b1, s, t), scale4(sub4(b1, b0), 3.0))
        }
    }
}

/// 1D De Casteljau evaluation of `(value, d1, d2)` (degree 1..=3).
#[inline(always)]
fn dc2(deg: u8, c: &[[f64; 4]; 4], t: f64) -> ([f64; 4], [f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    match deg {
        1 => (lerp4(c[0], c[1], s, t), sub4(c[1], c[0]), [0.0; 4]),
        2 => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let d0 = sub4(c[1], c[0]);
            let d1 = sub4(c[2], c[1]);
            (
                lerp4(a0, a1, s, t),
                scale4(sub4(a1, a0), 2.0),
                scale4(sub4(d1, d0), 2.0),
            )
        }
        _ => {
            let a0 = lerp4(c[0], c[1], s, t);
            let a1 = lerp4(c[1], c[2], s, t);
            let a2 = lerp4(c[2], c[3], s, t);
            let b0 = lerp4(a0, a1, s, t);
            let b1 = lerp4(a1, a2, s, t);
            let da0 = sub4(a1, a0);
            let da1 = sub4(a2, a1);
            (
                lerp4(b0, b1, s, t),
                scale4(sub4(b1, b0), 3.0),
                scale4(sub4(da1, da0), 6.0),
            )
        }
    }
}

#[inline(always)]
fn eval_bezier_subs(
    du: u8,
    dv: u8,
    origin: [f64; 3],
    cp: &[[f64; 4]; 16],
    u: f64,
    v: f64,
) -> Point3 {
    let nu = (du as usize) + 1;
    let mut rows = [[0.0_f64; 4]; 4];
    for (row_slot, cp_row) in rows.iter_mut().take(nu).zip(cp.chunks_exact(4)) {
        if let [c0, c1, c2, c3] = *cp_row {
            *row_slot = dc0(dv, &[c0, c1, c2, c3], v);
        }
    }
    let h = dc0(du, &rows, u);
    let inv_w = 1.0 / h[3];
    Point3::new(
        origin[0] + h[0] * inv_w,
        origin[1] + h[1] * inv_w,
        origin[2] + h[2] * inv_w,
    )
}

#[inline(always)]
fn eval_bezier_ders1(
    du: u8,
    dv: u8,
    origin: [f64; 3],
    cp: &[[f64; 4]; 16],
    u: f64,
    v: f64,
) -> (Point3, Vector3, Vector3) {
    let nu = (du as usize) + 1;
    let mut r0 = [[0.0_f64; 4]; 4];
    let mut r1 = [[0.0_f64; 4]; 4];
    for ((r0_slot, r1_slot), cp_row) in r0
        .iter_mut()
        .zip(r1.iter_mut())
        .take(nu)
        .zip(cp.chunks_exact(4))
    {
        if let [c0, c1, c2, c3] = *cp_row {
            let (p, pv) = dc1(dv, &[c0, c1, c2, c3], v);
            *r0_slot = p;
            *r1_slot = pv;
        }
    }
    let (h, hu) = dc1(du, &r0, u);
    let hv = dc0(du, &r1, u);
    let inv_w = 1.0 / h[3];
    let dx = h[0] * inv_w;
    let dy = h[1] * inv_w;
    let dz = h[2] * inv_w;
    let su = Vector3::new(
        (hu[0] - hu[3] * dx) * inv_w,
        (hu[1] - hu[3] * dy) * inv_w,
        (hu[2] - hu[3] * dz) * inv_w,
    );
    let sv = Vector3::new(
        (hv[0] - hv[3] * dx) * inv_w,
        (hv[1] - hv[3] * dy) * inv_w,
        (hv[2] - hv[3] * dz) * inv_w,
    );
    (
        Point3::new(origin[0] + dx, origin[1] + dy, origin[2] + dz),
        su,
        sv,
    )
}

#[inline(always)]
fn eval_bezier_ders2(
    du: u8,
    dv: u8,
    origin: [f64; 3],
    cp: &[[f64; 4]; 16],
    u: f64,
    v: f64,
) -> (Point3, Vector3, Vector3, Vector3, Vector3, Vector3) {
    let nu = (du as usize) + 1;
    let mut r0 = [[0.0_f64; 4]; 4];
    let mut r1 = [[0.0_f64; 4]; 4];
    let mut r2 = [[0.0_f64; 4]; 4];
    for (((r0_slot, r1_slot), r2_slot), cp_row) in r0
        .iter_mut()
        .zip(r1.iter_mut())
        .zip(r2.iter_mut())
        .take(nu)
        .zip(cp.chunks_exact(4))
    {
        if let [c0, c1, c2, c3] = *cp_row {
            let (p, pv, pvv) = dc2(dv, &[c0, c1, c2, c3], v);
            *r0_slot = p;
            *r1_slot = pv;
            *r2_slot = pvv;
        }
    }
    let (h, hu, huu) = dc2(du, &r0, u);
    let (hv, huv) = dc1(du, &r1, u);
    let hvv = dc0(du, &r2, u);
    let inv_w = 1.0 / h[3];
    let dx = h[0] * inv_w;
    let dy = h[1] * inv_w;
    let dz = h[2] * inv_w;
    let sux = (hu[0] - hu[3] * dx) * inv_w;
    let suy = (hu[1] - hu[3] * dy) * inv_w;
    let suz = (hu[2] - hu[3] * dz) * inv_w;
    let svx = (hv[0] - hv[3] * dx) * inv_w;
    let svy = (hv[1] - hv[3] * dy) * inv_w;
    let svz = (hv[2] - hv[3] * dz) * inv_w;
    let suux = (huu[0] - 2.0 * hu[3] * sux - huu[3] * dx) * inv_w;
    let suuy = (huu[1] - 2.0 * hu[3] * suy - huu[3] * dy) * inv_w;
    let suuz = (huu[2] - 2.0 * hu[3] * suz - huu[3] * dz) * inv_w;
    let suvx = (huv[0] - hu[3] * svx - hv[3] * sux - huv[3] * dx) * inv_w;
    let suvy = (huv[1] - hu[3] * svy - hv[3] * suy - huv[3] * dy) * inv_w;
    let suvz = (huv[2] - hu[3] * svz - hv[3] * suz - huv[3] * dz) * inv_w;
    let svvx = (hvv[0] - 2.0 * hv[3] * svx - hvv[3] * dx) * inv_w;
    let svvy = (hvv[1] - 2.0 * hv[3] * svy - hvv[3] * dy) * inv_w;
    let svvz = (hvv[2] - 2.0 * hv[3] * svz - hvv[3] * dz) * inv_w;
    (
        Point3::new(origin[0] + dx, origin[1] + dy, origin[2] + dz),
        Vector3::new(sux, suy, suz),
        Vector3::new(svx, svy, svz),
        Vector3::new(suux, suuy, suuz),
        Vector3::new(suvx, suvy, suvz),
        Vector3::new(svvx, svvy, svvz),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use truck_geometry::prelude::BSplineSurface;

    fn assert_matches_nurbs(nurbs: NurbsSurface<Vector4>) -> Result<(), String> {
        const D0_TOL: f64 = 1.0e-12; // H-3: unit test D0 residual tolerance
        const D1_TOL: f64 = 1.0e-11; // H-3: unit test D1 residual tolerance
        const D2_TOL: f64 = 1.0e-10; // H-3: unit test D2 residual tolerance
        let fast = SharedSurface::from_nurbs(nurbs.clone());
        for &(u, v) in &[
            (0.0, 0.0),
            (0.23, 0.71),
            (0.5, 0.5),
            (0.87, 0.14),
            (1.0, 1.0),
        ] {
            let p0 = nurbs.subs(u, v);
            let p1 = fast.subs(u, v);
            let su0 = nurbs.uder(u, v);
            let sv0 = nurbs.vder(u, v);
            let suu0 = nurbs.uuder(u, v);
            let suv0 = nurbs.uvder(u, v);
            let svv0 = nurbs.vvder(u, v);
            let p_scale = 1.0 + p0.x.abs().max(p0.y.abs()).max(p0.z.abs());
            let d1_scale = 1.0 + su0.magnitude().max(sv0.magnitude());
            let d2_scale = 1.0 + suu0.magnitude().max(suv0.magnitude()).max(svv0.magnitude());
            assert!(
                (p0 - p1).magnitude() < D0_TOL * p_scale,
                "subs mismatch at ({u},{v})"
            );
            assert!(
                (su0 - fast.uder(u, v)).magnitude() < D1_TOL * d1_scale,
                "uder mismatch at ({u},{v})"
            );
            assert!(
                (sv0 - fast.vder(u, v)).magnitude() < D1_TOL * d1_scale,
                "vder mismatch at ({u},{v})"
            );
            assert!(
                (suu0 - fast.uuder(u, v)).magnitude() < D2_TOL * d2_scale,
                "uuder mismatch at ({u},{v})"
            );
            assert!(
                (suv0 - fast.uvder(u, v)).magnitude() < D2_TOL * d2_scale,
                "uvder mismatch at ({u},{v})"
            );
            assert!(
                (svv0 - fast.vvder(u, v)).magnitude() < D2_TOL * d2_scale,
                "vvder mismatch at ({u},{v})"
            );
            let d1 = fast.ders(1, u, v);
            let mut d1_rows = d1.slice_iter();
            let Some([d1_00, d1_01, ..]) = d1_rows.next() else {
                return Err("missing d1 row 0".to_string());
            };
            let Some([d1_10, ..]) = d1_rows.next() else {
                return Err("missing d1 row 1".to_string());
            };
            assert!((*d1_00 - p0.to_vec()).magnitude() < D0_TOL * p_scale);
            assert!((*d1_10 - su0).magnitude() < D1_TOL * d1_scale);
            assert!((*d1_01 - sv0).magnitude() < D1_TOL * d1_scale);
            let d2 = fast.ders(2, u, v);
            let mut d2_rows = d2.slice_iter();
            let Some([_, _, d2_02, ..]) = d2_rows.next() else {
                return Err("missing d2 row 0".to_string());
            };
            let Some([_, d2_11, ..]) = d2_rows.next() else {
                return Err("missing d2 row 1".to_string());
            };
            let Some([d2_20, ..]) = d2_rows.next() else {
                return Err("missing d2 row 2".to_string());
            };
            assert!((*d2_20 - suu0).magnitude() < D2_TOL * d2_scale);
            assert!((*d2_11 - suv0).magnitude() < D2_TOL * d2_scale);
            assert!((*d2_02 - svv0).magnitude() < D2_TOL * d2_scale);
            assert!(
                (nurbs.normal(u, v) - fast.normal(u, v)).magnitude() < D1_TOL,
                "normal mismatch at ({u},{v})"
            );
            let query = p0 + nurbs.normal(u, v) * 0.05;
            let found = fast
                .search_nearest_parameter(query, Some((u, v)), 30)
                .ok_or_else(|| "nearest parameter converges".to_string())?;
            const NEAR_UV_TOL: f64 = 1.0e-8; // H-3: unit test nearest UV tolerance
            assert!(
                (found.0 - u).abs() < NEAR_UV_TOL && (found.1 - v).abs() < NEAR_UV_TOL,
                "nearest mismatch: got {found:?}, expected ({u},{v})"
            );
        }
        Ok(())
    }

    #[test]
    fn fast_surface_matches_nurbs_for_planar_bilinear_and_rational_beziers() -> Result<(), String> {
        // Planar parallelogram
        let planar = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(1.0, 2.0, 3.0, 1.0),
                    Vector4::new(1.0, 5.0, 3.0, 1.0),
                ],
                vec![
                    Vector4::new(4.0, 2.0, 4.0, 1.0),
                    Vector4::new(4.0, 5.0, 4.0, 1.0),
                ],
            ],
        ));
        assert!(matches!(
            SharedSurface::from_nurbs(planar.clone()).kind,
            SurfaceKind::Planar { .. }
        ));
        assert_matches_nurbs(planar)?;

        // Twisted bilinear quad
        let bilinear = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(0.0, 0.0, 0.0, 1.0),
                    Vector4::new(0.0, 2.0, 0.2, 1.0),
                ],
                vec![
                    Vector4::new(2.0, 0.0, 0.3, 1.0),
                    Vector4::new(2.0, 2.0, 0.0, 1.0),
                ],
            ],
        ));
        assert!(matches!(
            SharedSurface::from_nurbs(bilinear.clone()).kind,
            SurfaceKind::Bilinear { .. }
        ));
        assert_matches_nurbs(bilinear)?;

        // Rational (2, 1) quarter cylinder
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let cyl = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(2), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(1.0, 0.0, 0.0, 1.0),
                    Vector4::new(1.0, 0.0, 3.0, 1.0),
                ],
                vec![Vector4::new(w, w, 0.0, w), Vector4::new(w, w, 3.0 * w, w)],
                vec![
                    Vector4::new(0.0, 1.0, 0.0, 1.0),
                    Vector4::new(0.0, 1.0, 3.0, 1.0),
                ],
            ],
        ));
        assert!(matches!(
            SharedSurface::from_nurbs(cyl.clone()).kind,
            SurfaceKind::Bezier { du: 2, dv: 1, .. }
        ));
        assert_matches_nurbs(cyl)?;

        // Rational (3, 1) loft band
        let ruled = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(3), KnotVec::bezier_knot(1)),
            vec![
                vec![
                    Vector4::new(0.0, 0.0, 0.0, 1.0),
                    Vector4::new(0.0, 0.0, 2.0, 1.0),
                ],
                vec![
                    Vector4::new(1.0, 0.4, 0.2, 1.1),
                    Vector4::new(1.0, 0.6, 2.2, 1.0),
                ],
                vec![
                    Vector4::new(2.0, 0.9, 0.1, 0.9),
                    Vector4::new(2.0, 0.8, 2.1, 1.2),
                ],
                vec![
                    Vector4::new(3.0, 0.2, 0.0, 1.0),
                    Vector4::new(3.0, 0.1, 2.0, 1.0),
                ],
            ],
        ));
        assert!(matches!(
            SharedSurface::from_nurbs(ruled.clone()).kind,
            SurfaceKind::Bezier { du: 3, dv: 1, .. }
        ));
        assert_matches_nurbs(ruled)?;

        // Rational (3, 3) bicubic patch at large world offset (tests cancellation conditioning)
        let mut grid = Vec::new();
        for i in 0..4 {
            let mut row = Vec::new();
            for j in 0..4 {
                let x = -1700.0 + i as f64;
                let y = 500.0 + j as f64;
                let z = 870.0 + 0.2 * ((i * j) as f64) + 0.1 * ((i + j) as f64).sin();
                let wt = 1.0 + 0.05 * ((i + 2 * j) as f64);
                row.push(Vector4::new(x * wt, y * wt, z * wt, wt));
            }
            grid.push(row);
        }
        let bicubic = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(3), KnotVec::bezier_knot(3)),
            grid,
        ));
        assert!(matches!(
            SharedSurface::from_nurbs(bicubic.clone()).kind,
            SurfaceKind::Bezier { du: 3, dv: 3, .. }
        ));
        assert_matches_nurbs(bicubic)?;

        // Multi-span rational (3, 3) surface with skewed knots -> MultiSpanBezier
        let ku = KnotVec::from(vec![0.0, 0.0, 0.0, 0.0, 0.01, 0.4, 1.0, 1.0, 1.0, 1.0]);
        let kv = KnotVec::from(vec![0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0]);
        let cu = ku.len() - 4;
        let cv = kv.len() - 4;
        let mut ms_grid = Vec::new();
        for i in 0..cu {
            let mut row = Vec::new();
            for j in 0..cv {
                let x = -800.0 + 10.0 * (i as f64);
                let y = 200.0 + 8.0 * (j as f64);
                let z = 150.0 + 0.3 * ((i * j) as f64).sin() + 0.1 * (i as f64);
                let wt = 1.0 + 0.04 * ((i + j) as f64);
                row.push(Vector4::new(x * wt, y * wt, z * wt, wt));
            }
            ms_grid.push(row);
        }
        let multispan = NurbsSurface::new(BSplineSurface::new((ku, kv), ms_grid));
        assert!(matches!(
            SharedSurface::from_nurbs(multispan.clone()).kind,
            SurfaceKind::MultiSpanBezier { .. }
        ));
        assert_matches_nurbs(multispan)
    }

    #[test]
    fn rotated_planar_parallelogram_is_affine_planar() {
        // Rotating a 10x10 square by an arbitrary orthonormal frame introduces
        // ~1 ULP non-zero exact orient3d while staying a parallelogram to 1e-12.
        let ux = [
            0.7589622509833059_f64,
            0.5759964666592057,
            -0.30365172810057234,
        ];
        let uy = [
            -0.5018310054232997_f64,
            0.8145863469102353,
            0.29088610386760966,
        ];
        let origin = [1.234_f64, -2.345, 3.456];
        let pt = |s: f64, t: f64| {
            Vector4::new(
                origin[0] + s * ux[0] + t * uy[0],
                origin[1] + s * ux[1] + t * uy[1],
                origin[2] + s * ux[2] + t * uy[2],
                1.0,
            )
        };
        let surf = NurbsSurface::new(BSplineSurface::new(
            (KnotVec::bezier_knot(1), KnotVec::bezier_knot(1)),
            vec![
                vec![pt(0.0, 0.0), pt(0.0, 10.0)],
                vec![pt(10.0, 0.0), pt(10.0, 10.0)],
            ],
        ));
        let fast = SharedSurface::from_nurbs(surf);
        assert!(fast.is_planar());
        assert!(fast.is_affine_planar());
    }
}
