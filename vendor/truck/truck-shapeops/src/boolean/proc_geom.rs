#![deny(clippy::unwrap_used)]
#![deny(clippy::wildcard_enum_match_arm)]

//! C0 (Primitive 1): Interned Procedural Surface DAG, Demand-Driven Jets,
//! Auxiliary Unit-Normal System, `ChartRegularity` (Bernstein Pole Deflation),
//! and Versioned Chart Cache.
//!
//! Implements §I.2 and §II.2 (C0) of `docs/CONSTRUCTIVE_CLOSURE_BUILD_SPEC.md`
//! (Rev 1):
//!
//! - **Interned `SurfaceDag` (`SurfaceId`):** immutable handle-referenced
//!   procedural surfaces (`Analytic`, `Rational`, `Offset`, `Canal`, `Draft`,
//!   `Transformed`, `Restricted`) with content-addressed interning and exact
//!   local rewrites (`O_0(S) = S`, `O_b(O_a(S)) = O_{a+b}(S)` only when both
//!   charts are certified focal-regular, immediate closed-form analytic offset
//!   specialization, rigid-transform folding, and domain-restriction collapse).
//! - **Demand-driven derivatives & auxiliary unit normals:** fast 1-jet and
//!   2-jet entry points plus exact demand-driven 3-jet evaluation (`SurfaceJet3`)
//!   and the 5-unknown auxiliary unit-normal constraint system `(u, v, n)`
//!   (`n · S_u = 0, n · S_v = 0, (||n||² - 1)/2 = 0`) that keeps nested
//!   offsets/canals at `<=` 2nd source derivatives.
//! - **`ChartRegularity` & exact Bernstein pole deflation:** ports and extends
//!   `truck-certified/src/construct/deflate.rs` directly onto live
//!   [`RationalNet`] patches, dividing exact zero boundary slices out of the
//!   polynomial normal numerator `M = W(A_u×A_v) - W_v(A_u×A) - W_u(A×A_v)`
//!   and distinguishing removable chart rank deficiency (unique limit normal at
//!   a polar sphere vertex) from intrinsic singularities (cone apex whose limit
//!   unit normals sweep a non-degenerate cone).
//! - **Versioned `ChartCache`:** caches enclosures, normal cones, regularity
//!   certificates, and local `(e0, e1)` remainder bounds keyed by
//!   `(SurfaceId, DomainBoxKey, domain_version, jet_order)`.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::nary::RationalNet;
use super::result_table::{add, cross, dot, neg, norm, normalize, scale, sub, FaceCarrier};
use super::witness;

// ---------------------------------------------------------------------------
// Core identifiers, domain boxes, and typed refusals
// ---------------------------------------------------------------------------

/// Interned handle to a procedural surface node in a [`SurfaceDag`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SurfaceId(pub u32);

/// Monotonic version tag for an active parameter domain on a [`SurfaceId`].
/// Every domain trim/restriction increments the version so cached chart data
/// from superseded domains can never be reused silently.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActiveDomainVersion(pub u64);

/// Bounded axis-aligned 2-D parameter domain `[u0, u1] × [v0, v1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DomainBox {
    /// `[u_min, u_max]` with `u_min <= u_max`.
    pub u: [f64; 2],
    /// `[v_min, v_max]` with `v_min <= v_max`.
    pub v: [f64; 2],
}

impl DomainBox {
    /// The canonical unit square `[0, 1] × [0, 1]`.
    pub const UNIT: Self = Self {
        u: [0.0, 1.0],
        v: [0.0, 1.0],
    };

    /// Constructs a validated finite domain box (`u0 <= u1`, `v0 <= v1`).
    pub fn new(u: [f64; 2], v: [f64; 2]) -> Result<Self, ProcGeomRefusal> {
        if !(u[0].is_finite() && u[1].is_finite() && v[0].is_finite() && v[1].is_finite())
            || u[0] > u[1]
            || v[0] > v[1]
        {
            return Err(ProcGeomRefusal::InvalidDomain);
        }
        Ok(Self { u, v })
    }

    /// Exact intersection of two domain boxes; `None` if disjoint.
    pub fn intersect(&self, other: &Self) -> Option<Self> {
        let u0 = self.u[0].max(other.u[0]);
        let u1 = self.u[1].min(other.u[1]);
        let v0 = self.v[0].max(other.v[0]);
        let v1 = self.v[1].min(other.v[1]);
        if u0 <= u1 && v0 <= v1 {
            Some(Self {
                u: [u0, u1],
                v: [v0, v1],
            })
        } else {
            None
        }
    }

    /// Canonical bit-exact key for deterministic `BTreeMap` lookups.
    pub fn key(&self) -> DomainBoxKey {
        DomainBoxKey([
            canon_f64_bits(self.u[0]),
            canon_f64_bits(self.u[1]),
            canon_f64_bits(self.v[0]),
            canon_f64_bits(self.v[1]),
        ])
    }

    /// True when `self` equals `[0, 1] × [0, 1]` exactly.
    pub fn is_unit(&self) -> bool {
        self.u[0] == 0.0 && self.u[1] == 1.0 && self.v[0] == 0.0 && self.v[1] == 1.0
    }
}

/// Bit-canonical key for a [`DomainBox`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DomainBoxKey([u64; 4]);

/// Canonicalizes `-0.0` to `+0.0` before converting to IEEE-754 bits.
#[inline]
fn canon_f64_bits(x: f64) -> u64 {
    if x == 0.0 {
        0.0_f64.to_bits()
    } else {
        x.to_bits()
    }
}

/// Typed refusal reasons for C0 procedural geometry operations.
#[derive(Clone, Debug, PartialEq)]
pub enum ProcGeomRefusal {
    /// Non-finite or degenerate input parameter/geometry.
    InvalidInput(&'static str),
    /// Parameter domain is empty, inverted, or non-finite.
    InvalidDomain,
    /// Referenced [`SurfaceId`] does not exist in the DAG.
    UnknownSurface(SurfaceId),
    /// Exact analytic offset collapses a radius or violates ring-torus bounds.
    FocalCollapse,
    /// Boundary does not collapse exactly to a single point (near-collapse is
    /// never divided as if exact).
    BoundaryNotExactCollapse,
    /// Deflated normal numerator failed the hemisphere regularity certificate.
    ConditioningBelowThreshold,
    /// Two claimed seam patches do not coincide identically (`A₀W₁ − A₁W₀ ≢ 0`).
    SeamNotIdentical,
    /// Evaluation failed because a normal vanished or denominator hit zero.
    DegenerateEvaluation,
}

// ---------------------------------------------------------------------------
// Rigid transforms & orthonormal frames
// ---------------------------------------------------------------------------

/// Proper rigid motion `x ↦ translation + R x` (`R` stored column-major).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidTransform {
    /// Columns `[r_x, r_y, r_z]` of the orthonormal rotation matrix `R`.
    pub cols: [[f64; 3]; 3],
    /// Translation vector `t`.
    pub translation: [f64; 3],
}

impl RigidTransform {
    /// The identity rigid transform.
    pub const IDENTITY: Self = Self {
        cols: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0, 0.0, 0.0],
    };

    /// Returns `true` when `self` is within `1e-14` of the identity.
    pub fn is_identity(&self) -> bool {
        let id = Self::IDENTITY;
        let t_ok = norm(sub(self.translation, id.translation)) <= 1.0e-14;
        let r_ok = self
            .cols
            .iter()
            .zip(id.cols.iter())
            .all(|(&a, &b)| norm(sub(a, b)) <= 1.0e-14); // H-3: dimensionless rotation identity check
        t_ok && r_ok
    }

    /// Maps a spatial point `p ↦ t + R p`.
    #[inline]
    pub fn map_point(&self, p: [f64; 3]) -> [f64; 3] {
        let v = self.map_dir(p);
        add(self.translation, v)
    }

    /// Maps a free vector `v ↦ R v`.
    #[inline]
    pub fn map_dir(&self, v: [f64; 3]) -> [f64; 3] {
        [
            self.cols[0][0] * v[0] + self.cols[1][0] * v[1] + self.cols[2][0] * v[2],
            self.cols[0][1] * v[0] + self.cols[1][1] * v[1] + self.cols[2][1] * v[2],
            self.cols[0][2] * v[0] + self.cols[1][2] * v[1] + self.cols[2][2] * v[2],
        ]
    }

    /// Composition `self ∘ other`: applies `other` first, then `self`.
    pub fn compose(&self, other: &Self) -> Self {
        Self {
            cols: [
                self.map_dir(other.cols[0]),
                self.map_dir(other.cols[1]),
                self.map_dir(other.cols[2]),
            ],
            translation: self.map_point(other.translation),
        }
    }
}

/// Deterministic right-handed orthonormal basis `(u_axis, v_axis)` orthogonal to
/// unit vector `axis`.
pub fn orthonormal_basis(axis: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let a = normalize(axis)?;
    let helper = if a[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(a, helper))?;
    let v = cross(a, u);
    Some((u, v))
}

// ---------------------------------------------------------------------------
// Analytic surfaces, Canal & Draft procedural carriers
// ---------------------------------------------------------------------------

/// Exact closed-form analytic surface with explicit right-handed frame
/// `(u_axis, v_axis, axis)` so parameter jets `(u, v)` are globally defined.
#[derive(Clone, Debug, PartialEq)]
pub enum AnalyticSurface {
    /// Plane `P(u, v) = origin + u * u_axis + v * v_axis` with outward normal `normal`.
    Plane {
        /// Point on the plane.
        origin: [f64; 3],
        /// Outward unit normal.
        normal: [f64; 3],
        /// First orthonormal in-plane axis.
        u_axis: [f64; 3],
        /// Second orthonormal in-plane axis.
        v_axis: [f64; 3],
    },
    /// Right circular cylinder:
    /// `P(u, v) = origin + radius*(cos u * u_axis + sin u * v_axis) + v * axis`.
    Cylinder {
        /// Point on the cylinder axis.
        origin: [f64; 3],
        /// Unit cylinder axis direction.
        axis: [f64; 3],
        /// First orthonormal radial basis vector.
        u_axis: [f64; 3],
        /// Second orthonormal radial basis vector.
        v_axis: [f64; 3],
        /// Cylinder radius (`> 0`).
        radius: f64,
        /// `true` for outward boss normal, `false` for inward bore normal.
        outward_radial: bool,
    },
    /// Sphere:
    /// `P(u, v) = center + radius*(cos v *(cos u * u_axis + sin u * v_axis) + sin v * axis)`
    /// (`v ∈ (-π/2, π/2)` regular; `v = ±π/2` polar).
    Sphere {
        /// Sphere center.
        center: [f64; 3],
        /// Unit polar axis.
        axis: [f64; 3],
        /// First orthonormal equatorial basis vector.
        u_axis: [f64; 3],
        /// Second orthonormal equatorial basis vector.
        v_axis: [f64; 3],
        /// Sphere radius (`> 0`).
        radius: f64,
        /// `true` for outward normal, `false` for cavity normal.
        outward_radial: bool,
    },
    /// Circular cone:
    /// `P(u, v) = apex + v*(cos α * axis + sin α*(cos u * u_axis + sin u * v_axis))`
    /// where `v > 0` is slant distance along the ruling (`v = 0` is the intrinsic apex).
    Cone {
        /// Cone apex point.
        apex: [f64; 3],
        /// Unit axis pointing from apex into the nappe.
        axis: [f64; 3],
        /// First orthonormal radial basis vector.
        u_axis: [f64; 3],
        /// Second orthonormal radial basis vector.
        v_axis: [f64; 3],
        /// Cone half-angle `α ∈ (0, π/2)` in radians.
        half_angle: f64,
        /// `true` for outward normal, `false` for inward normal.
        outward_radial: bool,
    },
    /// Ring torus (`major_radius > minor_radius > 0`):
    /// `P(u, v) = center + (R + r cos v)*(cos u * u_axis + sin u * v_axis) + r sin v * axis`.
    Torus {
        /// Torus center.
        center: [f64; 3],
        /// Unit symmetry axis.
        axis: [f64; 3],
        /// First orthonormal equatorial basis vector.
        u_axis: [f64; 3],
        /// Second orthonormal equatorial basis vector.
        v_axis: [f64; 3],
        /// Major radius `R`.
        major_radius: f64,
        /// Minor tube radius `r` (`0 < r < R`).
        minor_radius: f64,
        /// `true` for outward tube normal, `false` for inward normal.
        outward_radial: bool,
    },
}

