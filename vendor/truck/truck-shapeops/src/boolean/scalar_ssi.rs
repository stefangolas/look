#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! M3: Analytic Parametric–Implicit Scalar SSI (Theorem 4.3).
//!
//! When a rational B-spline surface `S(u, v) = A(u, v) / W(u, v)` (`W > 0`)
//! intersects an analytic surface on polynomial `F(x) = 0` of degree
//! `m ∈ {1, 2, 2, 2, 4}` (plane, sphere, cylinder, cone, torus), the
//! homogenized composition
//!
//! ```text
//! G(u, v) = W(u, v)^m * F(A(u, v) / W(u, v))
//! ```
//!
//! is an exact 2-D scalar Bernstein polynomial on each lazily extracted span
//! (`B = E_u P E_v^T`, Proposition 1.4) with identical zero set on the
//! restriction. This provides:
//! 1. Exact convex-hull span disjointness culling (and extraneous cone-nappe
//!    exclusion via the axial polynomial `H(u, v) = (A - W * apex) · axis`).
//! 2. 2-D Bernstein subdivision for interior closed loops and critical zeros
//!    (`G = 0 ∧ G_u = 0`).
//! 3. Fast 2-D UV scalar continuation (`march_scalar_ssi`) avoiding 4×4 Newton
//!    solves when marching a rational surface against an analytic implicit
//!    carrier, while preserving exact fallback to general 4-D marching.

use truck_base::cgmath64::{InnerSpace, Point3, Vector3};
use truck_geometry::prelude::ParametricSurface3D;

use super::carrier_spline::SeparableExtractor;
use super::float_march::{
    MarchOutcome, MarchPoint, MarchStepConfig, MarchStop, H_MAX, MAX_STEPS, SINGULAR_SIN, TURN_MAX,
};
use super::nary::RationalNet;
use super::result_table::{cross, dot, norm, scale, sub, FaceCarrier};

/// Analytic implicit surface `F(x) = 0` of polynomial degree `m ∈ {1, 2, 4}`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ImplicitSurface {
    /// Plane `n · (x - o) = 0` (degree 1, unit normal `n`).
    Plane {
        /// Point on the plane.
        origin: [f64; 3],
        /// Unit plane normal.
        normal: [f64; 3],
    },
    /// Sphere `‖x - c‖² - R² = 0` (degree 2).
    Sphere {
        /// Sphere center.
        center: [f64; 3],
        /// Sphere radius.
        radius: f64,
    },
    /// Circular cylinder `‖(x - o) - ((x - o)·a)a‖² - R² = 0` (degree 2, unit axis `a`).
    Cylinder {
        /// Point on the cylinder axis.
        origin: [f64; 3],
        /// Unit cylinder axis direction.
        axis: [f64; 3],
        /// Cylinder radius.
        radius: f64,
    },
    /// Single-nappe circular cone `cos²(α) ‖x - p‖² - ((x - p)·a)² = 0` with
    /// valid nappe `(x - p)·a >= 0` (degree 2, unit axis `a`).
    Cone {
        /// Cone apex point.
        apex: [f64; 3],
        /// Unit cone axis pointing into the valid nappe.
        axis: [f64; 3],
        /// Half-opening angle in radians.
        half_angle: f64,
    },
    /// Ring/spindle torus `(‖x - c‖² + R² - r²)² - 4 R² (‖x - c‖² - ((x - c)·a)²) = 0`
    /// (degree 4, unit axis `a`).
    Torus {
        /// Torus center.
        center: [f64; 3],
        /// Unit torus symmetry axis.
        axis: [f64; 3],
        /// Major radius (center to tube centerline).
        major_radius: f64,
        /// Minor radius (tube cross-section radius).
        minor_radius: f64,
    },
}

impl ImplicitSurface {
    /// Converts a live analytic [`FaceCarrier`] into its implicit equation.
    /// Returns `None` for non-analytic (`Rational`, `Faceted`) carriers.
    pub fn from_carrier(carrier: &FaceCarrier) -> Option<Self> {
        match *carrier {
            FaceCarrier::Plane { origin, normal, .. } => Some(Self::Plane { origin, normal }),
            FaceCarrier::Sphere { center, radius, .. } => Some(Self::Sphere { center, radius }),
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                ..
            } => Some(Self::Cylinder {
                origin,
                axis,
                radius,
            }),
            FaceCarrier::Cone {
                apex,
                axis,
                half_angle,
                ..
            } => Some(Self::Cone {
                apex,
                axis,
                half_angle,
            }),
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                ..
            } => Some(Self::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            }),
            FaceCarrier::Rational { .. } | FaceCarrier::Faceted => None,
        }
    }

    /// Polynomial degree `m` of `F(x)`.
    #[inline]
    pub const fn degree(&self) -> usize {
        match self {
            Self::Plane { .. } => 1,
            Self::Sphere { .. } | Self::Cylinder { .. } | Self::Cone { .. } => 2,
            Self::Torus { .. } => 4,
        }
    }

    /// Evaluates the exact polynomial implicit value `F(p)`.
    #[inline]
    pub fn eval(&self, p: [f64; 3]) -> f64 {
        match *self {
            Self::Plane { origin, normal } => dot(sub(p, origin), normal),
            Self::Sphere { center, radius } => {
                let d = sub(p, center);
                dot(d, d) - radius * radius
            }
            Self::Cylinder {
                origin,
                axis,
                radius,
            } => {
                let d = sub(p, origin);
                let h = dot(d, axis);
                dot(d, d) - h * h - radius * radius
            }
            Self::Cone {
                apex,
                axis,
                half_angle,
            } => {
                let d = sub(p, apex);
                let h = dot(d, axis);
                let c = half_angle.cos();
                c * c * dot(d, d) - h * h
            }
            Self::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            } => {
                let d = sub(p, center);
                let h = dot(d, axis);
                let d2 = dot(d, d);
                let q = d2 + major_radius * major_radius - minor_radius * minor_radius;
                q * q - 4.0 * major_radius * major_radius * (d2 - h * h)
            }
        }
    }

    /// Evaluates `(F(p), ∇F(p))`.
    #[inline]
    pub fn eval_and_grad(&self, p: [f64; 3]) -> (f64, [f64; 3]) {
        match *self {
            Self::Plane { origin, normal } => (dot(sub(p, origin), normal), normal),
            Self::Sphere { center, radius } => {
                let d = sub(p, center);
                let val = dot(d, d) - radius * radius;
                (val, scale(d, 2.0))
            }
            Self::Cylinder {
                origin,
                axis,
                radius,
            } => {
                let d = sub(p, origin);
                let h = dot(d, axis);
                let rad = sub(d, scale(axis, h));
                let val = dot(rad, rad) - radius * radius;
                (val, scale(rad, 2.0))
            }
            Self::Cone {
                apex,
                axis,
                half_angle,
            } => {
                let d = sub(p, apex);
                let h = dot(d, axis);
                let c2 = half_angle.cos().powi(2);
                let val = c2 * dot(d, d) - h * h;
                let grad = sub(scale(d, 2.0 * c2), scale(axis, 2.0 * h));
                (val, grad)
            }
            Self::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            } => {
                let d = sub(p, center);
                let h = dot(d, axis);
                let d2 = dot(d, d);
                let r2 = major_radius * major_radius;
                let q = d2 + r2 - minor_radius * minor_radius;
                let rad = sub(d, scale(axis, h));
                let val = q * q - 4.0 * r2 * dot(rad, rad);
                let grad = sub(scale(d, 4.0 * q), scale(rad, 8.0 * r2));
                (val, grad)
            }
        }
    }

    /// Signed distance-like geometric residual (in model units) for convergence
    /// checks: `|F(p)| / ‖∇F(p)‖` (exact signed distance for planes).
    #[inline]
    pub fn geometric_residual(&self, p: [f64; 3]) -> f64 {
        let (f, g) = self.eval_and_grad(p);
        let gn = norm(g);
        const GRAD_FLOOR: f64 = 1.0e-30; // H-3: subnormal gradient norm floor for micro-torus
        if gn > GRAD_FLOOR {
            f.abs() / gn
        } else {
            f.abs()
        }
    }

    /// Excludes extraneous algebraic sheets (the opposite nappe `(p - apex)·a < 0`
    /// of a circular cone).
    #[inline]
    pub fn in_valid_sheet(&self, p: [f64; 3], tol: f64) -> bool {
        match *self {
            Self::Cone { apex, axis, .. } => dot(sub(p, apex), axis) >= -tol,
            Self::Plane { .. }
            | Self::Sphere { .. }
            | Self::Cylinder { .. }
            | Self::Torus { .. } => true,
        }
    }
}

/// 2-D scalar Bernstein polynomial over `[0, 1]^2` of degree `(du, dv)`,
/// stored row-major: `coeffs[i * (dv + 1) + j]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Bernstein2D {
    /// Degree in `u`.
    pub du: usize,
    /// Degree in `v`.
    pub dv: usize,
    /// Row-major Bernstein coefficients (`len == (du + 1) * (dv + 1)`).
    pub coeffs: Vec<f64>,
}

impl Bernstein2D {
    /// Creates a new 2-D Bernstein polynomial from row-major coefficients.
    pub fn new(du: usize, dv: usize, coeffs: Vec<f64>) -> Option<Self> {
        if coeffs.len() == (du + 1).checked_mul(dv + 1)? {
            Some(Self { du, dv, coeffs })
        } else {
            None
        }
    }

    /// Zero polynomial of degree `(du, dv)`.
    pub fn zeros(du: usize, dv: usize) -> Self {
        Self {
            du,
            dv,
            coeffs: vec![0.0; (du + 1) * (dv + 1)],
        }
    }

    /// Reads coefficient `(i, j)`.
    #[inline]
    pub fn get(&self, i: usize, j: usize) -> f64 {
        self.coeffs
            .get(i * (self.dv + 1) + j)
            .copied()
            .unwrap_or(0.0)
    }

    /// Convex-hull minimum and maximum coefficient `(min, max)`.
    pub fn range(&self) -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &c in &self.coeffs {
            lo = lo.min(c);
            hi = hi.max(c);
        }
        (lo, hi)
    }

    /// Componentwise addition of two same-degree polynomials.
    pub fn add(&self, other: &Self) -> Option<Self> {
        if self.du != other.du || self.dv != other.dv {
            return None;
        }
        let coeffs = self
            .coeffs
            .iter()
            .zip(other.coeffs.iter())
            .map(|(a, b)| a + b)
            .collect();
        Some(Self {
            du: self.du,
            dv: self.dv,
            coeffs,
        })
    }

    /// Componentwise subtraction of two same-degree polynomials.
    pub fn sub(&self, other: &Self) -> Option<Self> {
        if self.du != other.du || self.dv != other.dv {
            return None;
        }
        let coeffs = self
            .coeffs
            .iter()
            .zip(other.coeffs.iter())
            .map(|(a, b)| a - b)
            .collect();
        Some(Self {
            du: self.du,
            dv: self.dv,
            coeffs,
        })
    }

    /// Scalar multiplication.
    pub fn scale(&self, k: f64) -> Self {
        Self {
            du: self.du,
            dv: self.dv,
            coeffs: self.coeffs.iter().map(|&c| c * k).collect(),
        }
    }

    /// Exact 2-D Bernstein product of degree `(self.du + other.du, self.dv + other.dv)`.
    pub fn mul(&self, other: &Self) -> Self {
        let du = self.du + other.du;
        let dv = self.dv + other.dv;
        let mut out = vec![0.0_f64; (du + 1) * (dv + 1)];
        let bu1 = binomial_row(self.du);
        let bu2 = binomial_row(other.du);
        let bu_out = binomial_row(du);
        let bv1 = binomial_row(self.dv);
        let bv2 = binomial_row(other.dv);
        let bv_out = binomial_row(dv);
        for (i1, &w_bu1) in bu1.iter().enumerate() {
            for (i2, &w_bu2) in bu2.iter().enumerate() {
                let ku = i1 + i2;
                let Some(&w_bu_out) = bu_out.get(ku) else {
                    continue;
                };
                let wu = (w_bu1 * w_bu2) / w_bu_out;
                for j1 in 0..=self.dv {
                    let a = self.get(i1, j1);
                    if a == 0.0 {
                        continue;
                    }
                    let awu = a * wu;
                    for j2 in 0..=other.dv {
                        let b = other.get(i2, j2);
                        if b == 0.0 {
                            continue;
                        }
                        let kv = j1 + j2;
                        let (Some(&w_bv1), Some(&w_bv2), Some(&w_bv_out)) =
                            (bv1.get(j1), bv2.get(j2), bv_out.get(kv))
                        else {
                            continue;
                        };
                        let wv = (w_bv1 * w_bv2) / w_bv_out;
                        if let Some(slot) = out.get_mut(ku * (dv + 1) + kv) {
                            *slot += awu * b * wv;
                        }
                    }
                }
            }
        }
        Self {
            du,
            dv,
            coeffs: out,
        }
    }

    /// Exact partial derivative `∂G/∂u` of degree `(du - 1, dv)` (or zero if `du == 0`).
    pub fn deriv_u(&self) -> Self {
        if self.du == 0 {
            return Self::zeros(0, self.dv);
        }
        let d = self.du as f64;
        let mut coeffs = vec![0.0_f64; self.du * (self.dv + 1)];
        for (i, row) in coeffs.chunks_exact_mut(self.dv + 1).enumerate() {
            for (j, slot) in row.iter_mut().enumerate() {
                *slot = d * (self.get(i + 1, j) - self.get(i, j));
            }
        }
        Self {
            du: self.du - 1,
            dv: self.dv,
            coeffs,
        }
    }

    /// Exact partial derivative `∂G/∂v` of degree `(du, dv - 1)` (or zero if `dv == 0`).
    pub fn deriv_v(&self) -> Self {
        if self.dv == 0 {
            return Self::zeros(self.du, 0);
        }
        let d = self.dv as f64;
        let mut coeffs = vec![0.0_f64; (self.du + 1) * self.dv];
        for (i, row) in coeffs.chunks_exact_mut(self.dv).enumerate() {
            for (j, slot) in row.iter_mut().enumerate() {
                *slot = d * (self.get(i, j + 1) - self.get(i, j));
            }
        }
        Self {
            du: self.du,
            dv: self.dv - 1,
            coeffs,
        }
    }

    /// Evaluates `G(xi, eta)` via exact 2-D de Casteljau.
    pub fn eval(&self, xi: f64, eta: f64) -> f64 {
        let mut col = Vec::with_capacity(self.du + 1);
        let mut row_buf = vec![0.0_f64; self.dv + 1];
        for row in self.coeffs.chunks_exact(self.dv + 1) {
            row_buf.copy_from_slice(row);
            col.push(de_casteljau_1d(&mut row_buf, eta));
        }
        de_casteljau_1d(&mut col, xi)
    }

    /// Subdivides along `u` at `0.5` via de Casteljau, returning `(left, right)`.
    pub fn subdivide_u_half(&self) -> (Self, Self) {
        let mu = self.du + 1;
        let mv = self.dv + 1;
        let mut left = vec![0.0_f64; mu * mv];
        let mut right = vec![0.0_f64; mu * mv];
        let mut work = vec![0.0_f64; mu];
        for j in 0..mv {
            for (i, slot) in work.iter_mut().enumerate() {
                *slot = self.get(i, j);
            }
            let (l_col, r_col) = de_casteljau_split_half(&work);
            for (i, (&lc, &rc)) in l_col.iter().zip(r_col.iter()).enumerate() {
                if let Some(slot) = left.get_mut(i * mv + j) {
                    *slot = lc;
                }
                if let Some(slot) = right.get_mut(i * mv + j) {
                    *slot = rc;
                }
            }
        }
        (
            Self {
                du: self.du,
                dv: self.dv,
                coeffs: left,
            },
            Self {
                du: self.du,
                dv: self.dv,
                coeffs: right,
            },
        )
    }

    /// Subdivides along `v` at `0.5` via de Casteljau, returning `(bottom, top)`.
    pub fn subdivide_v_half(&self) -> (Self, Self) {
        let mu = self.du + 1;
        let mv = self.dv + 1;
        let mut bot = vec![0.0_f64; mu * mv];
        let mut top = vec![0.0_f64; mu * mv];
        for ((src, bot_row), top_row) in self
            .coeffs
            .chunks_exact(mv)
            .zip(bot.chunks_exact_mut(mv))
            .zip(top.chunks_exact_mut(mv))
        {
            let (l_row, r_row) = de_casteljau_split_half(src);
            bot_row.copy_from_slice(&l_row);
            top_row.copy_from_slice(&r_row);
        }
        (
            Self {
                du: self.du,
                dv: self.dv,
                coeffs: bot,
            },
            Self {
                du: self.du,
                dv: self.dv,
                coeffs: top,
            },
        )
    }
}

/// Exact homogenized scalar composition `G(u, v) = W^m F(A/W)` on one Bézier span.
#[derive(Clone, Debug)]
pub struct ScalarBernsteinSpan {
    /// Exact scalar Bernstein polynomial `G(u, v)` over span-local `[0, 1]^2`.
    pub g: Bernstein2D,
    /// Optional valid-sheet polynomial `H(u, v) >= 0` (used to exclude the
    /// opposite nappe of a circular cone).
    pub valid_sheet: Option<Bernstein2D>,
    /// Whether every span control weight `W_{i,j}` is strictly positive.
    pub all_weights_positive: bool,
}