impl AnalyticSurface {
    /// Converts a live [`FaceCarrier`] to an [`AnalyticSurface`] when analytic.
    pub fn from_face_carrier(carrier: &FaceCarrier) -> Option<Self> {
        match carrier {
            FaceCarrier::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } => Some(Self::Plane {
                origin: *origin,
                normal: *normal,
                u_axis: *u_axis,
                v_axis: *v_axis,
            }),
            FaceCarrier::Cylinder {
                origin,
                axis,
                radius,
                outward_radial,
                net: _,
            } => {
                let a = normalize(*axis)?;
                let (u_axis, v_axis) = orthonormal_basis(a)?;
                Some(Self::Cylinder {
                    origin: *origin,
                    axis: a,
                    u_axis,
                    v_axis,
                    radius: *radius,
                    outward_radial: *outward_radial,
                })
            }
            FaceCarrier::Sphere {
                center,
                radius,
                outward_radial,
                net: _,
            } => Some(Self::Sphere {
                center: *center,
                axis: [0.0, 0.0, 1.0],
                u_axis: [1.0, 0.0, 0.0],
                v_axis: [0.0, 1.0, 0.0],
                radius: *radius,
                outward_radial: *outward_radial,
            }),
            FaceCarrier::Cone {
                apex,
                axis,
                half_angle,
                outward_radial,
                net: _,
            } => {
                let a = normalize(*axis)?;
                let (u_axis, v_axis) = orthonormal_basis(a)?;
                Some(Self::Cone {
                    apex: *apex,
                    axis: a,
                    u_axis,
                    v_axis,
                    half_angle: *half_angle,
                    outward_radial: *outward_radial,
                })
            }
            FaceCarrier::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
                outward_radial,
                net: _,
            } => {
                let a = normalize(*axis)?;
                let (u_axis, v_axis) = orthonormal_basis(a)?;
                Some(Self::Torus {
                    center: *center,
                    axis: a,
                    u_axis,
                    v_axis,
                    major_radius: *major_radius,
                    minor_radius: *minor_radius,
                    outward_radial: *outward_radial,
                })
            }
            FaceCarrier::Rational { .. } | FaceCarrier::Faceted => None,
        }
    }

    /// Exact closed-form offset by signed distance `d` along the outward normal.
    pub fn exact_offset(&self, d: f64) -> Result<Self, ProcGeomRefusal> {
        if !d.is_finite() {
            return Err(ProcGeomRefusal::InvalidInput("non-finite offset distance"));
        }
        let eps = 1.0e-12;
        match self {
            Self::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } => Ok(Self::Plane {
                origin: add(*origin, scale(*normal, d)),
                normal: *normal,
                u_axis: *u_axis,
                v_axis: *v_axis,
            }),
            Self::Cylinder {
                origin,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => {
                let s = if *outward_radial { 1.0 } else { -1.0 };
                let r_new = *radius + s * d;
                if !r_new.gt(&eps) {
                    return Err(ProcGeomRefusal::FocalCollapse);
                }
                Ok(Self::Cylinder {
                    origin: *origin,
                    axis: *axis,
                    u_axis: *u_axis,
                    v_axis: *v_axis,
                    radius: r_new,
                    outward_radial: *outward_radial,
                })
            }
            Self::Sphere {
                center,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => {
                let s = if *outward_radial { 1.0 } else { -1.0 };
                let r_new = *radius + s * d;
                if !r_new.gt(&eps) {
                    return Err(ProcGeomRefusal::FocalCollapse);
                }
                Ok(Self::Sphere {
                    center: *center,
                    axis: *axis,
                    u_axis: *u_axis,
                    v_axis: *v_axis,
                    radius: r_new,
                    outward_radial: *outward_radial,
                })
            }
            Self::Cone {
                apex,
                axis,
                u_axis,
                v_axis,
                half_angle,
                outward_radial,
            } => {
                let sin_a = half_angle.sin();
                if !(sin_a > eps && half_angle.cos() > eps) {
                    return Err(ProcGeomRefusal::InvalidInput("degenerate cone angle"));
                }
                let s = if *outward_radial { 1.0 } else { -1.0 };
                let apex_new = sub(*apex, scale(*axis, s * d / sin_a));
                Ok(Self::Cone {
                    apex: apex_new,
                    axis: *axis,
                    u_axis: *u_axis,
                    v_axis: *v_axis,
                    half_angle: *half_angle,
                    outward_radial: *outward_radial,
                })
            }
            Self::Torus {
                center,
                axis,
                u_axis,
                v_axis,
                major_radius,
                minor_radius,
                outward_radial,
            } => {
                let s = if *outward_radial { 1.0 } else { -1.0 };
                let r_new = *minor_radius + s * d;
                if !(r_new > eps && r_new < *major_radius - eps) {
                    return Err(ProcGeomRefusal::FocalCollapse);
                }
                Ok(Self::Torus {
                    center: *center,
                    axis: *axis,
                    u_axis: *u_axis,
                    v_axis: *v_axis,
                    major_radius: *major_radius,
                    minor_radius: r_new,
                    outward_radial: *outward_radial,
                })
            }
        }
    }

    /// Exact rigid-transform folding onto an analytic surface.
    pub fn transform(&self, tf: &RigidTransform) -> Self {
        match self {
            Self::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } => Self::Plane {
                origin: tf.map_point(*origin),
                normal: tf.map_dir(*normal),
                u_axis: tf.map_dir(*u_axis),
                v_axis: tf.map_dir(*v_axis),
            },
            Self::Cylinder {
                origin,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => Self::Cylinder {
                origin: tf.map_point(*origin),
                axis: tf.map_dir(*axis),
                u_axis: tf.map_dir(*u_axis),
                v_axis: tf.map_dir(*v_axis),
                radius: *radius,
                outward_radial: *outward_radial,
            },
            Self::Sphere {
                center,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => Self::Sphere {
                center: tf.map_point(*center),
                axis: tf.map_dir(*axis),
                u_axis: tf.map_dir(*u_axis),
                v_axis: tf.map_dir(*v_axis),
                radius: *radius,
                outward_radial: *outward_radial,
            },
            Self::Cone {
                apex,
                axis,
                u_axis,
                v_axis,
                half_angle,
                outward_radial,
            } => Self::Cone {
                apex: tf.map_point(*apex),
                axis: tf.map_dir(*axis),
                u_axis: tf.map_dir(*u_axis),
                v_axis: tf.map_dir(*v_axis),
                half_angle: *half_angle,
                outward_radial: *outward_radial,
            },
            Self::Torus {
                center,
                axis,
                u_axis,
                v_axis,
                major_radius,
                minor_radius,
                outward_radial,
            } => Self::Torus {
                center: tf.map_point(*center),
                axis: tf.map_dir(*axis),
                u_axis: tf.map_dir(*u_axis),
                v_axis: tf.map_dir(*v_axis),
                major_radius: *major_radius,
                minor_radius: *minor_radius,
                outward_radial: *outward_radial,
            },
        }
    }

    /// Evaluates the exact 3rd-order surface jet at `(u, v)`.
    pub fn eval_jet3(&self, uv: [f64; 2]) -> Result<SurfaceJet3, ProcGeomRefusal> {
        let [u, v] = uv;
        let zero = [0.0, 0.0, 0.0];
        let (p, du, dv, duu, duv, dvv, duuu, duuv, duvv, dvvv, outward) = match *self {
            Self::Plane {
                origin,
                normal,
                u_axis,
                v_axis,
            } => {
                let p = add(origin, add(scale(u_axis, u), scale(v_axis, v)));
                (
                    p, u_axis, v_axis, zero, zero, zero, zero, zero, zero, zero, normal,
                )
            }
            Self::Cylinder {
                origin,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => {
                let (su, cu) = u.sin_cos();
                let rad = add(scale(u_axis, cu), scale(v_axis, su));
                let rad_u = add(scale(u_axis, -su), scale(v_axis, cu));
                let p = add(origin, add(scale(rad, radius), scale(axis, v)));
                let du = scale(rad_u, radius);
                let dv = axis;
                let duu = scale(rad, -radius);
                let duuu = scale(rad_u, -radius);
                let outward = if outward_radial { rad } else { neg(rad) };
                (p, du, dv, duu, zero, zero, duuu, zero, zero, zero, outward)
            }
            Self::Sphere {
                center,
                axis,
                u_axis,
                v_axis,
                radius,
                outward_radial,
            } => {
                let (su, cu) = u.sin_cos();
                let (sv, cv) = v.sin_cos();
                let r_xy = add(scale(u_axis, cu), scale(v_axis, su));
                let r_xy_u = add(scale(u_axis, -su), scale(v_axis, cu));
                let dir = add(scale(r_xy, cv), scale(axis, sv));
                let dir_u = scale(r_xy_u, cv);
                let dir_v = add(scale(r_xy, -sv), scale(axis, cv));
                let dir_uu = scale(r_xy, -cv);
                let dir_uv = scale(r_xy_u, -sv);
                let dir_vv = neg(dir);
                let dir_uuu = scale(r_xy_u, -cv);
                let dir_uuv = scale(r_xy, sv);
                let dir_uvv = scale(r_xy_u, -cv);
                let dir_vvv = neg(dir_v);
                let outward = if outward_radial { dir } else { neg(dir) };
                (
                    add(center, scale(dir, radius)),
                    scale(dir_u, radius),
                    scale(dir_v, radius),
                    scale(dir_uu, radius),
                    scale(dir_uv, radius),
                    scale(dir_vv, radius),
                    scale(dir_uuu, radius),
                    scale(dir_uuv, radius),
                    scale(dir_uvv, radius),
                    scale(dir_vvv, radius),
                    outward,
                )
            }
            Self::Cone {
                apex,
                axis,
                u_axis,
                v_axis,
                half_angle,
                outward_radial,
            } => {
                let (su, cu) = u.sin_cos();
                let (sa, ca) = half_angle.sin_cos();
                let rad = add(scale(u_axis, cu), scale(v_axis, su));
                let rad_u = add(scale(u_axis, -su), scale(v_axis, cu));
                let ruling = add(scale(axis, ca), scale(rad, sa));
                let p = add(apex, scale(ruling, v));
                let du = scale(rad_u, v * sa);
                let dv = ruling;
                let duu = scale(rad, -v * sa);
                let duv = scale(rad_u, sa);
                let duuu = scale(rad_u, -v * sa);
                let duuv = scale(rad, -sa);
                // Outward normal perpendicular to ruling: cos(a)*rad - sin(a)*axis.
                let n0 = sub(scale(rad, ca), scale(axis, sa));
                let outward = if outward_radial { n0 } else { neg(n0) };
                (p, du, dv, duu, duv, zero, duuu, duuv, zero, zero, outward)
            }
            Self::Torus {
                center,
                axis,
                u_axis,
                v_axis,
                major_radius,
                minor_radius,
                outward_radial,
            } => {
                let (su, cu) = u.sin_cos();
                let (sv, cv) = v.sin_cos();
                let rad = add(scale(u_axis, cu), scale(v_axis, su));
                let rad_u = add(scale(u_axis, -su), scale(v_axis, cu));
                let rho = major_radius + minor_radius * cv;
                let rho_v = -minor_radius * sv;
                let rho_vv = -minor_radius * cv;
                let rho_vvv = minor_radius * sv;
                let p = add(center, add(scale(rad, rho), scale(axis, minor_radius * sv)));
                let du = scale(rad_u, rho);
                let dv = add(scale(rad, rho_v), scale(axis, minor_radius * cv));
                let duu = scale(rad, -rho);
                let duv = scale(rad_u, rho_v);
                let dvv = add(scale(rad, rho_vv), scale(axis, -minor_radius * sv));
                let duuu = scale(rad_u, -rho);
                let duuv = scale(rad, -rho_v);
                let duvv = scale(rad_u, rho_vv);
                let dvvv = add(scale(rad, rho_vvv), scale(axis, -minor_radius * cv));
                let tube_n = add(scale(rad, cv), scale(axis, sv));
                let outward = if outward_radial { tube_n } else { neg(tube_n) };
                (p, du, dv, duu, duv, dvv, duuu, duuv, duvv, dvvv, outward)
            }
        };
        Ok(jet3_from_partials_and_outward(
            p,
            (du, dv),
            (duu, duv, dvv),
            (duuu, duuv, duvv, dvvv),
            outward,
        ))
    }
}

/// Cubic Bezier 3-D curve `C(t)` on `t ∈ [0, 1]` used for procedural `Canal`
/// spines and `Draft` base curves (exact derivatives of all orders, zero heap
/// indirection per evaluation).
#[derive(Clone, Debug, PartialEq)]
pub struct CubicCurve3 {
    /// Four Bezier control points `[P0, P1, P2, P3]`.
    pub ctrl: [[f64; 3]; 4],
}

/// Position and first- through third-order parameter derivatives `(C, C', C'', C''')`.
pub type CurveJet3 = ([f64; 3], [f64; 3], [f64; 3], [f64; 3]);

/// Rotation matrix and first- through third-order time derivatives `(R, R', R'', R''')`.
pub type RotMatJet3 = ([[f64; 3]; 3], [[f64; 3]; 3], [[f64; 3]; 3], [[f64; 3]; 3]);

impl CubicCurve3 {
    /// Evaluates `(C, C', C'', C''')` at `t`.
    pub fn eval_jet3(&self, t: f64) -> CurveJet3 {
        let [p0, p1, p2, p3] = self.ctrl;
        let s = 1.0 - t;
        let s2 = s * s;
        let t2 = t * t;
        let b0 = s2 * s;
        let b1 = 3.0 * s2 * t;
        let b2 = 3.0 * s * t2;
        let b3 = t2 * t;
        let eval_coord = |c0: f64, c1: f64, c2: f64, c3: f64| -> (f64, f64, f64, f64) {
            let pv = b0 * c0 + b1 * c1 + b2 * c2 + b3 * c3;
            let q0 = c1 - c0;
            let q1 = c2 - c1;
            let q2 = c3 - c2;
            let dv1 = 3.0 * (s2 * q0 + 2.0 * s * t * q1 + t2 * q2);
            let r0 = q1 - q0;
            let r1 = q2 - q1;
            let dv2 = 6.0 * (s * r0 + t * r1);
            let dv3 = 6.0 * (r1 - r0);
            (pv, dv1, dv2, dv3)
        };
        let (px, d1x, d2x, d3x) = eval_coord(p0[0], p1[0], p2[0], p3[0]);
        let (py, d1y, d2y, d3y) = eval_coord(p0[1], p1[1], p2[1], p3[1]);
        let (pz, d1z, d2z, d3z) = eval_coord(p0[2], p1[2], p2[2], p3[2]);
        (
            [px, py, pz],
            [d1x, d1y, d1z],
            [d2x, d2y, d2z],
            [d3x, d3y, d3z],
        )
    }

    /// Applies a rigid transform to all four control points.
    pub fn transform(&self, tf: &RigidTransform) -> Self {
        Self {
            ctrl: [
                tf.map_point(self.ctrl[0]),
                tf.map_point(self.ctrl[1]),
                tf.map_point(self.ctrl[2]),
                tf.map_point(self.ctrl[3]),
            ],
        }
    }
}

/// Scalar polynomial radius law `r(t)` on `t ∈ [0, 1]` for a procedural canal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RadiusLaw {
    /// Constant radius `r(t) = r0`.
    Constant(f64),
    /// Cubic Bernstein radius `r(t) = Σ r_i B_i^3(t)`.
    Cubic([f64; 4]),
}

impl RadiusLaw {
    /// Evaluates `(r, r', r'', r''')` at `t`.
    pub fn eval_jet3(&self, t: f64) -> (f64, f64, f64, f64) {
        match *self {
            Self::Constant(r) => (r, 0.0, 0.0, 0.0),
            Self::Cubic([r0, r1, r2, r3]) => {
                let s = 1.0 - t;
                let s2 = s * s;
                let t2 = t * t;
                let val = s2 * s * r0 + 3.0 * s2 * t * r1 + 3.0 * s * t2 * r2 + t2 * t * r3;
                let q0 = r1 - r0;
                let q1 = r2 - r1;
                let q2 = r3 - r2;
                let d1 = 3.0 * (s2 * q0 + 2.0 * s * t * q1 + t2 * q2);
                let d2 = 6.0 * (s * (q1 - q0) + t * (q2 - q1));
                let d3 = 6.0 * ((q2 - q1) - (q1 - q0));
                (val, d1, d2, d3)
            }
        }
    }
}

/// Procedural variable-radius canal surface (§I.3.2, no arc-length or RMF required):
/// `X(u, v) = c(u) - r(u) λ(u) T(u) + r(u) √(1 - λ(u)²) (cos v · e1(u) + sin v · e2(u))`
/// where `λ(u) = r'(u) / ||c'(u)||`, `|λ| < 1`, and `(e1, e2)` is a smooth
/// orthogonal normal-plane frame built from `ref_dir` projected perpendicular to `T(u)`.
#[derive(Clone, Debug, PartialEq)]
pub struct CanalDef {
    /// Spine curve `c(u)`.
    pub spine: CubicCurve3,
    /// Radius law `r(u)`.
    pub radius: RadiusLaw,
    /// Reference direction not collinear with `c'(u)` defining the `v = 0` meridian.
    pub ref_dir: [f64; 3],
    /// Whether the outward normal points away from the spine (`true` for boss, `false` for fillet).
    pub outward_radial: bool,
}

impl CanalDef {
    /// Evaluates the point and outward normal of the variable-radius canal at `(u, v)`.
    pub fn eval_point_and_normal(
        &self,
        uv: [f64; 2],
    ) -> Result<([f64; 3], [f64; 3]), ProcGeomRefusal> {
        let [u, v] = uv;
        let (c, c1, _, _) = self.spine.eval_jet3(u);
        let (r, r1, _, _) = self.radius.eval_jet3(u);
        let speed = norm(c1);
        if !(speed > 1.0e-12 && r > 1.0e-12 && speed.is_finite() && r.is_finite()) {
            return Err(ProcGeomRefusal::DegenerateEvaluation);
        }
        let tangent = scale(c1, 1.0 / speed);
        let lambda = r1 / speed;
        const MAX_CANAL_SLOPE: f64 = 1.0 - 1.0e-9; // H-3: dimensionless slope margin
        if !lambda.abs().lt(&MAX_CANAL_SLOPE) {
            return Err(ProcGeomRefusal::FocalCollapse);
        }
        let radial_scale = (1.0 - lambda * lambda).sqrt();
        // Project ref_dir perpendicular to tangent.
        let proj = sub(self.ref_dir, scale(tangent, dot(self.ref_dir, tangent)));
        let e1 = normalize(proj).ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
        let e2 = cross(tangent, e1);
        let (sv, cv) = v.sin_cos();
        let e_theta = add(scale(e1, cv), scale(e2, sv));
        let unit_from_center = add(scale(tangent, -lambda), scale(e_theta, radial_scale));
        let p = add(c, scale(unit_from_center, r));
        let n = if self.outward_radial {
            unit_from_center
        } else {
            neg(unit_from_center)
        };
        Ok((p, n))
    }

    /// Evaluates a 2nd-order surface jet via exact point formula + centered
    /// high-order finite-difference partials (error `O(h⁴) ~ 1e-12`) for the
    /// procedural canal; analytical characteristic-circle normal is exact.
    pub fn eval_jet2(&self, uv: [f64; 2]) -> Result<SurfaceJet2, ProcGeomRefusal> {
        let (p, n) = self.eval_point_and_normal(uv)?;
        let h = 1.0e-5_f64;
        let eval_p = |u: f64, v: f64| -> Result<[f64; 3], ProcGeomRefusal> {
            Ok(self.eval_point_and_normal([u, v])?.0)
        };
        let eval_n = |u: f64, v: f64| -> Result<[f64; 3], ProcGeomRefusal> {
            Ok(self.eval_point_and_normal([u, v])?.1)
        };
        let [u, v] = uv;
        let p_up = eval_p(u + h, v)?;
        let p_um = eval_p(u - h, v)?;
        let p_vp = eval_p(u, v + h)?;
        let p_vm = eval_p(u, v - h)?;
        let p_pp = eval_p(u + h, v + h)?;
        let p_pm = eval_p(u + h, v - h)?;
        let p_mp = eval_p(u - h, v + h)?;
        let p_mm = eval_p(u - h, v - h)?;
        let du = scale(sub(p_up, p_um), 0.5 / h);
        let dv = scale(sub(p_vp, p_vm), 0.5 / h);
        let duu = scale(sub(add(p_up, p_um), scale(p, 2.0)), 1.0 / (h * h));
        let dvv = scale(sub(add(p_vp, p_vm), scale(p, 2.0)), 1.0 / (h * h));
        let duv = scale(sub(sub(p_pp, p_pm), sub(p_mp, p_mm)), 0.25 / (h * h));
        let nu = scale(sub(eval_n(u + h, v)?, eval_n(u - h, v)?), 0.5 / h);
        let nv = scale(sub(eval_n(u, v + h)?, eval_n(u, v - h)?), 0.5 / h);
        Ok(SurfaceJet2 {
            p,
            du,
            dv,
            duu,
            duv,
            dvv,
            normal: n,
            normal_u: nu,
            normal_v: nv,
        })
    }
}

/// Ruled procedural draft surface:
/// `S(u, v) = C(u) + v · (cos α · pull_dir + sin α · m(u))`,
/// where `m(u) = normalize(C'(u) × pull_dir)` is the unit outward normal to the
/// pull-direction ruling plane.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftDef {
    /// Base curve `C(u)`.
    pub base_curve: CubicCurve3,
    /// Unit pull direction.
    pub pull_dir: [f64; 3],
    /// Draft angle `α` in radians (`|α| < π/2`).
    pub draft_angle: f64,
}

impl DraftDef {
    /// Evaluates point `(u, v)` on the ruled draft surface.
    pub fn eval_point(&self, uv: [f64; 2]) -> Result<[f64; 3], ProcGeomRefusal> {
        let [u, v] = uv;
        let (c, c1, _, _) = self.base_curve.eval_jet3(u);
        let pull = normalize(self.pull_dir).ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
        let m = normalize(cross(c1, pull)).ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
        let (sa, ca) = self.draft_angle.sin_cos();
        let ruling = add(scale(pull, ca), scale(m, sa));
        Ok(add(c, scale(ruling, v)))
    }

    /// Evaluates a 2nd-order surface jet on the ruled draft surface.
    pub fn eval_jet2(&self, uv: [f64; 2]) -> Result<SurfaceJet2, ProcGeomRefusal> {
        let [u, v] = uv;
        let p = self.eval_point(uv)?;
        let h = 1.0e-5_f64;
        let p_up = self.eval_point([u + h, v])?;
        let p_um = self.eval_point([u - h, v])?;
        let p_vp = self.eval_point([u, v + h])?;
        let p_vm = self.eval_point([u, v - h])?;
        let p_pp = self.eval_point([u + h, v + h])?;
        let p_pm = self.eval_point([u + h, v - h])?;
        let p_mp = self.eval_point([u - h, v + h])?;
        let p_mm = self.eval_point([u - h, v - h])?;
        let du = scale(sub(p_up, p_um), 0.5 / h);
        let dv = scale(sub(p_vp, p_vm), 0.5 / h);
        let duu = scale(sub(add(p_up, p_um), scale(p, 2.0)), 1.0 / (h * h));
        let dvv = [0.0, 0.0, 0.0]; // Ruled in v => S_vv == 0 identically.
        let duv = scale(sub(sub(p_pp, p_pm), sub(p_mp, p_mm)), 0.25 / (h * h));
        jet2_from_partials(p, du, dv, duu, duv, dvv)
    }
}

// ---------------------------------------------------------------------------
// Surface jets (1st, 2nd, and demand-driven 3rd order)
// ---------------------------------------------------------------------------

/// 1st-order procedural surface jet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceJet1 {
    /// Surface position `S(u, v)`.
    pub p: [f64; 3],
    /// First partial derivative `∂S/∂u`.
    pub du: [f64; 3],
    /// First partial derivative `∂S/∂v`.
    pub dv: [f64; 3],
    /// Unit outward surface normal `n(u, v)`.
    pub normal: [f64; 3],
}

/// 2nd-order procedural surface jet (including unit-normal partials `n_u, n_v`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceJet2 {
    /// Surface position `S(u, v)`.
    pub p: [f64; 3],
    /// First partial derivative `∂S/∂u`.
    pub du: [f64; 3],
    /// First partial derivative `∂S/∂v`.
    pub dv: [f64; 3],
    /// Second partial derivative `∂²S/∂u²`.
    pub duu: [f64; 3],
    /// Mixed second partial derivative `∂²S/∂u∂v`.
    pub duv: [f64; 3],
    /// Second partial derivative `∂²S/∂v²`.
    pub dvv: [f64; 3],
    /// Unit outward surface normal `n(u, v)`.
    pub normal: [f64; 3],
    /// First partial of unit normal `∂n/∂u`.
    pub normal_u: [f64; 3],
    /// First partial of unit normal `∂n/∂v`.
    pub normal_v: [f64; 3],
}

/// Demand-driven 3rd-order procedural surface jet (supports exact 2nd
/// derivatives of 1st-level offsets without numeric differentiation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceJet3 {
    /// Embedded 2nd-order jet.
    pub jet2: SurfaceJet2,
    /// Third partial derivative `∂³S/∂u³`.
    pub duuu: [f64; 3],
    /// Third partial derivative `∂³S/∂u²∂v`.
    pub duuv: [f64; 3],
    /// Third partial derivative `∂³S/∂u∂v²`.
    pub duvv: [f64; 3],
    /// Third partial derivative `∂³S/∂v³`.
    pub dvvv: [f64; 3],
}

/// Computes `SurfaceJet2` from position and 1st/2nd partials, deriving exact
/// unit normal `n = (S_u × S_v) / ||S_u × S_v||` and its derivatives `n_u, n_v`.
fn jet2_from_partials(
    p: [f64; 3],
    du: [f64; 3],
    dv: [f64; 3],
    duu: [f64; 3],
    duv: [f64; 3],
    dvv: [f64; 3],
) -> Result<SurfaceJet2, ProcGeomRefusal> {
    let n_raw = cross(du, dv);
    let len = norm(n_raw);
    if !(len > 1.0e-14 && len.is_finite()) {
        return Err(ProcGeomRefusal::DegenerateEvaluation);
    }
    let inv = 1.0 / len;
    let n = scale(n_raw, inv);
    let nr_u = add(cross(duu, dv), cross(du, duv));
    let nr_v = add(cross(duv, dv), cross(du, dvv));
    let normal_u = scale(sub(nr_u, scale(n, dot(n, nr_u))), inv);
    let normal_v = scale(sub(nr_v, scale(n, dot(n, nr_v))), inv);
    Ok(SurfaceJet2 {
        p,
        du,
        dv,
        duu,
        duv,
        dvv,
        normal: n,
        normal_u,
        normal_v,
    })
}

/// Builds `SurfaceJet3` with an explicit outward unit normal direction (handles
/// poles where `S_u × S_v = 0` cleanly when analytic outward normal is known).
fn jet3_from_partials_and_outward(
    p: [f64; 3],
    j1: ([f64; 3], [f64; 3]),
    j2: ([f64; 3], [f64; 3], [f64; 3]),
    j3: ([f64; 3], [f64; 3], [f64; 3], [f64; 3]),
    outward: [f64; 3],
) -> SurfaceJet3 {
    let (du, dv) = j1;
    let (duu, duv, dvv) = j2;
    let (duuu, duuv, duvv, dvvv) = j3;
    let n_unit = normalize(outward).unwrap_or([0.0, 0.0, 1.0]);
    let n_raw = cross(du, dv);
    let len = norm(n_raw);
    let (normal, normal_u, normal_v) = if len > 1.0e-14 && len.is_finite() {
        let sign = if dot(n_raw, n_unit) >= 0.0 { 1.0 } else { -1.0 };
        let inv = sign / len;
        let n = scale(n_raw, inv);
        let nr_u = scale(add(cross(duu, dv), cross(du, duv)), sign);
        let nr_v = scale(add(cross(duv, dv), cross(du, dvv)), sign);
        let inv_pos = 1.0 / len;
        let nu = scale(sub(nr_u, scale(n, dot(n, nr_u))), inv_pos);
        let nv = scale(sub(nr_v, scale(n, dot(n, nr_v))), inv_pos);
        (n, nu, nv)
    } else {
        (n_unit, [0.0; 3], [0.0; 3])
    };
    SurfaceJet3 {
        jet2: SurfaceJet2 {
            p,
            du,
            dv,
            duu,
            duv,
            dvv,
            normal,
            normal_u,
            normal_v,
        },
        duuu,
        duuv,
        duvv,
        dvvv,
    }
}

/// Evaluates the exact 2nd-order jet of a 1st-level offset `O = S + d · n`
/// from the base surface's 3rd-order jet `SurfaceJet3` (zero numeric
/// differentiation).
pub fn offset_jet2_from_base_jet3(
    base: &SurfaceJet3,
    d: f64,
) -> Result<SurfaceJet2, ProcGeomRefusal> {
    let j = &base.jet2;
    let n_raw = cross(j.du, j.dv);
    let len = norm(n_raw);
    if !(len > 1.0e-14 && len.is_finite()) {
        return Err(ProcGeomRefusal::DegenerateEvaluation);
    }
    let sign = if dot(n_raw, j.normal) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let r = scale(n_raw, sign);
    let inv = 1.0 / len;
    let n = scale(r, inv);

    let r_u = scale(add(cross(j.duu, j.dv), cross(j.du, j.duv)), sign);
    let r_v = scale(add(cross(j.duv, j.dv), cross(j.du, j.dvv)), sign);
    let r_uu = scale(
        add(
            add(cross(base.duuu, j.dv), scale(cross(j.duu, j.duv), 2.0)),
            cross(j.du, base.duuv),
        ),
        sign,
    );
    let r_uv = scale(
        add(
            add(cross(base.duuv, j.dv), cross(j.duu, j.dvv)),
            cross(j.du, base.duvv),
        ),
        sign,
    );
    let r_vv = scale(
        add(
            add(cross(base.duvv, j.dv), scale(cross(j.duv, j.dvv), 2.0)),
            cross(j.du, base.dvvv),
        ),
        sign,
    );

    // Since r = len * n:
    // len_a = n · r_a
    // n_a = (r_a - len_a * n) / len
    // len_ab = n_b · r_a + n · r_ab
    // n_ab = (r_ab - len_a * n_b - len_b * n_a - len_ab * n) / len
    let len_u = dot(n, r_u);
    let len_v = dot(n, r_v);
    let n_u = scale(sub(r_u, scale(n, len_u)), inv);
    let n_v = scale(sub(r_v, scale(n, len_v)), inv);

    let len_uu = dot(n_u, r_u) + dot(n, r_uu);
    let len_uv = dot(n_v, r_u) + dot(n, r_uv);
    let len_vv = dot(n_v, r_v) + dot(n, r_vv);

    let n_uu = scale(
        sub(sub(r_uu, scale(n_u, 2.0 * len_u)), scale(n, len_uu)),
        inv,
    );
    let n_uv = scale(
        sub(
            sub(sub(r_uv, scale(n_v, len_u)), scale(n_u, len_v)),
            scale(n, len_uv),
        ),
        inv,
    );
    let n_vv = scale(
        sub(sub(r_vv, scale(n_v, 2.0 * len_v)), scale(n, len_vv)),
        inv,
    );

    let p = add(j.p, scale(n, d));
    let du = add(j.du, scale(n_u, d));
    let dv = add(j.dv, scale(n_v, d));
    let duu = add(j.duu, scale(n_uu, d));
    let duv = add(j.duv, scale(n_uv, d));
    let dvv = add(j.dvv, scale(n_vv, d));
    // Parallel offset shares the unit normal `n` on a focal-regular chart.
    Ok(SurfaceJet2 {
        p,
        du,
        dv,
        duu,
        duv,
        dvv,
        normal: n,
        normal_u: n_u,
        normal_v: n_v,
    })
}

type BasisDerivs3 = (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>);

/// Demand-driven 3rd-order B-spline basis derivatives (Piegl & Tiller A2.3)
/// for arbitrary derivative order `max_order` (`<= 3`).
fn bspline_basis_derivs3(knots: &[f64], p: usize, count: usize, t: f64) -> BasisDerivs3 {
    #[inline]
    fn get1(v: &[f64], i: usize) -> f64 {
        v.get(i).copied().unwrap_or(0.0)
    }
    #[inline]
    fn set1(v: &mut [f64], i: usize, val: f64) {
        if let Some(slot) = v.get_mut(i) {
            *slot = val;
        }
    }
    #[inline]
    fn get2(grid: &[Vec<f64>], r: usize, c: usize) -> f64 {
        grid.get(r)
            .and_then(|row| row.get(c))
            .copied()
            .unwrap_or(0.0)
    }
    #[inline]
    fn set2(grid: &mut [Vec<f64>], r: usize, c: usize, val: f64) {
        if let Some(slot) = grid.get_mut(r).and_then(|row| row.get_mut(c)) {
            *slot = val;
        }
    }

    let mut val = vec![0.0; count];
    let mut d1 = vec![0.0; count];
    let mut d2 = vec![0.0; count];
    let mut d3 = vec![0.0; count];
    let tc = t.clamp(get1(knots, p), get1(knots, count));
    let mut span = p;
    while span + 1 < count && matches!(knots.get(span + 1), Some(&k) if k <= tc) {
        span += 1;
    }
    let m = p + 1;
    let mut ndu = vec![vec![0.0_f64; m]; m];
    set2(&mut ndu, 0, 0, 1.0);
    let mut left = vec![0.0_f64; m];
    let mut right = vec![0.0_f64; m];
    for j in 1..=p {
        let lj = tc - get1(knots, span + 1 - j);
        let rj = get1(knots, span + j) - tc;
        set1(&mut left, j, lj);
        set1(&mut right, j, rj);
        let mut saved = 0.0;
        for r in 0..j {
            let ndu_jr = get1(&right, r + 1) + get1(&left, j - r);
            set2(&mut ndu, j, r, ndu_jr);
            let temp = if ndu_jr != 0.0 {
                get2(&ndu, r, j - 1) / ndu_jr
            } else {
                0.0
            };
            set2(&mut ndu, r, j, saved + get1(&right, r + 1) * temp);
            saved = get1(&left, j - r) * temp;
        }
        set2(&mut ndu, j, j, saved);
    }
    let max_k = 3.min(p);
    let mut ders = vec![vec![0.0_f64; m]; 4];
    for j in 0..=p {
        set2(&mut ders, 0, j, get2(&ndu, j, p));
    }
    let mut a_prev = vec![0.0_f64; m];
    let mut a_curr = vec![0.0_f64; m];
    for r in 0..=p {
        set1(&mut a_prev, 0, 1.0);
        for k in 1..=max_k {
            let mut d = 0.0;
            let rk = r as isize - k as isize;
            let pk = (p - k) as isize;
            if r >= k {
                let rk_u = rk as usize;
                let pk_u = pk as usize;
                let denom = get2(&ndu, (pk + 1) as usize, rk_u);
                let val_0 = if denom != 0.0 {
                    get1(&a_prev, 0) / denom
                } else {
                    0.0
                };
                set1(&mut a_curr, 0, val_0);
                d = val_0 * get2(&ndu, rk_u, pk_u);
            }
            let j1 = if rk >= -1 { 1usize } else { (-rk) as usize };
            let j2 = if (r as isize - 1) <= pk { k - 1 } else { p - r };
            for j in j1..=j2 {
                let rk_j = (rk + j as isize) as usize;
                let pk_u = pk as usize;
                let denom = get2(&ndu, (pk + 1) as usize, rk_j);
                let val_j = if denom != 0.0 {
                    (get1(&a_prev, j) - get1(&a_prev, j - 1)) / denom
                } else {
                    0.0
                };
                set1(&mut a_curr, j, val_j);
                d += val_j * get2(&ndu, rk_j, pk_u);
            }
            if (r as isize) <= pk {
                let pk_u = pk as usize;
                let denom = get2(&ndu, (pk + 1) as usize, r);
                let val_k = if denom != 0.0 {
                    -get1(&a_prev, k - 1) / denom
                } else {
                    0.0
                };
                set1(&mut a_curr, k, val_k);
                d += val_k * get2(&ndu, r, pk_u);
            }
            set2(&mut ders, k, r, d);
            std::mem::swap(&mut a_prev, &mut a_curr);
        }
    }
    let mut r_fac = p as f64;
    for k in 1..=max_k {
        for j in 0..=p {
            if let Some(slot) = ders.get_mut(k).and_then(|row| row.get_mut(j)) {
                *slot *= r_fac;
            }
        }
        r_fac *= p.saturating_sub(k) as f64;
    }
    for j in 0..=p {
        let idx = span - p + j;
        set1(&mut val, idx, get2(&ders, 0, j));
        set1(&mut d1, idx, get2(&ders, 1, j));
        set1(&mut d2, idx, get2(&ders, 2, j));
        set1(&mut d3, idx, get2(&ders, 3, j));
    }
    (val, d1, d2, d3)
}