impl ScalarBernsteinSpan {
    /// Certified convex-hull disjointness check on this span (Theorem 4.3).
    ///
    /// Returns `true` ONLY when either:
    /// - `G(u, v)` has strict constant sign over `[0, 1]^2`, or
    /// - `valid_sheet` (`H(u, v)`) is strictly negative over `[0, 1]^2`
    ///   (entire span lies on the extraneous cone nappe).
    ///
    /// Requires `all_weights_positive` so homogeneous `G = 0` coincides with
    /// Cartesian `F(A/W) = 0`.
    pub fn is_disjoint(&self, eps: f64) -> bool {
        if !self.all_weights_positive {
            return false;
        }
        let (lo, hi) = self.g.range();
        if lo > eps || hi < -eps {
            return true;
        }
        if let Some(sheet) = &self.valid_sheet {
            let (_, s_hi) = sheet.range();
            if s_hi < -eps {
                return true;
            }
        }
        false
    }
}

/// Composes a span's homogeneous Bézier grid `grid[i][j] = [wx, wy, wz, w]`
/// with an analytic [`ImplicitSurface`] to produce the exact 2-D scalar
/// Bernstein polynomial `G(u, v) = W^m F(A/W)` (Theorem 4.3).
pub fn compose_implicit_bernstein(
    grid: &[Vec<[f64; 4]>],
    implicit: &ImplicitSurface,
) -> Option<ScalarBernsteinSpan> {
    let mu = grid.len();
    let mv = grid.first()?.len();
    if mv == 0 || grid.iter().any(|r| r.len() != mv) {
        return None;
    }
    let du = mu - 1;
    let dv = mv - 1;
    let n = mu * mv;
    let mut ax = Vec::with_capacity(n);
    let mut ay = Vec::with_capacity(n);
    let mut az = Vec::with_capacity(n);
    let mut w = Vec::with_capacity(n);
    let mut all_pos = true;
    for row in grid {
        for &h in row {
            if !h.iter().all(|c| c.is_finite()) {
                return None;
            }
            if !h[3].gt(&0.0) {
                all_pos = false;
            }
            ax.push(h[0]);
            ay.push(h[1]);
            az.push(h[2]);
            w.push(h[3]);
        }
    }
    let bx = Bernstein2D::new(du, dv, ax)?;
    let by = Bernstein2D::new(du, dv, ay)?;
    let bz = Bernstein2D::new(du, dv, az)?;
    let bw = Bernstein2D::new(du, dv, w)?;

    let shift = |origin: [f64; 3]| -> Option<[Bernstein2D; 3]> {
        Some([
            bx.sub(&bw.scale(origin[0]))?,
            by.sub(&bw.scale(origin[1]))?,
            bz.sub(&bw.scale(origin[2]))?,
        ])
    };
    let dot_dir = |v: &[Bernstein2D; 3], dir: [f64; 3]| -> Option<Bernstein2D> {
        v[0].scale(dir[0])
            .add(&v[1].scale(dir[1]))?
            .add(&v[2].scale(dir[2]))
    };
    let norm_sq = |v: &[Bernstein2D; 3]| -> Option<Bernstein2D> {
        v[0].mul(&v[0]).add(&v[1].mul(&v[1]))?.add(&v[2].mul(&v[2]))
    };

    match *implicit {
        ImplicitSurface::Plane { origin, normal } => {
            let d = shift(origin)?;
            let g = dot_dir(&d, normal)?;
            Some(ScalarBernsteinSpan {
                g,
                valid_sheet: None,
                all_weights_positive: all_pos,
            })
        }
        ImplicitSurface::Sphere { center, radius } => {
            let d = shift(center)?;
            let d2 = norm_sq(&d)?;
            let w2 = bw.mul(&bw);
            let g = d2.sub(&w2.scale(radius * radius))?;
            Some(ScalarBernsteinSpan {
                g,
                valid_sheet: None,
                all_weights_positive: all_pos,
            })
        }
        ImplicitSurface::Cylinder {
            origin,
            axis,
            radius,
        } => {
            let d = shift(origin)?;
            let d2 = norm_sq(&d)?;
            let h = dot_dir(&d, axis)?;
            let h2 = h.mul(&h);
            let w2 = bw.mul(&bw);
            let g = d2.sub(&h2)?.sub(&w2.scale(radius * radius))?;
            Some(ScalarBernsteinSpan {
                g,
                valid_sheet: None,
                all_weights_positive: all_pos,
            })
        }
        ImplicitSurface::Cone {
            apex,
            axis,
            half_angle,
        } => {
            let d = shift(apex)?;
            let d2 = norm_sq(&d)?;
            let h = dot_dir(&d, axis)?;
            let h2 = h.mul(&h);
            let c2 = half_angle.cos().powi(2);
            let g = d2.scale(c2).sub(&h2)?;
            Some(ScalarBernsteinSpan {
                g,
                valid_sheet: Some(h),
                all_weights_positive: all_pos,
            })
        }
        ImplicitSurface::Torus {
            center,
            axis,
            major_radius,
            minor_radius,
        } => {
            let d = shift(center)?;
            let d2 = norm_sq(&d)?;
            let h = dot_dir(&d, axis)?;
            let h2 = h.mul(&h);
            let w2 = bw.mul(&bw);
            let r2 = major_radius * major_radius;
            let q = d2.add(&w2.scale(r2 - minor_radius * minor_radius))?;
            let q2 = q.mul(&q);
            let rad2 = d2.sub(&h2)?;
            let rhs = w2.mul(&rad2).scale(4.0 * r2);
            let g = q2.sub(&rhs)?;
            Some(ScalarBernsteinSpan {
                g,
                valid_sheet: None,
                all_weights_positive: all_pos,
            })
        }
    }
}

/// One interior seed found by 2-D Bernstein subdivision (`G = 0 ∧ G_u = 0`),
/// capturing both interior closed loops and critical zeros (Morse saddles/touches).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScalarInteriorSeed {
    /// Global surface parameter `(u, v)`.
    pub uv: [f64; 2],
    /// Residual `|G(xi, eta)|` on the span polynomial.
    pub residual: f64,
    /// Whether `|G_v(xi, eta)|` is also near zero (critical / tangent point).
    pub is_critical: bool,
}

/// Isolates interior closed-loop and critical-zero candidates inside one span
/// via 2-D Bernstein subdivision on `(G = 0, G_u = 0)`.
///
/// Any smooth interior closed loop on `G = 0` achieves a vertical extremum
/// where `G_u = 0`, and every critical zero satisfies `G_u = G_v = 0`.
/// Therefore if this returns empty (with `all_weights_positive`), the span
/// contains no interior closed loops or critical zeros.
pub fn find_span_interior_seeds(
    span: &ScalarBernsteinSpan,
    u_range: (f64, f64),
    v_range: (f64, f64),
    max_depth: usize,
) -> Vec<ScalarInteriorSeed> {
    if span.is_disjoint(0.0) {
        super::witness::event("m3", "scalar_ssi_spans_culled");
        return Vec::new();
    }
    let gu_root = span.g.deriv_u();
    let gv_root = span.g.deriv_v();

    struct BoxItem {
        g: Bernstein2D,
        gu: Bernstein2D,
        sheet: Option<Bernstein2D>,
        u0: f64,
        u1: f64,
        v0: f64,
        v1: f64,
        depth: usize,
    }

    let mut stack = vec![BoxItem {
        g: span.g.clone(),
        gu: gu_root.clone(),
        sheet: span.valid_sheet.clone(),
        u0: 0.0,
        u1: 1.0,
        v0: 0.0,
        v1: 1.0,
        depth: 0,
    }];
    let mut seeds: Vec<ScalarInteriorSeed> = Vec::new();
    let scale = span
        .g
        .coeffs
        .iter()
        .fold(1.0_f64, |acc, &c| acc.max(c.abs()));
    let tol_g = 1.0e-10 * scale;

    while let Some(item) = stack.pop() {
        let (g_lo, g_hi) = item.g.range();
        if g_lo > tol_g || g_hi < -tol_g {
            continue;
        }
        let (gu_lo, gu_hi) = item.gu.range();
        if gu_lo > tol_g || gu_hi < -tol_g {
            continue;
        }
        if let Some(sheet) = &item.sheet {
            let (_, s_hi) = sheet.range();
            if s_hi < -1.0e-12 {
                continue;
            }
        }
        if item.depth >= max_depth {
            // Refine (G = 0, G_u = 0) with 2x2 Newton from the box center, and
            // if G_v is also small try refining the Morse critical system
            // (G_u = 0, G_v = 0) whose Hessian Jacobian is nonsingular at a
            // double root (Theorem 4.4).
            let mut xi = 0.5 * (item.u0 + item.u1);
            let mut eta = 0.5 * (item.v0 + item.v1);
            let guu_root = gu_root.deriv_u();
            let guv_root = gu_root.deriv_v();
            let gvv_root = gv_root.deriv_v();
            let mut crit_candidate = None;
            {
                let (mut cx, mut cy) = (xi, eta);
                for _ in 0..10 {
                    let f0 = gu_root.eval(cx, cy);
                    let f1 = gv_root.eval(cx, cy);
                    if f0.abs() <= 1.0e-13 * scale && f1.abs() <= 1.0e-13 * scale {
                        break;
                    }
                    let h00 = guu_root.eval(cx, cy);
                    let h01 = guv_root.eval(cx, cy);
                    let h11 = gvv_root.eval(cx, cy);
                    let det = h00 * h11 - h01 * h01;
                    if det.abs() <= 1.0e-18 * scale * scale {
                        break;
                    }
                    let dx = -(h11 * f0 - h01 * f1) / det;
                    let dy = -(-h01 * f0 + h00 * f1) / det;
                    cx += dx;
                    cy += dy;
                    if dx.abs() + dy.abs() < 1.0e-13 {
                        break;
                    }
                }
                if (0.0..=1.0).contains(&cx)
                    && (0.0..=1.0).contains(&cy)
                    && span.g.eval(cx, cy).abs() <= 1.0e-9 * scale
                    && gu_root.eval(cx, cy).abs() <= 1.0e-8 * scale
                    && gv_root.eval(cx, cy).abs() <= 1.0e-8 * scale
                {
                    crit_candidate = Some((cx, cy));
                }
            }
            if let Some((cx, cy)) = crit_candidate {
                xi = cx;
                eta = cy;
            } else {
                for _ in 0..12 {
                    let f0 = span.g.eval(xi, eta);
                    let f1 = gu_root.eval(xi, eta);
                    if f0.abs() <= 1.0e-12 * scale && f1.abs() <= 1.0e-12 * scale {
                        break;
                    }
                    let j00 = f1;
                    let j01 = gv_root.eval(xi, eta);
                    let j10 = guu_root.eval(xi, eta);
                    let j11 = guv_root.eval(xi, eta);
                    let det = j00 * j11 - j01 * j10;
                    if det.abs() <= 1.0e-18 * scale * scale {
                        let grad2 = j00 * j00 + j01 * j01;
                        if grad2 > 1.0e-24 * scale * scale {
                            xi -= f0 * j00 / grad2;
                            eta -= f0 * j01 / grad2;
                        }
                        break;
                    }
                    let dxi = -(j11 * f0 - j01 * f1) / det;
                    let deta = -(-j10 * f0 + j00 * f1) / det;
                    xi += dxi;
                    eta += deta;
                    if dxi.abs() + deta.abs() < 1.0e-12 {
                        break;
                    }
                }
            }
            if !(0.0..=1.0).contains(&xi) || !(0.0..=1.0).contains(&eta) {
                continue;
            }
            let res = span.g.eval(xi, eta).abs();
            if res > 1.0e-7 * scale {
                continue;
            }
            if let Some(sheet) = &span.valid_sheet {
                if sheet.eval(xi, eta) < -1.0e-9 * scale {
                    continue;
                }
            }
            let is_critical = gv_root.eval(xi, eta).abs() <= 1.0e-6 * scale;
            let u = u_range.0 + xi * (u_range.1 - u_range.0);
            let v = v_range.0 + eta * (v_range.1 - v_range.0);
            let dup = seeds.iter().any(|s| {
                let u_span = (u_range.1 - u_range.0).abs().max(f64::MIN_POSITIVE);
                let v_span = (v_range.1 - v_range.0).abs().max(f64::MIN_POSITIVE);
                (s.uv[0] - u).abs() <= 1.0e-5 * u_span // H-3: dimensionless UV fraction
                    && (s.uv[1] - v).abs() <= 1.0e-5 * v_span // H-3: dimensionless UV fraction
            });
            if !dup {
                seeds.push(ScalarInteriorSeed {
                    uv: [u, v],
                    residual: res,
                    is_critical,
                });
            }
            continue;
        }
        // Alternate split direction along u / v.
        if item.depth % 2 == 0 {
            let um = 0.5 * (item.u0 + item.u1);
            let (gl, gr) = item.g.subdivide_u_half();
            let (gul, gur) = item.gu.subdivide_u_half();
            let (sl, sr) = match &item.sheet {
                Some(s) => {
                    let (a, b) = s.subdivide_u_half();
                    (Some(a), Some(b))
                }
                None => (None, None),
            };
            stack.push(BoxItem {
                g: gr,
                gu: gur,
                sheet: sr,
                u0: um,
                u1: item.u1,
                v0: item.v0,
                v1: item.v1,
                depth: item.depth + 1,
            });
            stack.push(BoxItem {
                g: gl,
                gu: gul,
                sheet: sl,
                u0: item.u0,
                u1: um,
                v0: item.v0,
                v1: item.v1,
                depth: item.depth + 1,
            });
        } else {
            let vm = 0.5 * (item.v0 + item.v1);
            let (gb, gt) = item.g.subdivide_v_half();
            let (gub, gut) = item.gu.subdivide_v_half();
            let (sb, st) = match &item.sheet {
                Some(s) => {
                    let (a, b) = s.subdivide_v_half();
                    (Some(a), Some(b))
                }
                None => (None, None),
            };
            stack.push(BoxItem {
                g: gt,
                gu: gut,
                sheet: st,
                u0: item.u0,
                u1: item.u1,
                v0: vm,
                v1: item.v1,
                depth: item.depth + 1,
            });
            stack.push(BoxItem {
                g: gb,
                gu: gub,
                sheet: sb,
                u0: item.u0,
                u1: item.u1,
                v0: item.v0,
                v1: vm,
                depth: item.depth + 1,
            });
        }
    }
    seeds
}

/// Scans every span of a [`RationalNet`] against an [`ImplicitSurface`] using
/// lazy separable extraction (`B = E_u P E_v^T`), culling disjoint spans by
/// their exact Bernstein hull and returning `(active_spans, culled_spans, interior_seeds)`.
pub fn analyze_net_against_implicit(
    net: &RationalNet,
    implicit: &ImplicitSurface,
    max_subdiv_depth: usize,
) -> Option<(usize, usize, Vec<ScalarInteriorSeed>)> {
    let extractor = SeparableExtractor::from_net(net)?;
    let (nu, nv) = extractor.span_counts();
    let mut active = 0usize;
    let mut culled = 0usize;
    let mut seeds = Vec::new();
    for iu in 0..nu {
        for iv in 0..nv {
            let (grid, _all_pos) = extractor.extract_net_span_fp(net, iu, iv)?;
            let span = compose_implicit_bernstein(&grid, implicit)?;
            if span.is_disjoint(0.0) {
                super::witness::event("m3", "scalar_ssi_spans_culled");
                culled += 1;
                continue;
            }
            active += 1;
            let (u_range, v_range) = extractor.span_bounds(iu, iv)?;
            seeds.extend(find_span_interior_seeds(
                &span,
                u_range,
                v_range,
                max_subdiv_depth,
            ));
        }
    }
    Some((active, culled, seeds))
}

/// Corrects a UV point `(u, v)` onto `F(S(u, v)) = 0` constrained to a plane
/// orthogonal to `tangent_3d` passing through `anchor_3d`, using a tiny 2×2
/// Newton solve on `(F(S(u, v)) = 0, (S(u, v) - anchor_3d) · tangent_3d = 0)`.
fn correct_scalar_2d<S: ParametricSurface3D>(
    surface: &S,
    implicit: &ImplicitSurface,
    uv_hint: [f64; 2],
    anchor_3d: [f64; 3],
    tangent_3d: [f64; 3],
) -> Option<([f64; 2], Point3, f64)> {
    let mut u = uv_hint[0];
    let mut v = uv_hint[1];
    for _ in 0..16 {
        let ders = surface.ders(1, u, v);
        let mut rows = ders.slice_iter();
        let (Some(&[p_vec, sv_vec, ..]), Some(&[su_vec, ..])) = (rows.next(), rows.next()) else {
            return None;
        };
        let p = [p_vec.x, p_vec.y, p_vec.z];
        let su = [su_vec.x, su_vec.y, su_vec.z];
        let sv = [sv_vec.x, sv_vec.y, sv_vec.z];
        let (f, grad_f) = implicit.eval_and_grad(p);
        let plane = dot(sub(p, anchor_3d), tangent_3d);
        let g_norm = norm(grad_f);
        let geom_res = if g_norm > 1.0e-15 {
            f.abs() / g_norm
        } else {
            f.abs()
        };
        const GEOM_CONV: f64 = 1.0e-12; // H-3: Newton residual convergence floor
        if geom_res <= GEOM_CONV.max(128.0 * f64::EPSILON * norm(anchor_3d))
            && plane.abs() <= GEOM_CONV.max(128.0 * f64::EPSILON * norm(anchor_3d))
        {
            return Some(([u, v], Point3::new(p[0], p[1], p[2]), geom_res));
        }
        let j00 = dot(grad_f, su);
        let j01 = dot(grad_f, sv);
        let j10 = dot(tangent_3d, su);
        let j11 = dot(tangent_3d, sv);
        let det = j00 * j11 - j01 * j10;
        let row0_mag = j00.hypot(j01);
        let row1_mag = j10.hypot(j11);
        let det_min = 1.0e-18 * row0_mag * row1_mag; // H-3: dimensionless Jacobian condition floor
        if !det.is_finite() || row0_mag == 0.0 || row1_mag == 0.0 || det.abs() <= det_min {
            return None;
        }
        let du = -(j11 * f - j01 * plane) / det;
        let dv = -(-j10 * f + j00 * plane) / det;
        if !du.is_finite() || !dv.is_finite() {
            return None;
        }
        u += du;
        v += dv;
        if du.abs() + dv.abs() <= 1.0e-13 {
            let p_end = surface.subs(u, v);
            let res = implicit.geometric_residual([p_end.x, p_end.y, p_end.z]);
            return Some(([u, v], p_end, res));
        }
    }
    let p_end = surface.subs(u, v);
    let res = implicit.geometric_residual([p_end.x, p_end.y, p_end.z]);
    let res_tol = super::incidence::exact_at(&[[p_end.x, p_end.y, p_end.z]]);
    if res.is_finite() && res <= res_tol {
        Some(([u, v], p_end, res))
    } else {
        None
    }
}