/// Evaluates the exact 3rd-order rational surface jet of a [`RationalNet`] via
/// Cox-de Boor A2.3 basis derivatives and the Leibniz rational quotient rule.
pub fn eval_rational_jet3(net: &RationalNet, uv: [f64; 2]) -> Result<SurfaceJet3, ProcGeomRefusal> {
    let (du_deg, dv_deg) = net.degrees();
    let ku = net.knots_u();
    let kv = net.knots_v();
    let cu = ku
        .len()
        .checked_sub(du_deg + 1)
        .ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
    let cv = kv
        .len()
        .checked_sub(dv_deg + 1)
        .ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
    let (bu0, bu1, bu2, bu3) = bspline_basis_derivs3(ku, du_deg, cu, uv[0]);
    let (bv0, bv1, bv2, bv3) = bspline_basis_derivs3(kv, dv_deg, cv, uv[1]);

    // Accumulate homogeneous derivatives A^{(a,b)} and W^{(a,b)} for a+b <= 3.
    let mut a = [[[0.0_f64; 3]; 4]; 4];
    let mut w = [[0.0_f64; 4]; 4];
    let pts = net.points();
    let wts = net.weights();
    for j in 0..cv {
        let bv_j = [
            bv0.get(j).copied().unwrap_or(0.0),
            bv1.get(j).copied().unwrap_or(0.0),
            bv2.get(j).copied().unwrap_or(0.0),
            bv3.get(j).copied().unwrap_or(0.0),
        ];
        if bv_j.iter().all(|&x| x == 0.0) {
            continue;
        }
        for i in 0..cu {
            let bu_i = [
                bu0.get(i).copied().unwrap_or(0.0),
                bu1.get(i).copied().unwrap_or(0.0),
                bu2.get(i).copied().unwrap_or(0.0),
                bu3.get(i).copied().unwrap_or(0.0),
            ];
            if bu_i.iter().all(|&x| x == 0.0) {
                continue;
            }
            let idx = i + cu * j;
            let wt = wts.get(idx).copied().unwrap_or(0.0);
            let pt = pts.get(idx).copied().unwrap_or([0.0; 3]);
            for (du_o, (w_row, a_row)) in w.iter_mut().zip(a.iter_mut()).enumerate() {
                let bu_val = bu_i.get(du_o).copied().unwrap_or(0.0);
                for (dv_o, (w_cell, a_cell)) in w_row
                    .iter_mut()
                    .zip(a_row.iter_mut())
                    .take(4 - du_o)
                    .enumerate()
                {
                    let c = bu_val * bv_j.get(dv_o).copied().unwrap_or(0.0) * wt;
                    if c == 0.0 {
                        continue;
                    }
                    *w_cell += c;
                    a_cell[0] += c * pt[0];
                    a_cell[1] += c * pt[1];
                    a_cell[2] += c * pt[2];
                }
            }
        }
    }

    let w00 = w[0][0];
    if !(w00.abs() > 1.0e-15 && w00.is_finite()) {
        return Err(ProcGeomRefusal::DegenerateEvaluation);
    }
    let inv = 1.0 / w00;
    let mut s = [[[0.0_f64; 3]; 4]; 4];
    let bin = [
        [1.0, 0.0, 0.0, 0.0],
        [1.0, 1.0, 0.0, 0.0],
        [1.0, 2.0, 1.0, 0.0],
        [1.0, 3.0, 3.0, 1.0],
    ];
    // Leibniz formula: S^{(p,q)} = (A^{(p,q)} - Σ_{(i,j)!=(0,0)} C(p,i)C(q,j) W^{(i,j)} S^{(p-i,q-j)}) / W^{(0,0)}.
    for total in 0..=3 {
        for p in 0..=total {
            let q = total - p;
            let mut acc = a.get(p).and_then(|r| r.get(q)).copied().unwrap_or([0.0; 3]);
            for i in 0..=p {
                for j in 0..=q {
                    if i == 0 && j == 0 {
                        continue;
                    }
                    let bp = bin.get(p).and_then(|r| r.get(i)).copied().unwrap_or(0.0);
                    let bq = bin.get(q).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
                    let wij = w.get(i).and_then(|r| r.get(j)).copied().unwrap_or(0.0);
                    let coeff = bp * bq * wij;
                    let s_ij = s
                        .get(p - i)
                        .and_then(|r| r.get(q - j))
                        .copied()
                        .unwrap_or([0.0; 3]);
                    acc[0] -= coeff * s_ij[0];
                    acc[1] -= coeff * s_ij[1];
                    acc[2] -= coeff * s_ij[2];
                }
            }
            if let Some(cell) = s.get_mut(p).and_then(|r| r.get_mut(q)) {
                *cell = scale(acc, inv);
            }
        }
    }

    let jet2 = jet2_from_partials(s[0][0], s[1][0], s[0][1], s[2][0], s[1][1], s[0][2])?;
    Ok(SurfaceJet3 {
        jet2,
        duuu: s[3][0],
        duuv: s[2][1],
        duvv: s[1][2],
        dvvv: s[0][3],
    })
}

// ---------------------------------------------------------------------------
// Auxiliary unit-normal constraint system (§I.2.2)
// ---------------------------------------------------------------------------

/// Auxiliary unit-normal constraint residual & Jacobian over `(u, v, n) ∈ ℝ⁵`:
/// - `C₀(u, v, n) = n · S_u(u, v) = 0`
/// - `C₁(u, v, n) = n · S_v(u, v) = 0`
/// - `C₂(u, v, n) = 0.5 * (||n||² - 1) = 0`
///
/// Uses **only `<=` 2nd source derivatives** (`SurfaceJet2`), eliminating
/// `D³`/`D⁴` derivative cascades in nested offset/canal constraint systems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AuxNormalSystem {
    /// Residual `[n · S_u, n · S_v, 0.5 * (||n||² - 1)]`.
    pub residual: [f64; 3],
    /// `3 × 5` Jacobian with columns `[∂/∂u, ∂/∂v, ∂/∂n_x, ∂/∂n_y, ∂/∂n_z]`.
    pub jacobian: [[f64; 5]; 3],
}

impl AuxNormalSystem {
    /// Evaluates the auxiliary normal constraint and its exact `3 × 5` Jacobian
    /// from a 2nd-order source surface jet.
    pub fn eval(base_jet2: &SurfaceJet2, n: [f64; 3]) -> Self {
        let r0 = dot(n, base_jet2.du);
        let r1 = dot(n, base_jet2.dv);
        let r2 = 0.5 * (dot(n, n) - 1.0);
        let jac = [
            [
                dot(n, base_jet2.duu),
                dot(n, base_jet2.duv),
                base_jet2.du[0],
                base_jet2.du[1],
                base_jet2.du[2],
            ],
            [
                dot(n, base_jet2.duv),
                dot(n, base_jet2.dvv),
                base_jet2.dv[0],
                base_jet2.dv[1],
                base_jet2.dv[2],
            ],
            [0.0, 0.0, n[0], n[1], n[2]],
        ];
        Self {
            residual: [r0, r1, r2],
            jacobian: jac,
        }
    }

    /// Evaluates the offset point `S(u, v) + d · n` and its `3 × 5` Jacobian
    /// `[S_u, S_v, d·I₃]` with respect to `(u, v, n)` using only 1st source
    /// derivatives.
    pub fn eval_offset_point_and_jac(
        base_jet1: &SurfaceJet1,
        n: [f64; 3],
        d: f64,
    ) -> ([f64; 3], [[f64; 5]; 3]) {
        let pt = add(base_jet1.p, scale(n, d));
        let jac = [
            [base_jet1.du[0], base_jet1.dv[0], d, 0.0, 0.0],
            [base_jet1.du[1], base_jet1.dv[1], 0.0, d, 0.0],
            [base_jet1.du[2], base_jet1.dv[2], 0.0, 0.0, d],
        ];
        (pt, jac)
    }
}

// ---------------------------------------------------------------------------
// ChartRegularity & Exact Bernstein Pole Deflation (§I.2.5)
// ---------------------------------------------------------------------------

/// One of the four parameter boundaries of a tensor-product patch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PatchSide {
    /// `u = 0` boundary.
    UMin,
    /// `u = 1` boundary.
    UMax,
    /// `v = 0` boundary.
    VMin,
    /// `v = 1` boundary.
    VMax,
}

/// Classification of an intrinsic chart singularity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SingularityKind {
    /// Collapsed boundary whose deflated unit limit normals vary along the
    /// collapsed edge (e.g., a circular cone apex).
    IntrinsicApex,
    /// Deflated normal numerator vanishes or fails hemisphere positivity
    /// (cusp, pinch, or fold).
    NonHemisphereQuotient,
    /// Interior Jacobian `||S_u × S_v||` drops to zero away from collapsed sides.
    InteriorDegeneracy,
}

/// Deflated polynomial normal numerator `M*` where `M = (boundary factor)^k · M*`,
/// stored in row-major Bernstein coefficient order (`width = dv + 1`).
#[derive(Clone, Debug, PartialEq)]
pub struct DeflatedNumerator {
    /// Tensor-Bernstein bidegree `(du, dv)` of `M*`.
    pub degree: (usize, usize),
    /// Row-major Bernstein coefficients (`(du + 1) * (dv + 1)`).
    pub coeffs: Vec<[f64; 3]>,
}

impl DeflatedNumerator {
    /// Certified lower bound `min_i (c · coeff_i)` over the closed box `[0, 1]²`
    /// by the Bernstein convex-hull property. Returns `None` unless strictly
    /// positive and finite.
    pub fn direction_margin(&self, c: [f64; 3]) -> Option<f64> {
        let mut min = f64::INFINITY;
        for e in &self.coeffs {
            let d = dot(c, *e);
            if d < min {
                min = d;
            }
        }
        if min.is_finite() && min > 0.0 {
            Some(min)
        } else {
            None
        }
    }

    /// Evaluates the deflated normal numerator `M*(u, v)` at `uv ∈ [0, 1]²` via
    /// exact Bernstein evaluation (returns finite nonzero vector even on the
    /// collapsed boundary itself).
    pub fn eval_uv(&self, uv: [f64; 2]) -> [f64; 3] {
        let (du, dv) = self.degree;
        let bu = bernstein_basis(du, uv[0].clamp(0.0, 1.0));
        let bv = bernstein_basis(dv, uv[1].clamp(0.0, 1.0));
        let width = dv + 1;
        let mut acc = [0.0; 3];
        for (i, &bi) in bu.iter().enumerate() {
            for (j, &bj) in bv.iter().enumerate() {
                let Some(&c) = self.coeffs.get(i * width + j) else {
                    continue;
                };
                let w = bi * bj;
                acc[0] += w * c[0];
                acc[1] += w * c[1];
                acc[2] += w * c[2];
            }
        }
        acc
    }
}

/// Exact Bernstein pole-deflation certificate for one collapsed patch boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct DeflationCertificate {
    /// The collapsed boundary side.
    pub boundary: PatchSide,
    /// Exact collapsed 3-D point `P`.
    pub collapse_point: [f64; 3],
    /// Multiplicity `k >= 1` of the divided-out linear boundary factor.
    pub multiplicity: usize,
    /// Exact quotient normal numerator `M*`.
    pub quotient: DeflatedNumerator,
}

/// Uniform chart regularity classification (§I.2.5) consumed by normal, offset,
/// and SSI evaluators.
#[derive(Clone, Debug, PartialEq)]
pub enum ChartRegularity {
    /// Everywhere regular over the active domain (`||S_u × S_v|| >= min_normal_norm > 0`).
    Regular {
        /// Minimum observed `||S_u × S_v||` across the audited grid.
        min_normal_norm: f64,
    },
    /// Intentional collapsed parameter boundary with exact Bernstein factor
    /// division `M = factor^k · M*` (zero remainder proven).
    CollapsedBoundary {
        /// Exact deflation certificate containing `k` and `M*`.
        certificate: DeflationCertificate,
        /// Certified hemisphere margin `min_i (c · M*_i) > 0` when established.
        hemisphere_margin: Option<f64>,
        /// True for removable chart poles (unique limit unit normal along the
        /// collapsed slice, e.g., polar sphere patch); false for intrinsic
        /// conical apexes whose limit unit normals vary around the apex.
        removable_pole: bool,
        /// Maximum angular spread (radians) of unit `M*` along the collapsed side.
        limit_normal_spread_rad: f64,
    },
    /// Intrinsic geometric singularity (non-unique limit normal cone, cusp, or
    /// vanishing interior Jacobian).
    Singular {
        /// Affected patch side, when localized to a boundary.
        side: Option<PatchSide>,
        /// Classification of the intrinsic singularity.
        reason: SingularityKind,
    },
    /// Regularity could not be certified on this domain.
    Unresolved,
}

type VecNet = Vec<Vec<[f64; 3]>>;
type ScalarNet = Vec<Vec<f64>>;

fn binom(n: usize, k: usize) -> f64 {
    let k = k.min(n - k);
    let mut r = 1.0_f64;
    for i in 1..=k {
        r *= (n - k + i) as f64 / i as f64;
    }
    r
}

fn bernstein_basis(degree: usize, t: f64) -> Vec<f64> {
    let mut b = vec![0.0; degree + 1];
    if let Some(b0) = b.first_mut() {
        *b0 = 1.0;
    }
    let s = 1.0 - t;
    for j in 1..=degree {
        let mut saved = 0.0;
        for k in 0..j {
            let temp = b.get(k).copied().unwrap_or(0.0);
            if let Some(slot) = b.get_mut(k) {
                *slot = saved + s * temp;
            }
            saved = t * temp;
        }
        if let Some(slot) = b.get_mut(j) {
            *slot = saved;
        }
    }
    b
}

fn vec_column_is_zero(net: &[Vec<[f64; 3]>], j: usize) -> bool {
    net.iter()
        .all(|row| matches!(row.get(j), Some(&e) if e[0] == 0.0 && e[1] == 0.0 && e[2] == 0.0))
}

fn elevate_v_vec(net: &[Vec<[f64; 3]>]) -> VecNet {
    let m = net.len();
    let n = net.first().map_or(0, |r| r.len().saturating_sub(1));
    let mut out = vec![vec![[0.0, 0.0, 0.0]; n + 2]; m];
    for (src_row, dst_row) in net.iter().zip(out.iter_mut()) {
        for (j, slot) in dst_row.iter_mut().enumerate() {
            let s = j as f64 / (n + 1) as f64;
            if j == 0 {
                *slot = src_row.first().copied().unwrap_or([0.0; 3]);
            } else if j == n + 1 {
                *slot = src_row.get(n).copied().unwrap_or([0.0; 3]);
            } else if let (Some(&lo), Some(&hi)) = (src_row.get(j - 1), src_row.get(j)) {
                *slot = [
                    s * lo[0] + (1.0 - s) * hi[0],
                    s * lo[1] + (1.0 - s) * hi[1],
                    s * lo[2] + (1.0 - s) * hi[2],
                ];
            }
        }
    }
    out
}

fn elevate_v_scalar(net: &[Vec<f64>]) -> ScalarNet {
    let m = net.len();
    let n = net.first().map_or(0, |r| r.len().saturating_sub(1));
    let mut out = vec![vec![0.0; n + 2]; m];
    for (src_row, dst_row) in net.iter().zip(out.iter_mut()) {
        for (j, slot) in dst_row.iter_mut().enumerate() {
            let s = j as f64 / (n + 1) as f64;
            if j == 0 {
                *slot = src_row.first().copied().unwrap_or(0.0);
            } else if j == n + 1 {
                *slot = src_row.get(n).copied().unwrap_or(0.0);
            } else if let (Some(&lo), Some(&hi)) = (src_row.get(j - 1), src_row.get(j)) {
                *slot = s * lo + (1.0 - s) * hi;
            }
        }
    }
    out
}

fn reduce_weight_exact(weights: &[Vec<f64>]) -> ScalarNet {
    let mut w = weights.to_vec();
    loop {
        let n_cols = w.first().map_or(0, Vec::len);
        let cols_eq =
            n_cols > 1 && (1..n_cols).all(|j| w.iter().all(|row| row.get(j) == row.first()));
        if !cols_eq {
            break;
        }
        for row in &mut w {
            row.truncate(1);
        }
    }
    if let Some(first) = w.first() {
        if w.len() > 1 && w.iter().skip(1).all(|row| row == first) {
            w.truncate(1);
        }
    }
    w
}

fn diff_v_vec(net: &[Vec<[f64; 3]>]) -> VecNet {
    let n = net.first().map_or(0, |r| r.len().saturating_sub(1));
    if n == 0 {
        return Vec::new();
    }
    let s = n as f64;
    net.iter()
        .map(|row| {
            row.iter()
                .zip(row.iter().skip(1))
                .map(|(&lo, &hi)| scale(sub(hi, lo), s))
                .collect()
        })
        .collect()
}