/// Computes the unit 3-D intersection tangent and checks transversality between
/// parametric surface `S` at `(u, v)` and analytic implicit `F = 0`.
fn scalar_tangent_and_sin<S: ParametricSurface3D>(
    surface: &S,
    implicit: &ImplicitSurface,
    uv: [f64; 2],
) -> Option<(Vector3, f64, [f64; 3], [f64; 3])> {
    let ders = surface.ders(1, uv[0], uv[1]);
    let mut rows = ders.slice_iter();
    let (Some(&[p_vec, sv_vec, ..]), Some(&[su_vec, ..])) = (rows.next(), rows.next()) else {
        return None;
    };
    let p = [p_vec.x, p_vec.y, p_vec.z];
    let su = [su_vec.x, su_vec.y, su_vec.z];
    let sv = [sv_vec.x, sv_vec.y, sv_vec.z];
    let n0_raw = cross(su, sv);
    let n0_len = norm(n0_raw);
    let tan_scale = norm(su) * norm(sv);
    let tan_floor = 1.0e-14 * tan_scale; // H-3: dimensionless derivative cross ratio
    if !(n0_len > tan_floor && n0_len.is_finite()) {
        return None;
    }
    let n0 = scale(n0_raw, 1.0 / n0_len);
    let (_, grad_f) = implicit.eval_and_grad(p);
    let n1_len = norm(grad_f);
    if !(n1_len > 0.0 && n1_len.is_finite()) {
        return None;
    }
    let n1 = scale(grad_f, 1.0 / n1_len);
    let t_raw = cross(n0, n1);
    let sin = norm(t_raw);
    if sin < SINGULAR_SIN {
        return Some((Vector3::new(0.0, 0.0, 0.0), sin, su, sv));
    }
    let t = scale(t_raw, 1.0 / sin);
    Some((Vector3::new(t[0], t[1], t[2]), sin, su, sv))
}

/// Maps a 3-D displacement `dp` into the surface's tangent plane `(du, dv)` via
/// the 2×2 first fundamental form `I`.
fn project_step_to_uv(dp: [f64; 3], su: [f64; 3], sv: [f64; 3]) -> Option<[f64; 2]> {
    let g00 = dot(su, su);
    let g01 = dot(su, sv);
    let g11 = dot(sv, sv);
    let det = g00 * g11 - g01 * g01;
    let g_floor = 1.0e-18 * g00 * g11; // H-3: dimensionless metric determinant floor
    if !(det.is_finite() && g00 > 0.0 && g11 > 0.0 && det > g_floor) {
        return None;
    }
    let r0 = dot(dp, su);
    let r1 = dot(dp, sv);
    Some([(g11 * r0 - g01 * r1) / det, (-g01 * r0 + g00 * r1) / det])
}