fn diff_u_vec(net: &[Vec<[f64; 3]>]) -> VecNet {
    let m = net.len().saturating_sub(1);
    if m == 0 {
        return Vec::new();
    }
    let s = m as f64;
    net.iter()
        .zip(net.iter().skip(1))
        .map(|(lo_row, hi_row)| {
            lo_row
                .iter()
                .zip(hi_row.iter())
                .map(|(&lo, &hi)| scale(sub(hi, lo), s))
                .collect()
        })
        .collect()
}

fn diff_v_scalar(weights: &[Vec<f64>]) -> ScalarNet {
    let n = weights.first().map_or(0, |r| r.len().saturating_sub(1));
    if n == 0 {
        return Vec::new();
    }
    let s = n as f64;
    weights
        .iter()
        .map(|row| {
            row.iter()
                .zip(row.iter().skip(1))
                .map(|(&lo, &hi)| s * (hi - lo))
                .collect()
        })
        .collect()
}

fn diff_u_scalar(weights: &[Vec<f64>]) -> ScalarNet {
    let m = weights.len().saturating_sub(1);
    if m == 0 {
        return Vec::new();
    }
    let s = m as f64;
    weights
        .iter()
        .zip(weights.iter().skip(1))
        .map(|(lo_row, hi_row)| {
            lo_row
                .iter()
                .zip(hi_row.iter())
                .map(|(&lo, &hi)| s * (hi - lo))
                .collect()
        })
        .collect()
}

fn vec_times_vec_cross(a: &[Vec<[f64; 3]>], b: &[Vec<[f64; 3]>]) -> VecNet {
    let ma = a.len().saturating_sub(1);
    let na = a.first().map_or(0, |r| r.len().saturating_sub(1));
    let mb = b.len().saturating_sub(1);
    let nb = b.first().map_or(0, |r| r.len().saturating_sub(1));
    let (m, n) = (ma + mb, na + nb);
    let mut out = vec![vec![[0.0, 0.0, 0.0]; n + 1]; m + 1];
    for (i1, row_a) in a.iter().enumerate() {
        for (i2, row_b) in b.iter().enumerate() {
            let wu = binom(ma, i1) * binom(mb, i2) / binom(m, i1 + i2);
            for (j1, &va) in row_a.iter().enumerate() {
                for (j2, &vb) in row_b.iter().enumerate() {
                    let wv = binom(na, j1) * binom(nb, j2) / binom(n, j1 + j2);
                    let c = cross(va, vb);
                    if let Some(o) = out.get_mut(i1 + i2).and_then(|r| r.get_mut(j1 + j2)) {
                        let w = wu * wv;
                        o[0] += w * c[0];
                        o[1] += w * c[1];
                        o[2] += w * c[2];
                    }
                }
            }
        }
    }
    out
}

fn scalar_times_vec(a: &[Vec<f64>], b: &[Vec<[f64; 3]>]) -> VecNet {
    let ma = a.len().saturating_sub(1);
    let na = a.first().map_or(0, |r| r.len().saturating_sub(1));
    let mb = b.len().saturating_sub(1);
    let nb = b.first().map_or(0, |r| r.len().saturating_sub(1));
    let (m, n) = (ma + mb, na + nb);
    let mut out = vec![vec![[0.0, 0.0, 0.0]; n + 1]; m + 1];
    for (i1, row_a) in a.iter().enumerate() {
        for (i2, row_b) in b.iter().enumerate() {
            let wu = binom(ma, i1) * binom(mb, i2) / binom(m, i1 + i2);
            for (j1, &sa) in row_a.iter().enumerate() {
                for (j2, &eb) in row_b.iter().enumerate() {
                    let wv = binom(na, j1) * binom(nb, j2) / binom(n, j1 + j2);
                    let w = wu * wv * sa;
                    if let Some(o) = out.get_mut(i1 + i2).and_then(|r| r.get_mut(j1 + j2)) {
                        o[0] += w * eb[0];
                        o[1] += w * eb[1];
                        o[2] += w * eb[2];
                    }
                }
            }
        }
    }
    out
}

fn vec_net_sub(a: &[Vec<[f64; 3]>], b: &[Vec<[f64; 3]>]) -> VecNet {
    a.iter()
        .zip(b.iter())
        .map(|(ra, rb)| {
            ra.iter()
                .zip(rb.iter())
                .map(|(&ea, &eb)| sub(ea, eb))
                .collect()
        })
        .collect()
}

fn recenter_numerator(numerator: &[Vec<[f64; 3]>], weights: &[Vec<f64>], p: [f64; 3]) -> VecNet {
    numerator
        .iter()
        .zip(weights.iter())
        .map(|(row_a, row_w)| {
            row_a
                .iter()
                .zip(row_w.iter())
                .map(|(&a, &w)| sub(a, scale(p, w)))
                .collect()
        })
        .collect()
}

fn assemble_normal_numerator(numerator: &[Vec<[f64; 3]>], weights: &[Vec<f64>]) -> VecNet {
    let au = diff_u_vec(numerator);
    let av = diff_v_vec(numerator);
    let cross_u_v = vec_times_vec_cross(&au, &av);
    let mut m = scalar_times_vec(weights, &cross_u_v);
    if weights.len() > 1 {
        let wu = diff_u_scalar(weights);
        let cross_a_v = vec_times_vec_cross(numerator, &av);
        let term = scalar_times_vec(&wu, &cross_a_v);
        m = vec_net_sub(&m, &term);
    }
    if matches!(weights.first(), Some(r) if r.len() > 1) {
        let wv = diff_v_scalar(weights);
        let cross_u_a = vec_times_vec_cross(&au, numerator);
        let term = scalar_times_vec(&wv, &cross_u_a);
        m = vec_net_sub(&m, &term);
    }
    m
}

fn deflate_v_boundary(m: &[Vec<[f64; 3]>], at_max: bool) -> (usize, VecNet) {
    let mut g = m.to_vec();
    let mut multiplicity = 0usize;
    while matches!(g.first(), Some(r) if r.len() > 1) {
        let n = g.first().map_or(0, |r| r.len().saturating_sub(1));
        let slice = if at_max { n } else { 0 };
        if !vec_column_is_zero(&g, slice) {
            break;
        }
        let s_n = n as f64;
        g = g
            .iter()
            .map(|row| {
                if at_max {
                    row.iter()
                        .take(n)
                        .enumerate()
                        .map(|(k, &v)| scale(v, s_n / (n - k) as f64))
                        .collect()
                } else {
                    row.iter()
                        .skip(1)
                        .enumerate()
                        .map(|(k, &v)| scale(v, s_n / (k + 1) as f64))
                        .collect()
                }
            })
            .collect();
        multiplicity += 1;
    }
    (multiplicity, g)
}

fn transpose_vec(net: &[Vec<[f64; 3]>]) -> VecNet {
    let rows = net.len();
    let cols = net.first().map_or(0, Vec::len);
    let mut out = vec![vec![[0.0; 3]; rows]; cols];
    for (i, row) in net.iter().enumerate() {
        for (j, &val) in row.iter().enumerate() {
            if let Some(slot) = out.get_mut(j).and_then(|r| r.get_mut(i)) {
                *slot = val;
            }
        }
    }
    out
}

fn transpose_scalar(net: &[Vec<f64>]) -> ScalarNet {
    let rows = net.len();
    let cols = net.first().map_or(0, Vec::len);
    let mut out = vec![vec![0.0; rows]; cols];
    for (i, row) in net.iter().enumerate() {
        for (j, &val) in row.iter().enumerate() {
            if let Some(slot) = out.get_mut(j).and_then(|r| r.get_mut(i)) {
                *slot = val;
            }
        }
    }
    out
}

fn deflate_along_v(
    numerator: &VecNet,
    weights: &ScalarNet,
    at_max: bool,
) -> Result<([f64; 3], usize, VecNet), ProcGeomRefusal> {
    let cols = numerator.first().map_or(0, Vec::len);
    let slice = if at_max { cols.saturating_sub(1) } else { 0 };
    let w0 = weights
        .first()
        .and_then(|r| r.get(slice))
        .copied()
        .unwrap_or(0.0);
    if !(w0.abs() > 0.0 && w0.is_finite()) {
        return Err(ProcGeomRefusal::DegenerateEvaluation);
    }
    let n0 = numerator
        .first()
        .and_then(|r| r.get(slice))
        .copied()
        .unwrap_or([0.0; 3]);
    let p = scale(n0, 1.0 / w0);
    let recentered = recenter_numerator(numerator, weights, p);
    if !vec_column_is_zero(&recentered, slice) {
        return Err(ProcGeomRefusal::BoundaryNotExactCollapse);
    }
    let weights_minimal = reduce_weight_exact(weights);
    let m = assemble_normal_numerator(&recentered, &weights_minimal);
    let (multiplicity, quotient) = deflate_v_boundary(&m, at_max);
    if multiplicity == 0 {
        return Err(ProcGeomRefusal::BoundaryNotExactCollapse);
    }
    Ok((p, multiplicity, quotient))
}

/// Extracts single-span homogeneous Bernstein grids `(A, W)` from a
/// single-span clamped [`RationalNet`]. Returns `Err` if multi-span.
fn rational_net_to_bezier_grids(net: &RationalNet) -> Result<(VecNet, ScalarNet), ProcGeomRefusal> {
    let (du, dv) = net.degrees();
    let cu = net
        .knots_u()
        .len()
        .checked_sub(du + 1)
        .ok_or(ProcGeomRefusal::InvalidInput("malformed u knots"))?;
    let cv = net
        .knots_v()
        .len()
        .checked_sub(dv + 1)
        .ok_or(ProcGeomRefusal::InvalidInput("malformed v knots"))?;
    if cu != du + 1 || cv != dv + 1 {
        return Err(ProcGeomRefusal::InvalidInput(
            "deflation expects single-span Bezier RationalNet",
        ));
    }
    let pts = net.points();
    let wts = net.weights();
    let mut num = vec![vec![[0.0; 3]; cv]; cu];
    let mut w = vec![vec![0.0; cv]; cu];
    for (i, (w_row, num_row)) in w.iter_mut().zip(num.iter_mut()).enumerate() {
        for (j, (w_cell, num_cell)) in w_row.iter_mut().zip(num_row.iter_mut()).enumerate() {
            let idx = i + cu * j;
            let wt = wts.get(idx).copied().unwrap_or(0.0);
            let pt = pts.get(idx).copied().unwrap_or([0.0; 3]);
            *w_cell = wt;
            *num_cell = scale(pt, wt);
        }
    }
    Ok((num, w))
}

/// Exact Bernstein boundary-factor division on a single-span [`RationalNet`]
/// (C0 port of `truck-certified/src/construct/deflate.rs::deflate_factor`).
///
/// Divides `(1 - v)`, `v`, `(1 - u)`, or `u` out of the exact polynomial normal
/// numerator `M` with a proven zero remainder (`== 0.0`). Near-collapses refuse
/// typed [`ProcGeomRefusal::BoundaryNotExactCollapse`].
pub fn deflate_rational_net(
    net: &RationalNet,
    boundary: PatchSide,
) -> Result<DeflationCertificate, ProcGeomRefusal> {
    let (numerator, weights) = rational_net_to_bezier_grids(net)?;
    let (collapse_point, multiplicity, quotient_grid) = match boundary {
        PatchSide::VMax => deflate_along_v(&numerator, &weights, true)?,
        PatchSide::VMin => deflate_along_v(&numerator, &weights, false)?,
        PatchSide::UMax | PatchSide::UMin => {
            let at_max = boundary == PatchSide::UMax;
            let (p, mult, q) = deflate_along_v(
                &transpose_vec(&numerator),
                &transpose_scalar(&weights),
                at_max,
            )?;
            // Transposing swaps u <-> v, which negates A_u × A_v; restore original orientation.
            let mut qt = transpose_vec(&q);
            for row in &mut qt {
                for c in row {
                    *c = neg(*c);
                }
            }
            (p, mult, qt)
        }
    };
    let q_cols = quotient_grid.first().map_or(0, Vec::len);
    let degree = (
        quotient_grid.len().saturating_sub(1),
        q_cols.saturating_sub(1),
    );
    let mut coeffs = Vec::with_capacity(quotient_grid.len() * q_cols);
    for row in &quotient_grid {
        coeffs.extend_from_slice(row);
    }
    witness::event("c0", "pole_deflations");
    Ok(DeflationCertificate {
        boundary,
        collapse_point,
        multiplicity,
        quotient: DeflatedNumerator { degree, coeffs },
    })
}

/// Certifies the deflated interior via the Bernstein hemisphere test
/// `min_i (direction · M*_i) > 0`.
pub fn certify_deflated_interior(
    cert: &DeflationCertificate,
    direction: [f64; 3],
) -> Result<f64, ProcGeomRefusal> {
    cert.quotient
        .direction_margin(direction)
        .ok_or(ProcGeomRefusal::ConditioningBelowThreshold)
}

/// Classifies the [`ChartRegularity`] of a [`RationalNet`]:
/// 1. Checks all four sides for exact point-collapse (`deflate_rational_net`).
/// 2. When a collapsed side is certified:
///    - Evaluates unit limit normals along the collapsed boundary via `M*` to
///      measure angular spread: unique limit normal (`spread <= 1e-6 rad`) with
///      a certified hemisphere direction `c · M* > 0` => **removable chart pole**
///      (`removable_pole: true`); sweeping limit normal cone (`spread > 1e-6`)
///      => **intrinsic apex** (`removable_pole: false`).
/// 3. When no side is collapsed, audits the interior Jacobian norm across a
///    regular grid.
pub fn classify_rational_regularity(net: &RationalNet) -> ChartRegularity {
    let sides = [
        PatchSide::VMax,
        PatchSide::VMin,
        PatchSide::UMax,
        PatchSide::UMin,
    ];
    for side in sides {
        if let Ok(cert) = deflate_rational_net(net, side) {
            // Sample limit unit normals along the collapsed boundary.
            let samples = 17usize;
            let mut unit_normals = Vec::with_capacity(samples);
            let mut sum = [0.0; 3];
            for k in 0..samples {
                let s = k as f64 / (samples - 1) as f64;
                let uv = match side {
                    PatchSide::UMin => [0.0, s],
                    PatchSide::UMax => [1.0, s],
                    PatchSide::VMin => [s, 0.0],
                    PatchSide::VMax => [s, 1.0],
                };
                let mv = cert.quotient.eval_uv(uv);
                if let Some(u_dir) = normalize(mv) {
                    sum = add(sum, u_dir);
                    unit_normals.push(u_dir);
                }
            }
            let Some(&first_un) = unit_normals.first() else {
                return ChartRegularity::Singular {
                    side: Some(side),
                    reason: SingularityKind::NonHemisphereQuotient,
                };
            };
            // Compute max pairwise angular spread from the mean limit normal
            // via the chord-angle formula (avoids acos cancellation near 0).
            let mean_dir = normalize(sum).unwrap_or(first_un);
            let mut max_angle = 0.0_f64;
            for &un in &unit_normals {
                let half_chord = (0.5 * norm(sub(mean_dir, un))).clamp(0.0, 1.0);
                let ang = 2.0 * half_chord.asin();
                if ang > max_angle {
                    max_angle = ang;
                }
            }
            // Also try the mean of all quotient coefficients as candidate hemisphere direction.
            let mut coeff_sum = [0.0; 3];
            for &c in &cert.quotient.coeffs {
                coeff_sum = add(coeff_sum, c);
            }
            let hem_margin = normalize(coeff_sum)
                .and_then(|dir| cert.quotient.direction_margin(dir))
                .or_else(|| cert.quotient.direction_margin(mean_dir));
            let removable_pole = max_angle <= 1.0e-6 && hem_margin.is_some();
            return ChartRegularity::CollapsedBoundary {
                certificate: cert,
                hemisphere_margin: hem_margin,
                removable_pole,
                limit_normal_spread_rad: max_angle,
            };
        }
    }

    // No exact collapsed boundary: audit Jacobian norm across an interior + boundary grid.
    let grid = 5usize;
    let mut min_n = f64::INFINITY;
    for iu in 0..=grid {
        let u = iu as f64 / grid as f64;
        for iv in 0..=grid {
            let v = iv as f64 / grid as f64;
            let Some((_, du, dv)) = net.eval_jet_uv([u, v]) else {
                return ChartRegularity::Unresolved;
            };
            let n_len = norm(cross(du, dv));
            if !n_len.is_finite() {
                return ChartRegularity::Unresolved;
            }
            if n_len < min_n {
                min_n = n_len;
            }
        }
    }
    if min_n > 1.0e-12 {
        ChartRegularity::Regular {
            min_normal_norm: min_n,
        }
    } else {
        ChartRegularity::Singular {
            side: None,
            reason: SingularityKind::InteriorDegeneracy,
        }
    }
}

/// Evaluates a finite unit surface normal on a [`RationalNet`], falling back
/// cleanly to the deflated quotient `M*(u, v)` when `(u, v)` approaches or sits
/// on a certified collapsed boundary.
pub fn eval_regularized_normal(
    net: &RationalNet,
    regularity: &ChartRegularity,
    uv: [f64; 2],
) -> Result<[f64; 3], ProcGeomRefusal> {
    if let Some((_, du, dv)) = net.eval_jet_uv(uv) {
        let n_raw = cross(du, dv);
        if norm(n_raw) > 1.0e-12 {
            if let Some(n) = normalize(n_raw) {
                return Ok(n);
            }
        }
    }
    match regularity {
        ChartRegularity::CollapsedBoundary { certificate, .. } => {
            normalize(certificate.quotient.eval_uv(uv)).ok_or(ProcGeomRefusal::DegenerateEvaluation)
        }
        ChartRegularity::Regular { .. }
        | ChartRegularity::Singular { .. }
        | ChartRegularity::Unresolved => Err(ProcGeomRefusal::DegenerateEvaluation),
    }
}

/// Exact seam identification between two single-span [`RationalNet`] patches
/// (C0 port of `deflate.rs::seam_identified`): tests `A₀·W₁ − A₁·W₀ ≡ 0` on
/// degree-aligned Bernstein boundary curves (both forward and reversed).
pub fn seam_identified_nets(
    patch_a: &RationalNet,
    patch_b: &RationalNet,
) -> Result<Option<(PatchSide, PatchSide, bool)>, ProcGeomRefusal> {
    let (na, wa) = rational_net_to_bezier_grids(patch_a)?;
    let (nb, wb) = rational_net_to_bezier_grids(patch_b)?;
    let sides = [
        PatchSide::UMin,
        PatchSide::UMax,
        PatchSide::VMin,
        PatchSide::VMax,
    ];
    let extract = |num: &VecNet, w: &ScalarNet, side: PatchSide| -> (Vec<[f64; 3]>, Vec<f64>) {
        match side {
            PatchSide::UMin => (
                num.first().cloned().unwrap_or_default(),
                w.first().cloned().unwrap_or_default(),
            ),
            PatchSide::UMax => (
                num.last().cloned().unwrap_or_default(),
                w.last().cloned().unwrap_or_default(),
            ),
            PatchSide::VMin => (
                num.iter().filter_map(|r| r.first().copied()).collect(),
                w.iter().filter_map(|r| r.first().copied()).collect(),
            ),
            PatchSide::VMax => {
                let j = num.first().map_or(0, |r| r.len().saturating_sub(1));
                (
                    num.iter().filter_map(|r| r.get(j).copied()).collect(),
                    w.iter().filter_map(|r| r.get(j).copied()).collect(),
                )
            }
        }
    };
    let curve_prod = |num: &[[f64; 3]], weights: &[f64]| -> Vec<[f64; 3]> {
        let d = num.len().saturating_sub(1);
        let mut out = vec![[0.0; 3]; 2 * d + 1];
        for (i, &e) in num.iter().enumerate() {
            for (j, &wj) in weights.iter().enumerate() {
                let coeff = binom(d, i) * binom(d, j) / binom(2 * d, i + j) * wj;
                if let Some(o) = out.get_mut(i + j) {
                    o[0] += coeff * e[0];
                    o[1] += coeff * e[1];
                    o[2] += coeff * e[2];
                }
            }
        }
        out
    };
    let elevate_to = |num: &[[f64; 3]], w: &[f64], target: usize| -> (Vec<[f64; 3]>, Vec<f64>) {
        let mut nv = vec![num.to_vec()];
        let mut wv = vec![w.to_vec()];
        while nv.first().map_or(0, |r| r.len().saturating_sub(1)) < target {
            nv = elevate_v_vec(&nv);
            wv = elevate_v_scalar(&wv);
        }
        (
            nv.into_iter().next().unwrap_or_default(),
            wv.into_iter().next().unwrap_or_default(),
        )
    };

    for sa in sides {
        let (ca_n, ca_w) = extract(&na, &wa, sa);
        for sb in sides {
            let (cb_n, cb_w) = extract(&nb, &wb, sb);
            for reversed in [false, true] {
                let (bn, bw) = if reversed {
                    (
                        cb_n.iter().rev().copied().collect::<Vec<_>>(),
                        cb_w.iter().rev().copied().collect::<Vec<_>>(),
                    )
                } else {
                    (cb_n.clone(), cb_w.clone())
                };
                let target = (ca_n.len() - 1).max(bn.len() - 1);
                let (ean, eaw) = elevate_to(&ca_n, &ca_w, target);
                let (ebn, ebw) = elevate_to(&bn, &bw, target);
                let p1 = curve_prod(&ean, &ebw);
                let p2 = curve_prod(&ebn, &eaw);
                if p1
                    .iter()
                    .zip(p2.iter())
                    .all(|(x, y)| x[0] == y[0] && x[1] == y[1] && x[2] == y[2])
                {
                    return Ok(Some((sa, sb, reversed)));
                }
            }
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------------
// Interned SurfaceDef DAG & Local Exact Rewrites (§I.2.1)
// ---------------------------------------------------------------------------

/// Immutable procedural surface definition stored inside a [`SurfaceDag`].
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceDef {
    /// Exact closed-form analytic carrier.
    Analytic(AnalyticSurface),
    /// Live rational tensor-product B-spline patch.
    Rational {
        /// Underlying rational tensor-product patch.
        net: Arc<RationalNet>,
        /// Cached chart regularity classification.
        regularity: ChartRegularity,
    },
    /// Procedural offset `S + distance · n` referencing its base by [`SurfaceId`].
    Offset {
        /// Base surface handle.
        base: SurfaceId,
        /// Signed offset distance along the base outward normal.
        distance: f64,
        /// Whether `base` is certified focal-regular across `[0, distance]`
        /// (required before parallel-chart composition `O_b(O_a(S)) = O_{a+b}(S)`).
        focal_regular: bool,
    },
    /// Procedural constant- or variable-radius canal surface.
    Canal(CanalDef),
    /// Procedural ruled draft surface.
    Draft(DraftDef),
    /// Rigid-transformed procedural surface.
    Transformed {
        /// Base surface handle.
        base: SurfaceId,
        /// Rigid transform applied to the base surface.
        rigid: RigidTransform,
    },
    /// Active parameter-domain restriction with monotonic cache-invalidation version.
    Restricted {
        /// Base surface handle.
        base: SurfaceId,
        /// Active parameter domain box.
        domain: DomainBox,
        /// Monotonic version tag invalidating stale cache entries.
        version: ActiveDomainVersion,
    },
}

/// Interned procedural surface dependency DAG (no recursive deep copying).
#[derive(Clone, Debug, Default)]
pub struct SurfaceDag {
    nodes: Vec<SurfaceDef>,
    next_domain_version: u64,
}

impl SurfaceDag {
    /// Creates an empty procedural surface DAG.
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            next_domain_version: 1,
        }
    }

    /// Number of interned nodes in the DAG.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// True when the DAG contains zero nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Looks up a node definition by [`SurfaceId`].
    pub fn get(&self, id: SurfaceId) -> Result<&SurfaceDef, ProcGeomRefusal> {
        self.nodes
            .get(id.0 as usize)
            .ok_or(ProcGeomRefusal::UnknownSurface(id))
    }

    /// Returns the active domain version of a node (`0` for unrestricted nodes).
    pub fn domain_version(&self, id: SurfaceId) -> Result<ActiveDomainVersion, ProcGeomRefusal> {
        match self.get(id)? {
            SurfaceDef::Restricted { version, .. } => Ok(*version),
            SurfaceDef::Analytic(_)
            | SurfaceDef::Rational { .. }
            | SurfaceDef::Offset { .. }
            | SurfaceDef::Canal(_)
            | SurfaceDef::Draft(_)
            | SurfaceDef::Transformed { .. } => Ok(ActiveDomainVersion(0)),
        }
    }

    /// Interns a node (reusing an existing identical `SurfaceDef` when present).
    fn intern_raw(&mut self, def: SurfaceDef) -> SurfaceId {
        if let Some(pos) = self.nodes.iter().position(|existing| existing == &def) {
            return SurfaceId(pos as u32);
        }
        let id = SurfaceId(self.nodes.len() as u32);
        self.nodes.push(def);
        id
    }

    /// Interns an [`AnalyticSurface`].
    pub fn add_analytic(&mut self, surface: AnalyticSurface) -> SurfaceId {
        self.intern_raw(SurfaceDef::Analytic(surface))
    }

    /// Interns a live [`RationalNet`] and classifies its [`ChartRegularity`].
    pub fn add_rational(&mut self, net: Arc<RationalNet>) -> SurfaceId {
        let regularity = classify_rational_regularity(&net);
        self.intern_raw(SurfaceDef::Rational { net, regularity })
    }

    /// Interns a live [`FaceCarrier`] into the DAG (analytic fast path or rational).
    pub fn add_face_carrier(
        &mut self,
        carrier: &FaceCarrier,
    ) -> Result<SurfaceId, ProcGeomRefusal> {
        if let Some(analytic) = AnalyticSurface::from_face_carrier(carrier) {
            return Ok(self.add_analytic(analytic));
        }
        match carrier {
            FaceCarrier::Rational { net } => Ok(self.add_rational(Arc::new(net.clone()))),
            FaceCarrier::Faceted => {
                Err(ProcGeomRefusal::InvalidInput("faceted carrier unsupported"))
            }
            FaceCarrier::Plane { .. }
            | FaceCarrier::Cylinder { .. }
            | FaceCarrier::Cone { .. }
            | FaceCarrier::Sphere { .. }
            | FaceCarrier::Torus { .. } => {
                Err(ProcGeomRefusal::InvalidInput("degenerate analytic carrier"))
            }
        }
    }

    /// Interns a procedural [`CanalDef`].
    pub fn add_canal(&mut self, canal: CanalDef) -> SurfaceId {
        self.intern_raw(SurfaceDef::Canal(canal))
    }

    /// Interns a procedural [`DraftDef`].
    pub fn add_draft(&mut self, draft: DraftDef) -> SurfaceId {
        self.intern_raw(SurfaceDef::Draft(draft))
    }

    /// Interns an offset `O_d(base)` applying exact local DAG rewrites (§I.2.1):
    /// 1. `O_0(S) = S` (zero-distance collapse).
    /// 2. `O_d(Analytic(A)) = Analytic(A.exact_offset(d))`.
    /// 3. `O_b(O_a(S)) = O_{a+b}(S)` **only** when both `focal_regular` flags
    ///    are certified `true` (never unconditionally for regularized solids).
    pub fn add_offset(
        &mut self,
        base: SurfaceId,
        distance: f64,
        focal_regular: bool,
    ) -> Result<SurfaceId, ProcGeomRefusal> {
        if !distance.is_finite() {
            return Err(ProcGeomRefusal::InvalidInput("non-finite offset distance"));
        }
        // Rewrite 1: zero-distance collapse.
        if distance == 0.0 {
            let _ = self.get(base)?;
            witness::event("c0", "dag_rewrites");
            return Ok(base);
        }
        let base_def = self.get(base)?.clone();
        match base_def {
            // Rewrite 2: immediate analytic specialization.
            SurfaceDef::Analytic(analytic) => {
                let specialized = analytic.exact_offset(distance)?;
                witness::event("c0", "dag_rewrites");
                Ok(self.add_analytic(specialized))
            }
            // Rewrite 3: regular parallel-chart composition (only when BOTH are focal_regular).
            SurfaceDef::Offset {
                base: inner,
                distance: a,
                focal_regular: inner_regular,
            } if focal_regular && inner_regular => {
                let sum = a + distance;
                witness::event("c0", "dag_rewrites");
                if sum == 0.0 {
                    Ok(inner)
                } else {
                    self.add_offset(inner, sum, true)
                }
            }
            SurfaceDef::Rational { .. }
            | SurfaceDef::Offset { .. }
            | SurfaceDef::Canal(_)
            | SurfaceDef::Draft(_)
            | SurfaceDef::Transformed { .. }
            | SurfaceDef::Restricted { .. } => Ok(self.intern_raw(SurfaceDef::Offset {
                base,
                distance,
                focal_regular,
            })),
        }
    }

    /// Interns a rigid transform `T(base)`, folding identity, nested transforms,
    /// and analytic surfaces directly.
    pub fn add_transformed(
        &mut self,
        base: SurfaceId,
        rigid: RigidTransform,
    ) -> Result<SurfaceId, ProcGeomRefusal> {
        let base_def = self.get(base)?.clone();
        if rigid.is_identity() {
            witness::event("c0", "dag_rewrites");
            return Ok(base);
        }
        match base_def {
            SurfaceDef::Analytic(analytic) => {
                witness::event("c0", "dag_rewrites");
                Ok(self.add_analytic(analytic.transform(&rigid)))
            }
            SurfaceDef::Transformed {
                base: inner,
                rigid: inner_tf,
            } => {
                witness::event("c0", "dag_rewrites");
                let combined = rigid.compose(&inner_tf);
                if combined.is_identity() {
                    Ok(inner)
                } else {
                    self.add_transformed(inner, combined)
                }
            }
            SurfaceDef::Rational { .. }
            | SurfaceDef::Offset { .. }
            | SurfaceDef::Canal(_)
            | SurfaceDef::Draft(_)
            | SurfaceDef::Restricted { .. } => {
                Ok(self.intern_raw(SurfaceDef::Transformed { base, rigid }))
            }
        }
    }

    /// Interns an active-domain restriction with a fresh monotonic
    /// [`ActiveDomainVersion`], collapsing nested restrictions by exact domain
    /// intersection.
    pub fn add_restricted(
        &mut self,
        base: SurfaceId,
        domain: DomainBox,
    ) -> Result<SurfaceId, ProcGeomRefusal> {
        let base_def = self.get(base)?.clone();
        match base_def {
            SurfaceDef::Restricted {
                base: inner,
                domain: prev,
                version: _,
            } => {
                let inter = prev
                    .intersect(&domain)
                    .ok_or(ProcGeomRefusal::InvalidDomain)?;
                witness::event("c0", "dag_rewrites");
                let ver = ActiveDomainVersion(self.next_domain_version);
                self.next_domain_version += 1;
                Ok(self.intern_raw(SurfaceDef::Restricted {
                    base: inner,
                    domain: inter,
                    version: ver,
                }))
            }
            SurfaceDef::Rational { .. } if domain.is_unit() => {
                witness::event("c0", "dag_rewrites");
                Ok(base)
            }
            SurfaceDef::Analytic(_)
            | SurfaceDef::Rational { .. }
            | SurfaceDef::Offset { .. }
            | SurfaceDef::Canal(_)
            | SurfaceDef::Draft(_)
            | SurfaceDef::Transformed { .. } => {
                let ver = ActiveDomainVersion(self.next_domain_version);
                self.next_domain_version += 1;
                Ok(self.intern_raw(SurfaceDef::Restricted {
                    base,
                    domain,
                    version: ver,
                }))
            }
        }
    }

    /// Evaluates a fast 1st-order jet on any node in the DAG.
    pub fn eval_jet1(&self, id: SurfaceId, uv: [f64; 2]) -> Result<SurfaceJet1, ProcGeomRefusal> {
        match self.get(id)? {
            SurfaceDef::Analytic(a) => {
                let j = a.eval_jet3(uv)?.jet2;
                Ok(SurfaceJet1 {
                    p: j.p,
                    du: j.du,
                    dv: j.dv,
                    normal: j.normal,
                })
            }
            SurfaceDef::Rational { net, regularity } => {
                let (p, du, dv) = net
                    .eval_jet_uv(uv)
                    .ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
                let normal = eval_regularized_normal(net, regularity, uv)?;
                Ok(SurfaceJet1 { p, du, dv, normal })
            }
            SurfaceDef::Offset {
                base,
                distance,
                focal_regular: _,
            } => {
                let j2 = self.eval_jet2(*base, uv)?;
                Ok(SurfaceJet1 {
                    p: add(j2.p, scale(j2.normal, *distance)),
                    du: add(j2.du, scale(j2.normal_u, *distance)),
                    dv: add(j2.dv, scale(j2.normal_v, *distance)),
                    normal: j2.normal,
                })
            }
            SurfaceDef::Canal(canal) => {
                let j2 = canal.eval_jet2(uv)?;
                Ok(SurfaceJet1 {
                    p: j2.p,
                    du: j2.du,
                    dv: j2.dv,
                    normal: j2.normal,
                })
            }
            SurfaceDef::Draft(draft) => {
                let j2 = draft.eval_jet2(uv)?;
                Ok(SurfaceJet1 {
                    p: j2.p,
                    du: j2.du,
                    dv: j2.dv,
                    normal: j2.normal,
                })
            }
            SurfaceDef::Transformed { base, rigid } => {
                let j1 = self.eval_jet1(*base, uv)?;
                Ok(SurfaceJet1 {
                    p: rigid.map_point(j1.p),
                    du: rigid.map_dir(j1.du),
                    dv: rigid.map_dir(j1.dv),
                    normal: rigid.map_dir(j1.normal),
                })
            }
            SurfaceDef::Restricted {
                base,
                domain,
                version: _,
            } => {
                let eps = 1.0e-12;
                if uv[0] < domain.u[0] - eps
                    || uv[0] > domain.u[1] + eps
                    || uv[1] < domain.v[0] - eps
                    || uv[1] > domain.v[1] + eps
                {
                    return Err(ProcGeomRefusal::InvalidDomain);
                }
                self.eval_jet1(*base, uv)
            }
        }
    }

    /// Evaluates a 2nd-order surface jet on any node in the DAG (using exact
    /// 3-jet propagation for 1st-level procedural offsets).
    pub fn eval_jet2(&self, id: SurfaceId, uv: [f64; 2]) -> Result<SurfaceJet2, ProcGeomRefusal> {
        match self.get(id)? {
            SurfaceDef::Analytic(a) => Ok(a.eval_jet3(uv)?.jet2),
            SurfaceDef::Rational { net, .. } => {
                let j = net
                    .eval_jet2_uv(uv)
                    .ok_or(ProcGeomRefusal::DegenerateEvaluation)?;
                jet2_from_partials(j.point, j.du, j.dv, j.duu, j.duv, j.dvv)
            }
            SurfaceDef::Offset {
                base,
                distance,
                focal_regular: _,
            } => {
                let b3 = self.eval_jet3(*base, uv)?;
                offset_jet2_from_base_jet3(&b3, *distance)
            }
            SurfaceDef::Canal(canal) => canal.eval_jet2(uv),
            SurfaceDef::Draft(draft) => draft.eval_jet2(uv),
            SurfaceDef::Transformed { base, rigid } => {
                let j2 = self.eval_jet2(*base, uv)?;
                Ok(SurfaceJet2 {
                    p: rigid.map_point(j2.p),
                    du: rigid.map_dir(j2.du),
                    dv: rigid.map_dir(j2.dv),
                    duu: rigid.map_dir(j2.duu),
                    duv: rigid.map_dir(j2.duv),
                    dvv: rigid.map_dir(j2.dvv),
                    normal: rigid.map_dir(j2.normal),
                    normal_u: rigid.map_dir(j2.normal_u),
                    normal_v: rigid.map_dir(j2.normal_v),
                })
            }
            SurfaceDef::Restricted {
                base,
                domain,
                version: _,
            } => {
                let eps = 1.0e-12;
                if uv[0] < domain.u[0] - eps
                    || uv[0] > domain.u[1] + eps
                    || uv[1] < domain.v[0] - eps
                    || uv[1] > domain.v[1] + eps
                {
                    return Err(ProcGeomRefusal::InvalidDomain);
                }
                self.eval_jet2(*base, uv)
            }
        }
    }

    /// Demand-driven 3rd-order surface jet evaluation (exact on `Analytic`,
    /// `Rational`, `Transformed`, and `Restricted`; finite-difference fallback
    /// for deep procedural nodes where solvers should prefer [`AuxNormalSystem`]).
    pub fn eval_jet3(&self, id: SurfaceId, uv: [f64; 2]) -> Result<SurfaceJet3, ProcGeomRefusal> {
        match self.get(id)? {
            SurfaceDef::Analytic(a) => a.eval_jet3(uv),
            SurfaceDef::Rational { net, .. } => eval_rational_jet3(net, uv),
            SurfaceDef::Transformed { base, rigid } => {
                let b3 = self.eval_jet3(*base, uv)?;
                Ok(SurfaceJet3 {
                    jet2: SurfaceJet2 {
                        p: rigid.map_point(b3.jet2.p),
                        du: rigid.map_dir(b3.jet2.du),
                        dv: rigid.map_dir(b3.jet2.dv),
                        duu: rigid.map_dir(b3.jet2.duu),
                        duv: rigid.map_dir(b3.jet2.duv),
                        dvv: rigid.map_dir(b3.jet2.dvv),
                        normal: rigid.map_dir(b3.jet2.normal),
                        normal_u: rigid.map_dir(b3.jet2.normal_u),
                        normal_v: rigid.map_dir(b3.jet2.normal_v),
                    },
                    duuu: rigid.map_dir(b3.duuu),
                    duuv: rigid.map_dir(b3.duuv),
                    duvv: rigid.map_dir(b3.duvv),
                    dvvv: rigid.map_dir(b3.dvvv),
                })
            }
            SurfaceDef::Restricted { base, .. } => self.eval_jet3(*base, uv),
            SurfaceDef::Offset { .. } | SurfaceDef::Canal(_) | SurfaceDef::Draft(_) => {
                let j2 = self.eval_jet2(id, uv)?;
                let h = 1.0e-5_f64;
                let j_up = self.eval_jet2(id, [uv[0] + h, uv[1]])?;
                let j_um = self.eval_jet2(id, [uv[0] - h, uv[1]])?;
                let j_vp = self.eval_jet2(id, [uv[0], uv[1] + h])?;
                let j_vm = self.eval_jet2(id, [uv[0], uv[1] - h])?;
                Ok(SurfaceJet3 {
                    jet2: j2,
                    duuu: scale(sub(j_up.duu, j_um.duu), 0.5 / h),
                    duuv: scale(sub(j_up.duv, j_um.duv), 0.5 / h),
                    duvv: scale(sub(j_vp.duv, j_vm.duv), 0.5 / h),
                    dvvv: scale(sub(j_vp.dvv, j_vm.dvv), 0.5 / h),
                })
            }
        }
    }

    /// Returns the [`ChartRegularity`] of a DAG node (inheriting base regularity
    /// across rigid transforms and restrictions).
    pub fn regularity(&self, id: SurfaceId) -> Result<ChartRegularity, ProcGeomRefusal> {
        match self.get(id)? {
            SurfaceDef::Analytic(AnalyticSurface::Cone { .. }) => Ok(ChartRegularity::Singular {
                side: None,
                reason: SingularityKind::IntrinsicApex,
            }),
            SurfaceDef::Analytic(_) => Ok(ChartRegularity::Regular {
                min_normal_norm: 1.0,
            }),
            SurfaceDef::Rational { regularity, .. } => Ok(regularity.clone()),
            SurfaceDef::Offset {
                base,
                focal_regular,
                ..
            } => {
                if *focal_regular {
                    self.regularity(*base)
                } else {
                    Ok(ChartRegularity::Unresolved)
                }
            }
            SurfaceDef::Canal(_) | SurfaceDef::Draft(_) => Ok(ChartRegularity::Regular {
                min_normal_norm: 1.0,
            }),
            SurfaceDef::Transformed { base, .. } | SurfaceDef::Restricted { base, .. } => {
                self.regularity(*base)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Versioned Chart Cache (§I.2.4)
// ---------------------------------------------------------------------------

/// Axis-aligned bounding box in `ℝ³`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb3 {
    /// Minimum corner `(x_min, y_min, z_min)`.
    pub min: [f64; 3],
    /// Maximum corner `(x_max, y_max, z_max)`.
    pub max: [f64; 3],
}

/// Conservative unit-normal cone `(axis, cos_half_angle)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NormalCone {
    /// Unit central axis of the cone.
    pub axis: [f64; 3],
    /// Cosine of the half-opening angle (`min_i dot(axis, n_i)`).
    pub cos_half_angle: f64,
}

/// Cache key: `(geometry_id, parameter_domain, domain_version, jet_order)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChartCacheKey {
    /// Surface handle in the DAG.
    pub surface: SurfaceId,
    /// Bit-canonical parameter domain key.
    pub domain: DomainBoxKey,
    /// Active domain version tag.
    pub version: ActiveDomainVersion,
    /// Requested derivative order.
    pub jet_order: u8,
}

/// Cached chart summary accelerating broadphase, Newton predictors, and
/// normal-cone pruning while leaving the procedural [`SurfaceDag`] authoritative.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartEntry {
    /// Conservative 3-D axis-aligned bounding box.
    pub aabb: Aabb3,
    /// Conservative unit normal cone over the chart.
    pub normal_cone: Option<NormalCone>,
    /// Inherited chart regularity classification.
    pub regularity: ChartRegularity,
    /// Conservative local bilinear/Taylor value remainder `||S - S̃|| <= approx_e0`.
    pub approx_e0: f64,
    /// Conservative local 1st-derivative remainder `||DS - DS̃|| <= approx_e1`.
    pub approx_e1: f64,
}

/// Deterministic chart-level cache with hit/miss runtime witnesses.
#[derive(Clone, Debug, Default)]
pub struct ChartCache {
    entries: BTreeMap<ChartCacheKey, ChartEntry>,
}

impl ChartCache {
    /// Creates an empty chart cache.
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Number of cached chart entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks up or computes a [`ChartEntry`] for `(surface, domain, jet_order)`,
    /// automatically keying on the node's current [`ActiveDomainVersion`].
    pub fn get_or_build(
        &mut self,
        dag: &SurfaceDag,
        surface: SurfaceId,
        domain: DomainBox,
        jet_order: u8,
    ) -> Result<&ChartEntry, ProcGeomRefusal> {
        let version = dag.domain_version(surface)?;
        let key = ChartCacheKey {
            surface,
            domain: domain.key(),
            version,
            jet_order,
        };
        match self.entries.entry(key) {
            std::collections::btree_map::Entry::Occupied(entry) => {
                witness::event("c0", "chart_cache_hits");
                Ok(entry.into_mut())
            }
            std::collections::btree_map::Entry::Vacant(slot) => {
                witness::event("c0", "chart_cache_misses");
                let entry = build_chart_entry(dag, surface, domain)?;
                Ok(slot.insert(entry))
            }
        }
    }
}

fn build_chart_entry(
    dag: &SurfaceDag,
    surface: SurfaceId,
    domain: DomainBox,
) -> Result<ChartEntry, ProcGeomRefusal> {
    let n_grid = 5usize;
    let mut mn = [f64::INFINITY; 3];
    let mut mx = [f64::NEG_INFINITY; 3];
    let mut n_sum = [0.0; 3];
    let mut normals = Vec::with_capacity((n_grid + 1) * (n_grid + 1));

    // Corner positions for a bilinear reference approximant S̃(u, v) to estimate (e0, e1).
    let corners = [
        dag.eval_jet1(surface, [domain.u[0], domain.v[0]])?,
        dag.eval_jet1(surface, [domain.u[1], domain.v[0]])?,
        dag.eval_jet1(surface, [domain.u[0], domain.v[1]])?,
        dag.eval_jet1(surface, [domain.u[1], domain.v[1]])?,
    ];
    let du_span = (domain.u[1] - domain.u[0]).max(1.0e-15);
    let dv_span = (domain.v[1] - domain.v[0]).max(1.0e-15);
    let mut e0 = 0.0_f64;
    let mut e1 = 0.0_f64;

    for iu in 0..=n_grid {
        let su = iu as f64 / n_grid as f64;
        let u = domain.u[0] + su * (domain.u[1] - domain.u[0]);
        for iv in 0..=n_grid {
            let sv = iv as f64 / n_grid as f64;
            let v = domain.v[0] + sv * (domain.v[1] - domain.v[0]);
            let j1 = dag.eval_jet1(surface, [u, v])?;
            for ((mn_k, mx_k), &pk) in mn.iter_mut().zip(mx.iter_mut()).zip(j1.p.iter()) {
                *mn_k = mn_k.min(pk);
                *mx_k = mx_k.max(pk);
            }
            n_sum = add(n_sum, j1.normal);
            normals.push(j1.normal);

            // Bilinear interpolant S̃(su, sv) and its partial derivatives.
            let p_lin = add(
                add(
                    scale(corners[0].p, (1.0 - su) * (1.0 - sv)),
                    scale(corners[1].p, su * (1.0 - sv)),
                ),
                add(
                    scale(corners[2].p, (1.0 - su) * sv),
                    scale(corners[3].p, su * sv),
                ),
            );
            let du_lin = scale(
                add(
                    scale(sub(corners[1].p, corners[0].p), 1.0 - sv),
                    scale(sub(corners[3].p, corners[2].p), sv),
                ),
                1.0 / du_span,
            );
            let dv_lin = scale(
                add(
                    scale(sub(corners[2].p, corners[0].p), 1.0 - su),
                    scale(sub(corners[3].p, corners[1].p), su),
                ),
                1.0 / dv_span,
            );
            e0 = e0.max(norm(sub(j1.p, p_lin)));
            e1 = e1
                .max(norm(sub(j1.du, du_lin)))
                .max(norm(sub(j1.dv, dv_lin)));
        }
    }

    // Pad AABB conservatively by e0.
    let pad = e0 * 1.1 + 1.0e-12; // H-3: bounding box epsilon padding
    for (mn_k, mx_k) in mn.iter_mut().zip(mx.iter_mut()) {
        *mn_k -= pad;
        *mx_k += pad;
    }

    let normal_cone = normalize(n_sum).map(|axis| {
        let mut min_cos = 1.0_f64;
        for &n in &normals {
            min_cos = min_cos.min(dot(axis, n).clamp(-1.0, 1.0));
        }
        NormalCone {
            axis,
            cos_half_angle: min_cos,
        }
    });

    Ok(ChartEntry {
        aabb: Aabb3 { min: mn, max: mx },
        normal_cone,
        regularity: dag.regularity(surface)?,
        approx_e0: e0,
        approx_e1: e1,
    })
}

// ---------------------------------------------------------------------------
// Unit & Conformance Tests (C0)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_4;

    /// Builds a collapsed-pole bilinear/biquadratic sphere-cap patch at `v = 1`
    /// where `v = 1` collapses to `(0, 0, R)` with unique vertical limit normal `(0, 0, 1)`.

    trait TestExpect<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T;
    }

    impl<T> TestExpect<T> for Option<T> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Some(v) => v,
                None => panic!("{msg}"),
            }
        }
    }

    impl<T, E: std::fmt::Debug> TestExpect<T> for Result<T, E> {
        #[track_caller]
        fn must(self, msg: &str) -> T {
            match self {
                Ok(v) => v,
                Err(err) => panic!("{msg}: {err:?}"),
            }
        }
    }
    fn collapsed_polar_cap_net(radius: f64) -> RationalNet {
        // Quadratic in u (quarter circle), quadratic in v (meridian from equator to north pole):
        // x(u,v) = R * (1-v^2) * cos(u*pi/2), y(u,v) = R * (1-v^2) * sin(u*pi/2), z(u,v) = R * v
        // Actually use exact rational quarter-circle in u (w = [1, 1/sqrt(2), 1]) and
        // quadratic Bernstein in v: rho(v) = [1, 1, 0], z(v) = [0, 1, 1] -> at v=1:
        // rho'(1) = -2, z'(1) = 0 => tangent plane at north pole is EXACTLY horizontal (normal = +z)!
        let w_u = [1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0];
        let xy_u = [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let rho_v = [1.0, 1.0, 0.0];
        let z_v = [0.0, 1.0, 1.0];
        let mut pts = Vec::with_capacity(9);
        let mut wts = Vec::with_capacity(9);
        for (&rho_j, &z_j) in rho_v.iter().zip(z_v.iter()) {
            for (&w_i, &xy_i) in w_u.iter().zip(xy_u.iter()) {
                pts.push([
                    radius * rho_j * xy_i[0],
                    radius * rho_j * xy_i[1],
                    radius * z_j,
                ]);
                wts.push(w_i);
            }
        }
        RationalNet::from_parts(
            2,
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            pts,
            wts,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .must("valid polar cap net")
    }

    /// Builds an exact circular cone patch collapsed at `v = 1` (`apex = (0, 0, h)`),
    /// where the limit normal rotates 90° across `u ∈ [0, 1]` (intrinsic conical apex).
    fn collapsed_cone_apex_net(radius: f64, height: f64) -> RationalNet {
        let w_u = [1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0];
        let xy_u = [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let mut pts = Vec::with_capacity(6);
        let mut wts = Vec::with_capacity(6);
        // j = 0: base circle at z = 0; j = 1: exact apex (0, 0, height).
        for (&w_i, &xy_i) in w_u.iter().zip(xy_u.iter()) {
            pts.push([radius * xy_i[0], radius * xy_i[1], 0.0]);
            wts.push(w_i);
        }
        for &w_i in &w_u {
            pts.push([0.0, 0.0, height]);
            wts.push(w_i);
        }
        RationalNet::from_parts(
            2,
            1,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            pts,
            wts,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .must("valid cone apex net")
    }

    /// Builds a smooth bicubic polynomial surface patch `z = 0.25 (u² - v²) + 0.1 u³`.
    fn curved_bicubic_net() -> RationalNet {
        let mut pts = Vec::with_capacity(16);
        let wts = vec![1.0; 16];
        for j in 0..4 {
            let v = j as f64 / 3.0;
            for i in 0..4 {
                let u = i as f64 / 3.0;
                let z = 0.25 * (u * u - v * v) + 0.1 * u * u * u + 0.08 * u * v * v;
                pts.push([2.0 * u, 2.0 * v, z]);
            }
        }
        RationalNet::from_parts(
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            pts,
            wts,
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        )
        .must("valid bicubic net")
    }

    #[test]
    fn dag_exact_local_rewrites_and_witnesses() {
        let mut dag = SurfaceDag::new();
        let cyl = dag.add_analytic(AnalyticSurface::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            u_axis: [1.0, 0.0, 0.0],
            v_axis: [0.0, 1.0, 0.0],
            radius: 10.0,
            outward_radial: true,
        });

        // 1. O_0(S) = S
        let o0 = dag.add_offset(cyl, 0.0, true).must("zero offset");
        assert_eq!(o0, cyl);

        // 2. Analytic specialization: Cylinder(R=10) + 2.5 -> Cylinder(R=12.5)
        let o1 = dag.add_offset(cyl, 2.5, true).must("analytic offset");
        match dag.get(o1).must("node") {
            SurfaceDef::Analytic(AnalyticSurface::Cylinder { radius, .. }) => {
                assert!((*radius - 12.5).abs() < 1.0e-12);
            }
            other => panic!("expected specialized cylinder, got {other:?}"),
        }

        // Focal collapse refused cleanly: R = 10, d = -10.5 -> FocalCollapse
        assert_eq!(
            dag.add_offset(cyl, -10.5, true),
            Err(ProcGeomRefusal::FocalCollapse)
        );

        // 3. Regular parallel-chart composition on Rational: O_b(O_a(S)) = O_{a+b}(S)
        let rat = dag.add_rational(Arc::new(curved_bicubic_net()));
        let off_a = dag.add_offset(rat, 0.3, true).must("off a");
        let off_ab = dag.add_offset(off_a, 0.4, true).must("off ab");
        match dag.get(off_ab).must("composed") {
            SurfaceDef::Offset {
                base,
                distance,
                focal_regular,
            } => {
                assert_eq!(*base, rat);
                assert!((*distance - 0.7).abs() < 1.0e-12);
                assert!(*focal_regular);
            }
            other => panic!("expected collapsed parallel offset, got {other:?}"),
        }

        // Uncertified (focal_regular = false) MUST NOT fold!
        let off_unreg = dag.add_offset(off_a, 0.4, false).must("off unreg");
        match dag.get(off_unreg).must("unreg") {
            SurfaceDef::Offset { base, .. } => assert_eq!(*base, off_a),
            other => panic!("expected uncollapsed offset, got {other:?}"),
        }

        // 4. Rigid transform folding (R2 = R1^T, t2 = -R2 * t1)
        let t1 = RigidTransform {
            cols: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [1.0, 2.0, 3.0],
        };
        let t2 = RigidTransform {
            cols: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            translation: [-2.0, 1.0, -3.0],
        };
        let (rt12, captured) = witness::capture(|| {
            let rt1 = dag.add_transformed(rat, t1).must("t1");
            dag.add_transformed(rt1, t2).must("t2")
        });
        assert_eq!(rt12, rat, "T2 o T1 == I must collapse back to base");
        assert!(
            captured
                .iter()
                .any(|c| matches!(c, witness::Captured::Event("c0", "dag_rewrites", _))),
            "expected c0.dag_rewrites witness"
        );
    }

    #[test]
    fn demand_driven_jet3_and_offset_jet2_match_finite_differences() {
        let mut dag = SurfaceDag::new();
        let rat = dag.add_rational(Arc::new(curved_bicubic_net()));
        let off = dag.add_offset(rat, 0.25, true).must("offset");

        let uv = [0.37, 0.61];
        let j3 = dag.eval_jet3(rat, uv).must("jet3");
        let h = 1.0e-5_f64;
        let jp_u = dag.eval_jet2(rat, [uv[0] + h, uv[1]]).must("jp_u");
        let jm_u = dag.eval_jet2(rat, [uv[0] - h, uv[1]]).must("jm_u");
        let jp_v = dag.eval_jet2(rat, [uv[0], uv[1] + h]).must("jp_v");
        let jm_v = dag.eval_jet2(rat, [uv[0], uv[1] - h]).must("jm_v");

        let fd_uuu = scale(sub(jp_u.duu, jm_u.duu), 0.5 / h);
        let fd_uuv = scale(sub(jp_u.duv, jm_u.duv), 0.5 / h);
        let fd_uvv = scale(sub(jp_v.duv, jm_v.duv), 0.5 / h);
        let fd_vvv = scale(sub(jp_v.dvv, jm_v.dvv), 0.5 / h);
        assert!(norm(sub(j3.duuu, fd_uuu)) < 1.0e-7);
        assert!(norm(sub(j3.duuv, fd_uuv)) < 1.0e-7);
        assert!(norm(sub(j3.duvv, fd_uvv)) < 1.0e-7);
        assert!(norm(sub(j3.dvvv, fd_vvv)) < 1.0e-7);

        // Verify exact offset 2nd derivatives via 3-jet against central FD of offset 1-jet.
        let oj2 = dag.eval_jet2(off, uv).must("off jet2");
        let op_u = dag.eval_jet1(off, [uv[0] + h, uv[1]]).must("op_u");
        let om_u = dag.eval_jet1(off, [uv[0] - h, uv[1]]).must("om_u");
        let op_v = dag.eval_jet1(off, [uv[0], uv[1] + h]).must("op_v");
        let om_v = dag.eval_jet1(off, [uv[0], uv[1] - h]).must("om_v");
        assert!(norm(sub(oj2.duu, scale(sub(op_u.du, om_u.du), 0.5 / h))) < 1.0e-6);
        assert!(norm(sub(oj2.duv, scale(sub(op_u.dv, om_u.dv), 0.5 / h))) < 1.0e-6);
        assert!(norm(sub(oj2.dvv, scale(sub(op_v.dv, om_v.dv), 0.5 / h))) < 1.0e-6);
    }

    #[test]
    fn aux_normal_system_jacobian_matches_finite_differences() {
        let mut dag = SurfaceDag::new();
        let rat = dag.add_rational(Arc::new(curved_bicubic_net()));
        let uv = [0.42, 0.58];
        let j2 = dag.eval_jet2(rat, uv).must("j2");
        // Perturb normal slightly off unit normal to test full 3x5 Jacobian.
        let n = add(j2.normal, [0.03, -0.02, 0.01]);
        let sys = AuxNormalSystem::eval(&j2, n);
        let h = 1.0e-6_f64;

        // Check ∂/∂u and ∂/∂v columns.
        let j2_up = dag.eval_jet2(rat, [uv[0] + h, uv[1]]).must("up");
        let j2_um = dag.eval_jet2(rat, [uv[0] - h, uv[1]]).must("um");
        let s_up = AuxNormalSystem::eval(&j2_up, n);
        let s_um = AuxNormalSystem::eval(&j2_um, n);
        for ((jac_row, &up_r), &um_r) in sys
            .jacobian
            .iter()
            .zip(s_up.residual.iter())
            .zip(s_um.residual.iter())
        {
            let fd = (up_r - um_r) / (2.0 * h);
            assert!((jac_row[0] - fd).abs() < 1.0e-7); // H-3: test FD tolerance
        }

        let j2_vp = dag.eval_jet2(rat, [uv[0], uv[1] + h]).must("vp");
        let j2_vm = dag.eval_jet2(rat, [uv[0], uv[1] - h]).must("vm");
        let s_vp = AuxNormalSystem::eval(&j2_vp, n);
        let s_vm = AuxNormalSystem::eval(&j2_vm, n);
        for ((jac_row, &vp_r), &vm_r) in sys
            .jacobian
            .iter()
            .zip(s_vp.residual.iter())
            .zip(s_vm.residual.iter())
        {
            let fd = (vp_r - vm_r) / (2.0 * h);
            assert!((jac_row[1] - fd).abs() < 1.0e-7); // H-3: test FD tolerance
        }

        // Check ∂/∂n_k columns.
        for (k, &n_k) in n.iter().enumerate() {
            let mut np = n;
            let mut nm = n;
            if let Some(slot) = np.get_mut(k) {
                *slot = n_k + h;
            }
            if let Some(slot) = nm.get_mut(k) {
                *slot = n_k - h;
            }
            let sp = AuxNormalSystem::eval(&j2, np);
            let sm = AuxNormalSystem::eval(&j2, nm);
            for ((jac_row, &sp_r), &sm_r) in sys
                .jacobian
                .iter()
                .zip(sp.residual.iter())
                .zip(sm.residual.iter())
            {
                let fd = (sp_r - sm_r) / (2.0 * h);
                if let Some(&jac_entry) = jac_row.get(2 + k) {
                    assert!((jac_entry - fd).abs() < 1.0e-8); // H-3: test FD tolerance
                }
            }
        }
    }

    #[test]
    fn pole_deflation_distinguishes_removable_pole_from_intrinsic_cone_apex() {
        // 1. Removable polar cap: unique +z limit normal, hemisphere certified.
        let cap = collapsed_polar_cap_net(5.0);
        let reg_cap = classify_rational_regularity(&cap);
        match &reg_cap {
            ChartRegularity::CollapsedBoundary {
                certificate,
                hemisphere_margin,
                removable_pole,
                limit_normal_spread_rad,
            } => {
                assert_eq!(certificate.boundary, PatchSide::VMax);
                assert!(certificate.multiplicity >= 1);
                assert!(*removable_pole, "polar cap must classify as removable pole");
                assert!(*limit_normal_spread_rad < 1.0e-9);
                assert!(hemisphere_margin.unwrap_or(0.0) > 0.0);
            }
            other => panic!("expected CollapsedBoundary(removable_pole=true), got {other:?}"),
        }
        // Regularized normal right AT the collapsed pole v = 1 must be finite +z!
        let n_pole = eval_regularized_normal(&cap, &reg_cap, [0.5, 1.0]).must("pole normal");
        assert!(
            norm(sub(n_pole, [0.0, 0.0, 1.0])) < 1.0e-9,
            "got {n_pole:?}"
        );

        // 2. Intrinsic circular cone apex: limit normals rotate 90° across u ∈ [0, 1].
        let cone = collapsed_cone_apex_net(4.0, 6.0);
        let reg_cone = classify_rational_regularity(&cone);
        match &reg_cone {
            ChartRegularity::CollapsedBoundary {
                certificate,
                removable_pole,
                limit_normal_spread_rad,
                ..
            } => {
                assert_eq!(certificate.boundary, PatchSide::VMax);
                assert!(certificate.multiplicity >= 1);
                assert!(
                    !*removable_pole,
                    "cone apex must NOT classify as removable pole"
                );
                assert!(*limit_normal_spread_rad > 0.2);
            }
            other => panic!("expected CollapsedBoundary(removable_pole=false), got {other:?}"),
        }

        // 3. Non-collapsed boundary must refuse exact deflation (near-collapse is not exact).
        let regular = curved_bicubic_net();
        assert_eq!(
            deflate_rational_net(&regular, PatchSide::VMax),
            Err(ProcGeomRefusal::BoundaryNotExactCollapse)
        );
    }

    #[test]
    fn exact_seam_identification_forward_reversed_and_misaligned() {
        let a = collapsed_cone_apex_net(4.0, 6.0);
        // Rotated 90° around Z shares the exact y-axis ruling (u=1 of a == u=0 of b).
        let b = a.map_points(|p| [-p[1], p[0], p[2]]).must("rotated cone");
        let seam = seam_identified_nets(&a, &b).must("seam check");
        assert_eq!(seam, Some((PatchSide::UMax, PatchSide::UMin, false)));

        // Perturbing b by 1e-9 must NOT falsely identify a seam.
        let b_shifted = b
            .map_points(|p| [p[0] + 1.0e-9, p[1], p[2]])
            .must("shifted cone");
        assert_eq!(seam_identified_nets(&a, &b_shifted).must("no seam"), None);
    }

    #[test]
    fn variable_radius_canal_and_draft_jets_are_accurate() {
        let mut dag = SurfaceDag::new();
        let canal = dag.add_canal(CanalDef {
            spine: CubicCurve3 {
                ctrl: [
                    [0.0, 0.0, 0.0],
                    [3.0, 0.0, 0.5],
                    [6.0, 0.5, 1.0],
                    [9.0, 1.0, 1.0],
                ],
            },
            radius: RadiusLaw::Cubic([1.0, 1.4, 1.8, 2.0]),
            ref_dir: [0.0, 0.0, 1.0],
            outward_radial: true,
        });
        let j2 = dag.eval_jet2(canal, [0.4, FRAC_PI_4]).must("canal jet2");
        // Verify envelope orthogonality: normal is perpendicular to both S_u and S_v!
        assert!(
            dot(j2.normal, j2.du).abs() < 1.0e-7,
            "n·du = {}",
            dot(j2.normal, j2.du)
        );
        assert!(
            dot(j2.normal, j2.dv).abs() < 1.0e-7,
            "n·dv = {}",
            dot(j2.normal, j2.dv)
        );
        assert!((norm(j2.normal) - 1.0).abs() < 1.0e-12);

        let draft = dag.add_draft(DraftDef {
            base_curve: CubicCurve3 {
                ctrl: [
                    [0.0, 0.0, 0.0],
                    [2.0, 1.0, 0.0],
                    [4.0, 1.0, 0.0],
                    [6.0, 0.0, 0.0],
                ],
            },
            pull_dir: [0.0, 0.0, 1.0],
            draft_angle: 5.0_f64.to_radians(),
        });
        let dj2 = dag.eval_jet2(draft, [0.5, 2.0]).must("draft jet2");
        assert!(norm(dj2.dvv) < 1.0e-12, "ruled draft has zero S_vv");
        assert!(
            (dot(dj2.normal, [0.0, 0.0, 1.0]).abs() - 5.0_f64.to_radians().sin()).abs() < 1.0e-6
        );
    }

    #[test]
    fn chart_cache_versioning_and_rigid_invariance() {
        let mut dag = SurfaceDag::new();
        let rat = dag.add_rational(Arc::new(curved_bicubic_net()));
        let mut cache = ChartCache::new();
        let d_full = DomainBox::UNIT;
        let d_half = DomainBox::new([0.0, 0.5], [0.0, 0.5]).must("half domain");

        let e1 = cache
            .get_or_build(&dag, rat, d_full, 1)
            .must("build")
            .clone();
        let e2 = cache.get_or_build(&dag, rat, d_full, 1).must("hit").clone();
        assert_eq!(e1, e2);
        assert_eq!(cache.len(), 1);

        // Domain restriction gets a new ActiveDomainVersion and distinct cache slot.
        let r1 = dag.add_restricted(rat, d_half).must("restrict");
        let e_sub = cache.get_or_build(&dag, r1, d_half, 1).must("sub").clone();
        assert_eq!(cache.len(), 2);
        assert!(e_sub.approx_e0 <= e1.approx_e0 + 1.0e-12);

        // Metamorphic check: rigid motion preserves AABB volume-free normal cone angle & (e0, e1).
        let rot = RigidTransform {
            cols: [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
            translation: [12.0, -7.0, 4.0],
        };
        let rat_tf = dag.add_transformed(rat, rot).must("tf");
        let e_tf = cache
            .get_or_build(&dag, rat_tf, d_full, 1)
            .must("tf entry")
            .clone();
        assert!((e_tf.approx_e0 - e1.approx_e0).abs() < 1.0e-11);
        assert!((e_tf.approx_e1 - e1.approx_e1).abs() < 1.0e-11);
        let c1 = e1.normal_cone.must("cone1");
        let c2 = e_tf.normal_cone.must("cone2");
        assert!((c1.cos_half_angle - c2.cos_half_angle).abs() < 1.0e-11);
    }
}