/// Walks an intersection curve between a parametric surface `S` and an
/// analytic [`ImplicitSurface`] directly in 2-D UV space (Theorem 4.3),
/// projecting each point onto the partner analytic chart via `project_partner`.
///
/// Emits the exact same [`MarchOutcome`] schema as `float_march::march_intersection_with`
/// so callers can swap or fall back seamlessly.
pub fn march_scalar_ssi<S, FL, FR, FP>(
    surface: &S,
    implicit: &ImplicitSurface,
    start: ([f64; 2], [f64; 2]),
    direction: Vector3,
    predicates: (FL, FR, FP),
    step: (f64, MarchStepConfig),
) -> MarchOutcome
where
    S: ParametricSurface3D,
    FL: Fn([f64; 2]) -> bool,
    FR: Fn([f64; 2]) -> bool,
    FP: Fn(Point3) -> Option<[f64; 2]>,
{
    let (start_uv, start_partner_uv) = start;
    let (inside_left, inside_right, project_partner) = predicates;
    let (tau_in, config) = step;
    super::witness::event("m3", "scalar_ssi_calls");
    let p0 = surface.subs(start_uv[0], start_uv[1]);
    let res0 = implicit.geometric_residual([p0.x, p0.y, p0.z]);
    if !res0.is_finite() || res0 > tau_in || !implicit.in_valid_sheet([p0.x, p0.y, p0.z], tau_in) {
        return MarchOutcome {
            points: Vec::new(),
            stop: MarchStop::OffIntersection,
            eta: res0,
            length: 0.0,
            steps: 0,
        };
    }

    let mut points = vec![MarchPoint {
        uv0: start_uv,
        uv1: start_partner_uv,
        residual: res0,
    }];
    let mut eta = res0;
    let mut total_len = 0.0_f64;
    let mut farthest = 0.0_f64;
    let Some((mut prev_t, sin0, mut prev_su, mut prev_sv)) =
        scalar_tangent_and_sin(surface, implicit, start_uv)
    else {
        return MarchOutcome {
            points,
            stop: MarchStop::Singular,
            eta,
            length: total_len,
            steps: 0,
        };
    };
    if sin0 < SINGULAR_SIN {
        return MarchOutcome {
            points,
            stop: MarchStop::Singular,
            eta,
            length: total_len,
            steps: 0,
        };
    }
    let orientation = if prev_t.dot(direction) < 0.0 {
        -1.0_f64
    } else {
        1.0_f64
    };
    prev_t *= orientation;

    let h_max = if config.h_max.is_finite() && config.h_max > 0.0 {
        config.h_max
    } else {
        H_MAX
    };
    let h_min = config.h_min().min(h_max).max(f64::MIN_POSITIVE);
    let mut h = config.h_init.clamp(h_min, h_max);
    let mut cur_uv = start_uv;
    let mut cur_p = p0;

    for step in 0..MAX_STEPS {
        let mut accepted = None;
        let mut attempt_h = h;
        while attempt_h >= h_min {
            let dp = [
                prev_t.x * attempt_h,
                prev_t.y * attempt_h,
                prev_t.z * attempt_h,
            ];
            let Some(duv) = project_step_to_uv(dp, prev_su, prev_sv) else {
                attempt_h *= 0.5;
                continue;
            };
            // Respect per-step UV cap.
            if duv[0].abs() > 0.05 * config.left_uv_span[0]
                || duv[1].abs() > 0.05 * config.left_uv_span[1]
            {
                attempt_h *= 0.5;
                continue;
            }
            let uv_pred = [cur_uv[0] + duv[0], cur_uv[1] + duv[1]];
            let anchor = [cur_p.x + dp[0], cur_p.y + dp[1], cur_p.z + dp[2]];
            let Some((uv_next, p_next, res_next)) = correct_scalar_2d(
                surface,
                implicit,
                uv_pred,
                anchor,
                [prev_t.x, prev_t.y, prev_t.z],
            ) else {
                attempt_h *= 0.5;
                continue;
            };
            if res_next > tau_in || !implicit.in_valid_sheet([p_next.x, p_next.y, p_next.z], tau_in)
            {
                attempt_h *= 0.5;
                continue;
            }
            let Some((next_t_raw, sin_next, next_su, next_sv)) =
                scalar_tangent_and_sin(surface, implicit, uv_next)
            else {
                return MarchOutcome {
                    points,
                    stop: MarchStop::Singular,
                    eta,
                    length: total_len,
                    steps: step,
                };
            };
            if sin_next < SINGULAR_SIN {
                return MarchOutcome {
                    points,
                    stop: MarchStop::Singular,
                    eta,
                    length: total_len,
                    steps: step,
                };
            }
            let next_t = next_t_raw * orientation;
            let cos_turn = next_t.dot(prev_t).clamp(-1.0, 1.0);
            let turn = cos_turn.acos();
            if cos_turn <= 0.0 || turn > TURN_MAX {
                attempt_h *= 0.5;
                continue;
            }
            if let Some(sag_tol) = config.sag_tol {
                let chord = (p_next - cur_p).magnitude();
                let est_sag = 0.5 * chord * (0.25 * turn).tan();
                let mid_uv = [
                    0.5 * (cur_uv[0] + uv_next[0]),
                    0.5 * (cur_uv[1] + uv_next[1]),
                ];
                let mid_p = surface.subs(mid_uv[0], mid_uv[1]);
                let seg = p_next - cur_p;
                let seg2 = seg.magnitude2();
                let t_proj = if seg2 > 0.0 {
                    ((mid_p - cur_p).dot(seg) / seg2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let chart_sag = (mid_p - (cur_p + seg * t_proj)).magnitude();
                let sag_step_floor = (0.1 * sag_tol).min(0.02 * h_max).max(h_min);
                if est_sag.max(chart_sag) > sag_tol && attempt_h > sag_step_floor {
                    attempt_h *= 0.5;
                    continue;
                }
            }
            let Some(mut uv1_next) = project_partner(p_next) else {
                attempt_h *= 0.5;
                continue;
            };
            let mut uv_next = uv_next;
            let mut p_next = p_next;
            let mut res_next = res_next;
            // Ride a boundary edge when rounding noise straddles the surface domain.
            const EDGE_RIDE_EPS: f64 = 1.0e-6;
            let (ur, vr) = surface.try_range_tuple();
            let axis_bounds = |r: Option<(f64, f64)>| {
                r.filter(|(a, b)| a.is_finite() && b.is_finite() && b > a)
                    .map_or([0.0, 1.0], |(a, b)| [a, b])
            };
            let ub = axis_bounds(ur);
            let vb = axis_bounds(vr);
            let u_eps = EDGE_RIDE_EPS * (ub[1] - ub[0]).abs().max(f64::MIN_POSITIVE);
            let v_eps = EDGE_RIDE_EPS * (vb[1] - vb[0]).abs().max(f64::MIN_POSITIVE);
            if !inside_left(uv_next) {
                let snapped = [
                    uv_next[0].clamp(ub[0], ub[1]),
                    uv_next[1].clamp(vb[0], vb[1]),
                ];
                if (snapped[0] - uv_next[0]).abs() <= u_eps
                    && (snapped[1] - uv_next[1]).abs() <= v_eps
                    && inside_left(snapped)
                {
                    let sp = surface.subs(snapped[0], snapped[1]);
                    let sr = implicit.geometric_residual([sp.x, sp.y, sp.z]);
                    if sr.is_finite() && sr <= tau_in {
                        if let Some(p_uv1) = project_partner(sp) {
                            uv_next = snapped;
                            p_next = sp;
                            res_next = sr;
                            uv1_next = p_uv1;
                        }
                    }
                }
            }
            if !inside_right(uv1_next) {
                let ru_eps = EDGE_RIDE_EPS * config.right_uv_span[0];
                let rv_eps = EDGE_RIDE_EPS * config.right_uv_span[1];
                let snapped = [uv1_next[0].clamp(0.0, 1.0), uv1_next[1].clamp(0.0, 1.0)];
                if (snapped[0] - uv1_next[0]).abs() <= ru_eps
                    && (snapped[1] - uv1_next[1]).abs() <= rv_eps
                    && inside_right(snapped)
                {
                    uv1_next = snapped;
                }
            }
            accepted = Some((
                attempt_h, uv_next, uv1_next, p_next, res_next, next_t, next_su, next_sv,
            ));
            break;
        }

        let Some((used_h, uv_next, uv1_next, p_next, res_next, next_t, next_su, next_sv)) =
            accepted
        else {
            return MarchOutcome {
                points,
                stop: MarchStop::StepFloor,
                eta,
                length: total_len,
                steps: step,
            };
        };

        let in_l = inside_left(uv_next);
        let in_r = inside_right(uv1_next);
        if !in_l || !in_r {
            // Clip to domain boundary by bisection on step length in [0, used_h].
            // Track which domain `hi` actually exited at the earliest crossing:
            // when the unbisected step overshot BOTH domains, checking the
            // unbisected `!in_l` mislabels a partner-domain exit as LeftDomain.
            let mut lo = 0.0_f64;
            let mut hi = used_h;
            let mut best = (uv_next, uv1_next, p_next, res_next);
            let mut hi_exited_left = !in_l;
            let mut hi_exited_right = !in_r;
            for _ in 0..48 {
                let mid = 0.5 * (lo + hi);
                let dp = [prev_t.x * mid, prev_t.y * mid, prev_t.z * mid];
                let Some(duv) = project_step_to_uv(dp, prev_su, prev_sv) else {
                    break;
                };
                let uv_pred = [cur_uv[0] + duv[0], cur_uv[1] + duv[1]];
                let anchor = [cur_p.x + dp[0], cur_p.y + dp[1], cur_p.z + dp[2]];
                let Some((uvm, pm, rm)) = correct_scalar_2d(
                    surface,
                    implicit,
                    uv_pred,
                    anchor,
                    [prev_t.x, prev_t.y, prev_t.z],
                ) else {
                    break;
                };
                let Some(uv1m) = project_partner(pm) else {
                    break;
                };
                let in_lm = inside_left(uvm);
                let in_rm = inside_right(uv1m);
                if in_lm && in_rm {
                    lo = mid;
                    best = (uvm, uv1m, pm, rm);
                } else {
                    hi = mid;
                    hi_exited_left = !in_lm;
                    hi_exited_right = !in_rm;
                }
            }
            eta = eta.max(best.3);
            total_len += (best.2 - cur_p).magnitude();
            points.push(MarchPoint {
                uv0: best.0,
                uv1: best.1,
                residual: best.3,
            });
            let stop = if hi_exited_left && !hi_exited_right {
                MarchStop::LeftDomain
            } else if hi_exited_right && !hi_exited_left {
                MarchStop::PartnerDomain
            } else if !in_l {
                MarchStop::LeftDomain
            } else {
                MarchStop::PartnerDomain
            };
            super::witness::event("m3", "scalar_ssi_succeeded");
            return MarchOutcome {
                points,
                stop,
                eta,
                length: total_len,
                steps: step + 1,
            };
        }

        // Closed-loop check: detect whether segment [cur_p, p_next] crosses
        // or lands within a step of start point p0 after leaving its neighborhood.
        if step >= 4 && total_len > 2.0 * used_h {
            let seg = p_next - cur_p;
            let seg2 = seg.magnitude2();
            let t_proj = if seg2 > 0.0 {
                ((p0 - cur_p).dot(seg) / seg2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = cur_p + seg * t_proj;
            let dist_to_start = (closest - p0).magnitude();
            let close_tol = if config.sag_tol.is_some() {
                (0.6 * used_h).max(tau_in.min(0.1 * h_max)).min(tau_in)
            } else {
                tau_in
            };
            let came_back = dist_to_start <= 0.25 * farthest;
            if dist_to_start <= close_tol && came_back {
                eta = eta.max(res0);
                total_len += (p0 - cur_p).magnitude();
                points.push(MarchPoint {
                    uv0: start_uv,
                    uv1: start_partner_uv,
                    residual: res0,
                });
                super::witness::event("m3", "scalar_ssi_succeeded");
                return MarchOutcome {
                    points,
                    stop: MarchStop::ClosedLoop,
                    eta,
                    length: total_len,
                    steps: step + 1,
                };
            }
        }

        eta = eta.max(res_next);
        total_len += (p_next - cur_p).magnitude();
        points.push(MarchPoint {
            uv0: uv_next,
            uv1: uv1_next,
            residual: res_next,
        });
        farthest = farthest.max((p_next - p0).magnitude());
        cur_uv = uv_next;
        cur_p = p_next;
        prev_t = next_t;
        prev_su = next_su;
        prev_sv = next_sv;
        h = (used_h * 1.5).min(h_max);
    }

    MarchOutcome {
        points,
        stop: MarchStop::MaxSteps,
        eta,
        length: total_len,
        steps: MAX_STEPS,
    }
}

fn binomial_row(n: usize) -> Vec<f64> {
    let mut row = Vec::with_capacity(n + 1);
    let mut prev = 1.0_f64;
    row.push(prev);
    for k in 1..=n {
        prev = prev * ((n + 1 - k) as f64) / (k as f64);
        row.push(prev);
    }
    row
}

fn de_casteljau_1d(pts: &mut [f64], t: f64) -> f64 {
    let n = pts.len();
    if n == 0 {
        return 0.0;
    }
    let omt = 1.0 - t;
    for r in 1..n {
        for i in 0..(n - r) {
            let (Some(&a), Some(&b)) = (pts.get(i), pts.get(i + 1)) else {
                continue;
            };
            if let Some(slot) = pts.get_mut(i) {
                *slot = omt * a + t * b;
            }
        }
    }
    pts.first().copied().unwrap_or(0.0)
}

fn de_casteljau_split_half(pts: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = pts.len();
    let mut work = pts.to_vec();
    let mut left = Vec::with_capacity(n);
    let mut right = vec![0.0_f64; n];
    if let Some(&first) = work.first() {
        left.push(first);
    }
    if let (Some(slot), Some(&last)) = (right.get_mut(n - 1), work.get(n - 1)) {
        *slot = last;
    }
    for r in 1..n {
        for i in 0..(n - r) {
            let (Some(&a), Some(&b)) = (work.get(i), work.get(i + 1)) else {
                continue;
            };
            if let Some(slot) = work.get_mut(i) {
                *slot = 0.5 * (a + b);
            }
        }
        if let Some(&first) = work.first() {
            left.push(first);
        }
        if let (Some(slot), Some(&val)) = (right.get_mut(n - 1 - r), work.get(n - 1 - r)) {
            *slot = val;
        }
    }
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::boolean::carrier_spline::SeparableExtractor;
    use crate::boolean::float_march::{march_intersection_with, MarchStepConfig};
    use truck_base::cgmath64::{Point3, Vector3, Vector4};
    use truck_geometry::prelude::{BSplineSurface, KnotVec, NurbsSurface, ParametricSurface};

    fn make_dome_net() -> Result<RationalNet, String> {
        // Biquadratic bump z = 2 * 4 u(1-u) * 4 v(1-v) over [-2, 2]^2 (max z = 2 at center).
        let knots = vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        let mut points = Vec::new();
        let mut weights = Vec::new();
        let xs = [-2.0, 0.0, 2.0];
        let ys = [-2.0, 0.0, 2.0];
        let zs = [[0.0, 0.0, 0.0], [0.0, 8.0, 0.0], [0.0, 0.0, 0.0]];
        for (j, &y) in ys.iter().enumerate() {
            for (&x, zs_row) in xs.iter().zip(zs.iter()) {
                let &z = zs_row.get(j).ok_or("dome z index")?;
                points.push([x, y, z]);
                weights.push(1.0);
            }
        }
        RationalNet::from_parts(
            2,
            2,
            knots.clone(),
            knots,
            points,
            weights,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| "valid dome net".to_string())
    }

    fn make_multispan_wave_net() -> Result<RationalNet, String> {
        // 3x3 span biquadratic B-spline surface (5x5 control points).
        let knots = vec![0.0, 0.0, 0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0, 1.0, 1.0];
        let mut points = Vec::new();
        let mut weights = Vec::new();
        for j in 0..5 {
            for i in 0..5 {
                let x = i as f64;
                let y = j as f64;
                let z = 0.4 * ((i as f64) * 0.9).sin() + 0.3 * ((j as f64) * 1.1).cos();
                let w = 1.0 + 0.1 * ((i + j) % 3) as f64;
                points.push([x, y, z]);
                weights.push(w);
            }
        }
        RationalNet::from_parts(
            2,
            2,
            knots.clone(),
            knots,
            points,
            weights,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .ok_or_else(|| "valid wave net".to_string())
    }

    #[test]
    fn bernstein_composition_matches_exact_homogenized_implicit_for_all_five_types(
    ) -> Result<(), String> {
        let net = make_multispan_wave_net()?;
        let ext = SeparableExtractor::from_net(&net).ok_or("extractor")?;
        let (grid, all_pos) = ext.extract_net_span_fp(&net, 1, 1).ok_or("span (1,1)")?;
        assert!(all_pos);
        let ((u0, u1), (v0, v1)) = ext.span_bounds(1, 1).ok_or("bounds")?;

        let implicits = [
            ImplicitSurface::Plane {
                origin: [1.5, 2.0, 0.1],
                normal: [0.0, 0.0, 1.0],
            },
            ImplicitSurface::Sphere {
                center: [2.0, 2.0, 0.5],
                radius: 1.5,
            },
            ImplicitSurface::Cylinder {
                origin: [2.0, 2.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 1.25,
            },
            ImplicitSurface::Cone {
                apex: [2.0, 2.0, -1.0],
                axis: [0.0, 0.0, 1.0],
                half_angle: 0.5,
            },
            ImplicitSurface::Torus {
                center: [2.0, 2.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                major_radius: 1.8,
                minor_radius: 0.6,
            },
        ];

        for imp in &implicits {
            let span = compose_implicit_bernstein(&grid, imp).ok_or("compose")?;
            assert_eq!(span.g.du, 2 * imp.degree());
            assert_eq!(span.g.dv, 2 * imp.degree());
            for a in 0..=4 {
                let xi = a as f64 / 4.0;
                for b in 0..=4 {
                    let eta = b as f64 / 4.0;
                    // Evaluate W(xi, eta) and P(u, v) directly.
                    let mut w_bern = Bernstein2D::zeros(2, 2);
                    for (i, grid_row) in grid.iter().enumerate() {
                        for (j, cell) in grid_row.iter().enumerate() {
                            if let Some(slot) = w_bern.coeffs.get_mut(i * 3 + j) {
                                *slot = cell[3];
                            }
                        }
                    }
                    let w_val = w_bern.eval(xi, eta);
                    let u = u0 + xi * (u1 - u0);
                    let v = v0 + eta * (v1 - v0);
                    let p = net.eval_uv([u, v]).ok_or("eval")?;
                    let expected = w_val.powi(imp.degree() as i32) * imp.eval(p);
                    let got = span.g.eval(xi, eta);
                    let err = (got - expected).abs();
                    assert!(
                        err <= 1.0e-10 * expected.abs().max(1.0),
                        "implicit {imp:?} mismatch at ({xi},{eta}): got={got}, expected={expected}, err={err}"
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn cone_extraneous_nappe_is_excluded_by_valid_sheet_hull() -> Result<(), String> {
        let net = make_dome_net()?;
        let ext = SeparableExtractor::from_net(&net).ok_or("extractor")?;
        let (grid, _) = ext.extract_net_span_fp(&net, 0, 0).ok_or("span")?;
        // Cone with apex at z = +5 pointing +Z: valid nappe is z >= 5, while
        // the dome lives in z in [0, 2] (it only intersects the negative nappe).
        let cone = ImplicitSurface::Cone {
            apex: [0.0, 0.0, 5.0],
            axis: [0.0, 0.0, 1.0],
            half_angle: 0.6,
        };
        let span = compose_implicit_bernstein(&grid, &cone).ok_or("compose")?;
        assert!(
            span.is_disjoint(0.0),
            "span lying strictly in extraneous cone nappe must be culled"
        );
        Ok(())
    }

    #[test]
    fn interior_closed_loop_and_critical_zero_discovered_on_dome() -> Result<(), String> {
        let net = make_dome_net()?;
        // Plane z = 1.0 slices the dome (max z = 2.0 at (0.5, 0.5)) in an interior closed loop!
        let plane = ImplicitSurface::Plane {
            origin: [0.0, 0.0, 1.0],
            normal: [0.0, 0.0, 1.0],
        };
        let (active, culled, seeds) =
            analyze_net_against_implicit(&net, &plane, 10).ok_or("analyze")?;
        assert_eq!(active, 1);
        assert_eq!(culled, 0);
        assert!(
            seeds.len() >= 2,
            "closed loop should produce top/bottom G_u=0 extrema, got {seeds:?}"
        );
        for s in &seeds {
            let p = net.eval_uv(s.uv).ok_or("eval")?;
            assert!(
                (p[2] - 1.0).abs() <= 1.0e-7,
                "seed z should be 1.0, got {}",
                p[2]
            );
        }

        // Plane z = 2.0 is tangent at the dome peak (0.5, 0.5): critical zero!
        let tangent_plane = ImplicitSurface::Plane {
            origin: [0.0, 0.0, 2.0],
            normal: [0.0, 0.0, 1.0],
        };
        let (_, _, crit_seeds) =
            analyze_net_against_implicit(&net, &tangent_plane, 10).ok_or("analyze tangent")?;
        assert!(
            crit_seeds.iter().any(|s| s.is_critical
                && (s.uv[0] - 0.5).abs() < 1e-4
                && (s.uv[1] - 0.5).abs() < 1e-4),
            "tangent peak critical zero must be isolated, got {crit_seeds:?}"
        );

        // Plane z = 5.0 is above the surface peak (2.0) but inside the control hull [0, 8]:
        // subdivision finds zero seeds.
        let mid_plane = ImplicitSurface::Plane {
            origin: [0.0, 0.0, 5.0],
            normal: [0.0, 0.0, 1.0],
        };
        let (_, _, seeds_mid) =
            analyze_net_against_implicit(&net, &mid_plane, 10).ok_or("analyze mid")?;
        assert!(seeds_mid.is_empty());

        // Plane z = 9.0 is strictly above the Bernstein control hull [0, 8] -> culled immediately.
        let high_plane = ImplicitSurface::Plane {
            origin: [0.0, 0.0, 9.0],
            normal: [0.0, 0.0, 1.0],
        };
        let (active_hi, culled_hi, seeds_hi) =
            analyze_net_against_implicit(&net, &high_plane, 10).ok_or("analyze high")?;
        assert_eq!(active_hi, 0);
        assert_eq!(culled_hi, 1);
        assert!(seeds_hi.is_empty());
        Ok(())
    }

    #[test]
    fn scalar_march_matches_general_4d_march_on_plane_cut_dome() -> Result<(), String> {
        let knots = KnotVec::bezier_knot(2);
        let xs = [-2.0, 0.0, 2.0];
        let ys = [-2.0, 0.0, 2.0];
        let zs = [[0.0, 0.0, 0.0], [0.0, 8.0, 0.0], [0.0, 0.0, 0.0]];
        let ctrl: Vec<Vec<Vector4>> = xs
            .iter()
            .zip(zs.iter())
            .map(|(&x, zs_row)| {
                ys.iter()
                    .zip(zs_row.iter())
                    .map(|(&y, &z)| Vector4::new(x, y, z, 1.0))
                    .collect()
            })
            .collect();
        let dome = NurbsSurface::new(BSplineSurface::new((knots.clone(), knots), ctrl));

        // Planar partner z = 1.0 over [-3, 3]^2.
        let lin = KnotVec::bezier_knot(1);
        let p_ctrl = vec![
            vec![
                Vector4::new(-3.0, -3.0, 1.0, 1.0),
                Vector4::new(-3.0, 3.0, 1.0, 1.0),
            ],
            vec![
                Vector4::new(3.0, -3.0, 1.0, 1.0),
                Vector4::new(3.0, 3.0, 1.0, 1.0),
            ],
        ];
        let plane_surf = NurbsSurface::new(BSplineSurface::new((lin.clone(), lin), p_ctrl));
        let imp = ImplicitSurface::Plane {
            origin: [0.0, 0.0, 1.0],
            normal: [0.0, 0.0, 1.0],
        };

        // Exact point on dome at v = 0.5, z = 1.0: 8 * 2u(1-u) * 0.5 = 8 u(1-u) = 1 -> u = (1 - 1/sqrt(2))/2.
        let u_start = 0.5 * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
        let p_start = dome.subs(u_start, 0.5);
        assert!((p_start.z - 1.0).abs() < 1e-12);
        let partner_uv = |p: Point3| Some([(p.x + 3.0) / 6.0, (p.y + 3.0) / 6.0]);
        let start_p_uv = partner_uv(p_start).ok_or("start uv")?;

        let cfg = MarchStepConfig::adaptive(6.0, 8.0, [1.0, 1.0], [1.0, 1.0]);
        let inside = |uv: [f64; 2]| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]);

        let dir = Vector3::new(0.0, 1.0, 0.0);
        let scalar_out = march_scalar_ssi(
            &dome,
            &imp,
            ([u_start, 0.5], start_p_uv),
            dir,
            (inside, inside, partner_uv),
            (1.0e-2, cfg), // H-3: unit-test fixture
        );
        let general_out = march_intersection_with(
            &dome,
            &plane_surf,
            ([u_start, 0.5], start_p_uv),
            dir,
            (inside, inside, |_| false),
            (1.0e-2, cfg), // H-3: unit-test fixture
        );

        assert_eq!(scalar_out.stop, MarchStop::ClosedLoop);
        assert_eq!(general_out.stop, MarchStop::ClosedLoop);
        assert!(scalar_out.eta < 1.0e-9);
        // Every point from the scalar march lies on the plane z = 1 and on the dome.
        for pt in &scalar_out.points {
            let on_dome = dome.subs(pt.uv0[0], pt.uv0[1]);
            let on_plane = plane_surf.subs(pt.uv1[0], pt.uv1[1]);
            assert!((on_dome.z - 1.0).abs() < 1.0e-9);
            assert!((on_dome - on_plane).magnitude() < 1.0e-9);
        }
        Ok(())
    }

    #[test]
    fn separable_extraction_caches_univariate_ops_across_2d_grid() -> Result<(), String> {
        let net = make_multispan_wave_net()?;
        let ext = SeparableExtractor::from_net(&net).ok_or("ext")?;
        assert_eq!(ext.span_counts(), (3, 3));
        assert_eq!(ext.computed_fp_op_counts(), (0, 0));
        // Extract all 9 spans: should compute only 3 u-ops and 3 v-ops!
        for iu in 0..3 {
            for iv in 0..3 {
                let (grid, all_pos) = ext.extract_net_span_fp(&net, iu, iv).ok_or("span")?;
                assert!(all_pos);
                let ((u0, u1), (v0, v1)) = ext.span_bounds(iu, iv).ok_or("bounds")?;
                let u_mid = 0.5 * (u0 + u1);
                let v_mid = 0.5 * (v0 + v1);
                let expected = net.eval_uv([u_mid, v_mid]).ok_or("eval")?;
                // Evaluate extracted Bezier grid at (0.5, 0.5).
                let mut bx = Bernstein2D::zeros(2, 2);
                let mut by = Bernstein2D::zeros(2, 2);
                let mut bz = Bernstein2D::zeros(2, 2);
                let mut bw = Bernstein2D::zeros(2, 2);
                for (i, grid_row) in grid.iter().enumerate() {
                    for (j, cell) in grid_row.iter().enumerate() {
                        let idx = i * 3 + j;
                        if let Some(slot) = bx.coeffs.get_mut(idx) {
                            *slot = cell[0];
                        }
                        if let Some(slot) = by.coeffs.get_mut(idx) {
                            *slot = cell[1];
                        }
                        if let Some(slot) = bz.coeffs.get_mut(idx) {
                            *slot = cell[2];
                        }
                        if let Some(slot) = bw.coeffs.get_mut(idx) {
                            *slot = cell[3];
                        }
                    }
                }
                let w = bw.eval(0.5, 0.5);
                let got = [
                    bx.eval(0.5, 0.5) / w,
                    by.eval(0.5, 0.5) / w,
                    bz.eval(0.5, 0.5) / w,
                ];
                for (k, (&g, &e)) in got.iter().zip(expected.iter()).enumerate() {
                    let tol = 1.0e-12; // H-3: unit-test rational eval agreement
                    assert!((g - e).abs() < tol, "span ({iu},{iv}) coord {k} mismatch");
                }
            }
        }
        assert_eq!(ext.computed_fp_op_counts(), (3, 3));
        Ok(())
    }

    #[test]
    fn rational_net_eval_jet2_matches_finite_differences() -> Result<(), String> {
        let net = make_multispan_wave_net()?;
        let uv = [0.43, 0.61];
        let jet = net.eval_jet2_uv(uv).ok_or("jet2")?;
        let h = 1.0e-5;
        let (_, du_p, dv_p) = net.eval_jet_uv([uv[0] + h, uv[1]]).ok_or("du+")?;
        let (_, du_m, dv_m) = net.eval_jet_uv([uv[0] - h, uv[1]]).ok_or("du-")?;
        let (_, _, dv_vp) = net.eval_jet_uv([uv[0], uv[1] + h]).ok_or("dv+")?;
        let (_, _, dv_vm) = net.eval_jet_uv([uv[0], uv[1] - h]).ok_or("dv-")?;
        for k in 0..3 {
            let (Some(&dup), Some(&dum), Some(&dvp), Some(&dvm), Some(&dvvp), Some(&dvvm)) = (
                du_p.get(k),
                du_m.get(k),
                dv_p.get(k),
                dv_m.get(k),
                dv_vp.get(k),
                dv_vm.get(k),
            ) else {
                return Err("missing derivative component".to_string());
            };
            let fd_uu = (dup - dum) / (2.0 * h);
            let fd_uv = (dvp - dvm) / (2.0 * h);
            let fd_vv = (dvvp - dvvm) / (2.0 * h);
            let (Some(&juu), Some(&juv), Some(&jvv)) =
                (jet.duu.get(k), jet.duv.get(k), jet.dvv.get(k))
            else {
                return Err("missing jet2 component".to_string());
            };
            let fd_tol = 1.0e-6; // H-3: finite-difference jet2 test bound
            assert!((juu - fd_uu).abs() < fd_tol, "duu[{k}] mismatch");
            assert!((juv - fd_uv).abs() < fd_tol, "duv[{k}] mismatch");
            assert!((jvv - fd_vv).abs() < fd_tol, "dvv[{k}] mismatch");
        }
        Ok(())
    }
}
